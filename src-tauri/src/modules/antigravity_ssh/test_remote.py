import io
import json
import os
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from remote import DISCOVERY_NAME, WIRE_PREFIX, Server, SwitchError, apply_fallback, main, running_server, stop_server


def credential(account):
    return {
        "auth_method": "consumer",
        "token": {
            "access_token": f"{account}-access",
            "refresh_token": f"{account}-refresh",
            "token_type": "Bearer",
            "expiry": "2030-01-01T00:00:00Z",
        },
    }


class FallbackSwitchTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "jetski-standalone-oauth-token"
        self.path.write_text(json.dumps(credential("old")))
        self.path.chmod(0o600)

    def read_credential(self):
        return json.loads(self.path.read_text())

    def test_next_server_reads_the_selected_account(self):
        def stop_running_server():
            self.assertEqual(self.read_credential(), credential("old"))

        apply_fallback(self.path, credential("new"), stop_running_server)

        self.assertEqual(self.read_credential(), credential("new"))
        self.assertEqual(self.path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(list(self.path.parent.iterdir()), [self.path])

    def test_stop_failure_leaves_original_credential(self):
        def stop_running_server():
            raise RuntimeError("server did not stop")

        with self.assertRaisesRegex(RuntimeError, "server did not stop"):
            apply_fallback(self.path, credential("new"), stop_running_server)

        self.assertEqual(self.read_credential(), credential("old"))
        self.assertEqual(list(self.path.parent.iterdir()), [self.path])

    def test_another_writer_is_preserved(self):
        def stop_running_server():
            self.path.write_text(json.dumps(credential("concurrent")))

        with self.assertRaisesRegex(SwitchError, "interrupted"):
            apply_fallback(self.path, credential("new"), stop_running_server)

        self.assertEqual(self.read_credential(), credential("concurrent"))

    def test_preflight_does_not_stop_or_write_before_receiving_a_credential(self):
        server = Server(123, "start", 1234, "fixture-csrf")
        capture = io.StringIO()
        with patch("remote.Path.home", return_value=self.path.parent), \
             patch("remote.running_server", return_value=server), \
             patch("remote.ensure_file_storage"), patch("remote.stop_server") as stop, \
             patch("remote.sys.argv", ["remote.py", "switch"]), \
             patch("remote.sys.stdin", SimpleNamespace(buffer=io.BytesIO())), \
             redirect_stdout(capture):
            main()

        reply = json.loads(capture.getvalue().removeprefix(WIRE_PREFIX))
        self.assertEqual(reply["state"], "ready")
        stop.assert_not_called()
        self.assertEqual(self.read_credential(), credential("old"))

    def test_switch_stops_the_verified_server_and_writes_before_unlocking(self):
        home = self.path.parent
        gemini = home / ".gemini"
        install = home / ".antigravity-hub-server"
        gemini.mkdir(mode=0o700)
        (gemini / "antigravity").mkdir(mode=0o700)
        install.mkdir(mode=0o700)
        self.path = self.path.rename(gemini / self.path.name)
        server = Server(123, "start", 1234, "fixture-csrf")
        capture = io.StringIO()
        request = io.BytesIO(json.dumps(credential("new")).encode() + b"\n")

        def stop_running_server(ready_server):
            self.assertEqual(ready_server, server)
            self.assertEqual(self.read_credential(), credential("old"))
            self.assertTrue((install / "install.lock.d" / "pid").is_file())

        with patch("remote.Path.home", return_value=home), \
             patch("remote.running_server", return_value=server), \
             patch("remote.ensure_file_storage"), \
             patch("remote.stop_server", side_effect=stop_running_server) as stop, \
             patch("remote.sys.argv", ["remote.py", "switch"]), \
             patch("remote.sys.stdin", SimpleNamespace(buffer=request)), \
             redirect_stdout(capture):
            main()

        states = [json.loads(line.removeprefix(WIRE_PREFIX))["state"] for line in capture.getvalue().splitlines()]
        self.assertEqual(states, ["ready", "written"])
        stop.assert_called_once_with(server)
        self.assertEqual(self.read_credential(), credential("new"))
        self.assertFalse((install / "install.lock.d").exists())


    def test_only_the_running_servers_selected_marker_prevents_a_legacy_write(self):
        from remote import ensure_file_storage
        gemini = self.path.parent.resolve() / ".gemini"
        gemini.mkdir()
        self.path = self.path.rename(gemini / self.path.name)
        for forced in (True, False):
            marker = gemini / "jetski-standalone-oauth-token-unified-session"
            other = gemini / "antigravity-unified-session"
            if not forced:
                marker, other = other, marker
            env = (f"HOME={gemini.parent}\0XDG_RUNTIME_DIR={gemini}\0"
                   f"AGY_CLI_FORCE_FILE_TOKEN_STORAGE={forced}\0").encode()
            read = Path.read_bytes
            def read_server(path):
                return env if path.name == "environ" else read(path)
            with self.subTest(forced=forced), patch.object(Path, "read_bytes", read_server):
                other.touch()
                self.assertIs(ensure_file_storage(123, self.path), forced)
                marker.touch()
                with self.assertRaisesRegex(SwitchError, "manualSignIn"):
                    ensure_file_storage(123, self.path)
                marker.unlink()
                other.unlink()

    def test_session_change_during_stop_keeps_original_and_unlocks(self):
        home = self.path.parent
        gemini = home / ".gemini"
        install = home / ".antigravity-hub-server"
        gemini.mkdir(mode=0o700)
        (gemini / "antigravity").mkdir(mode=0o700)
        install.mkdir(mode=0o700)
        self.path = self.path.rename(gemini / self.path.name)
        server = Server(123, "start", 1234, "fixture-csrf")
        request = io.BytesIO(json.dumps(credential("new")).encode() + b"\n")
        def changed(_):
            (gemini / "antigravity-unified-session").touch()
        with patch("remote.Path.home", return_value=home), \
             patch("remote.running_server", return_value=server), \
             patch("remote.ensure_file_storage", return_value=False), \
             patch("remote.process_start", return_value="start"), \
             patch("remote.stop_server", side_effect=changed), \
             patch("remote.sys.argv", ["remote.py", "switch"]), \
             patch("remote.sys.stdin", SimpleNamespace(buffer=request)), \
             redirect_stdout(io.StringIO()), self.assertRaisesRegex(SwitchError, "interrupted"):
            main()
        self.assertEqual(self.read_credential(), credential("old"))
        self.assertFalse((install / "install.lock.d").exists())
        self.assertFalse(list(gemini.glob(".cockpit-antigravity-*")))


class HostDirectoryTest(unittest.TestCase):
    def setUp(self):
        workspace = tempfile.TemporaryDirectory()
        self.addCleanup(workspace.cleanup)
        self.workspace = Path(workspace.name)
        self.user = SimpleNamespace(pw_uid=os.getuid(), pw_gid=os.getgid(), pw_name="fixture")
        self.group = SimpleNamespace(gr_name="fixture", gr_mem=[])
        mock = patch("pwd.getpwuid", return_value=self.user)
        mock.start()
        self.addCleanup(mock.stop)
        mock = patch("pwd.getpwall", return_value=[self.user])
        mock.start()
        self.addCleanup(mock.stop)
        mock = patch("grp.getgrgid", return_value=self.group)
        mock.start()
        self.addCleanup(mock.stop)

    def new_host(self, name, directory_mode, version="2.36.0"):
        home = self.workspace / name
        home.mkdir(mode=0o750)
        gemini = home / ".gemini"
        gemini.mkdir()
        gemini.chmod(directory_mode)
        app_data = gemini / "antigravity"
        app_data.mkdir(mode=0o700)
        app_data.chmod(directory_mode)
        daemon = app_data / "daemon"
        daemon.mkdir(mode=0o700)
        (home / ".antigravity-hub-server").mkdir(mode=0o700)
        discovery = daemon / DISCOVERY_NAME
        discovery.write_text(json.dumps({"pid": 123, "httpPort": 1234,
                                         "csrfToken": "server-fixture-token", "lsVersion": version}))
        discovery.chmod(0o600)
        credential_file = gemini / "jetski-standalone-oauth-token"
        credential_file.write_text(json.dumps(credential("old")))
        credential_file.chmod(0o600)
        return home, credential_file

    @unittest.skipUnless(sys.platform == "linux", "Linux file attributes")
    def test_libc_reads_attributes_when_python_omits_getxattr(self):
        import ctypes
        import errno
        from remote import check_xattr
        fd = os.open(self.workspace, os.O_RDONLY | os.O_DIRECTORY)
        self.addCleanup(os.close, fd)
        with patch.object(os, "getxattr", None, create=True):
            with self.assertRaises(OSError) as missing:
                check_xattr(fd, "user.cockpit-test")
            self.assertIn(missing.exception.errno, (errno.ENODATA, errno.ENOTSUP))
            if missing.exception.errno != errno.ENOTSUP:
                libc = ctypes.CDLL(None, use_errno=True)
                self.assertEqual(libc.fsetxattr(fd, b"user.cockpit-test", b"x", 1, 0), 0)
                check_xattr(fd, "user.cockpit-test")

    def test_running_server_matches_the_discovered_release(self):
        for version in ("2.36.0", "2.37.0", "3.9.1"):
            with self.subTest(version=version):
                home, _ = self.new_host(version, 0o700, version)
                gemini = home / ".gemini"
                install = home / ".antigravity-hub-server"
                executable = install / "bin" / f"{version}-x64" / "language_server"
                executable.parent.mkdir(parents=True)
                shutil.copy2(sys.executable, executable)
                discovery = gemini / "antigravity" / "daemon" / DISCOVERY_NAME
                with subprocess.Popen([
                    str(executable), "-I", "-c", "import sys; sys.stdin.read()",
                    "--app_data_dir", "antigravity", "--workspace_id", "agy-hub-ssh", "--persistent_mode",
                ], stdin=subprocess.PIPE) as process, patch("remote.platform.machine", return_value="x86_64"):
                    record = json.loads(discovery.read_text())
                    record["pid"] = process.pid
                    discovery.write_text(json.dumps(record))
                    discovery.with_suffix(".json.host").write_text(f"{socket.gethostname()} {process.pid}\n")
                    self.assertEqual(running_server(gemini, install).pid, process.pid)

                    record["lsVersion"] = "7.8.9"
                    discovery.write_text(json.dumps(record))
                    with self.assertRaisesRegex(SwitchError, "unavailable"):
                        running_server(gemini, install)

    def test_discovery_version_cannot_redirect_executable_lookup(self):
        home, _ = self.new_host("invalid-version", 0o700, "../2.37.0")
        with self.assertRaisesRegex(SwitchError, "incompatible"):
            self.switch(home, credential("new"))

    def switch(self, home, request=None, *, idle_error=None):
        stdin = io.BytesIO(b"" if request is None else json.dumps(request).encode() + b"\n")
        capture = io.StringIO()
        with patch("remote.Path.home", return_value=home), \
             patch("remote.platform.machine", return_value="x86_64"), \
             patch("remote.verify_server_process", return_value="fixture-start"), \
             patch("remote.ensure_file_storage"), patch("remote.require_idle_server", side_effect=idle_error), \
             patch("remote.stop_server") as stop, \
             patch("remote.sys.argv", ["remote.py", "switch"]), \
             patch("remote.sys.stdin", SimpleNamespace(buffer=stdin)), redirect_stdout(capture):
            main()
        return [json.loads(line.removeprefix(WIRE_PREFIX))["state"] for line in capture.getvalue().splitlines()], stop

    def test_two_hosts_switch_regardless_of_which_directory_is_group_writable(self):
        for index, modes in enumerate(((0o700, 0o775), (0o775, 0o700))):
            for position, mode in enumerate(modes):
                with self.subTest(mode=oct(mode), position=position):
                    home, credential_file = self.new_host(f"{index}-{position}", mode)
                    states, stop = self.switch(home, credential("new"))
                    self.assertEqual(states, ["ready", "written"])
                    self.assertEqual(stat.S_IMODE(credential_file.parent.stat().st_mode), mode & ~0o020)
                    self.assertEqual(stat.S_IMODE((credential_file.parent / "antigravity").stat().st_mode), mode & ~0o020)
                    self.assertEqual(stat.S_IMODE(credential_file.stat().st_mode), 0o600)
                    self.assertEqual(json.loads(credential_file.read_text()), credential("new"))
                    stop.assert_called_once()

    def test_read_only_preflight_leaves_group_permissions_and_credentials_alone(self):
        home, credential_file = self.new_host("preflight", 0o775)
        states, stop = self.switch(home)
        self.assertEqual(states, ["ready"])
        stop.assert_not_called()
        self.assertEqual(stat.S_IMODE(credential_file.parent.stat().st_mode), 0o775)
        self.assertEqual(json.loads(credential_file.read_text()), credential("old"))

    def test_busy_group_writable_host_keeps_permissions_and_account(self):
        home, credential_file = self.new_host("busy", 0o775)
        with self.assertRaisesRegex(SwitchError, "busy"):
            self.switch(home, credential("new"), idle_error=SwitchError("busy"))
        self.assertEqual(stat.S_IMODE(credential_file.parent.stat().st_mode), 0o775)
        self.assertEqual(json.loads(credential_file.read_text()), credential("old"))

    def test_shared_group_directory_is_rejected_without_altering_permissions(self):
        home, credential_file = self.new_host("shared", 0o775)
        self.group.gr_mem = ["another-user"]
        with self.assertRaisesRegex(SwitchError, "manualSignIn"):
            self.switch(home, credential("new"))
        self.assertEqual(stat.S_IMODE(credential_file.parent.stat().st_mode), 0o775)
        self.assertEqual(json.loads(credential_file.read_text()), credential("old"))

    def test_world_writable_profile_is_rejected_even_when_the_group_is_private(self):
        home, credential_file = self.new_host("world-writable", 0o775)
        app_data = credential_file.parent / "antigravity"
        app_data.chmod(0o777)
        with self.assertRaisesRegex(SwitchError, "manualSignIn"):
            self.switch(home, credential("new"))
        self.assertEqual(stat.S_IMODE(app_data.stat().st_mode), 0o777)
        self.assertEqual(json.loads(credential_file.read_text()), credential("old"))


class ServerActivityTest(unittest.TestCase):
    def test_open_terminal_or_running_agent_blocks_exit(self):
        idle = {"trajectorySummaries": {"session": {"status": "CASCADE_RUN_STATUS_IDLE"}}}
        running = {"trajectorySummaries": {"session": {"status": "CASCADE_RUN_STATUS_RUNNING"}}}
        for terminals, trajectories in [({"terminals": [{}]}, idle), ({}, running)]:
            with self.subTest(terminals=terminals, trajectories=trajectories):
                self.assert_exit(terminals, trajectories, allow_exit=False)

    def test_known_idle_sessions_allow_exit(self):
        self.assert_exit({}, {"trajectorySummaries": {
            "session": {"status": "CASCADE_RUN_STATUS_IDLE"},
        }}, allow_exit=True)

    def test_unrecognized_activity_or_background_work_blocks_exit(self):
        for summary in [{}, {"status": "CASCADE_RUN_STATUS_IDLE", "backgroundTaskCount": 1}]:
            with self.subTest(summary=summary):
                self.assert_exit({}, {"trajectorySummaries": {"session": summary}}, allow_exit=False)

    def test_changed_activity_api_never_looks_idle(self):
        for terminals, trajectories, http_status in [
            ({"activeTerminals": [{}]}, {}, 200),
            ({}, {"sessions": {"session": {"status": "RUNNING"}}}, 200),
            ({"terminals": None}, {}, 200),
            ({}, {}, 404),
        ]:
            with self.subTest(terminals=terminals, trajectories=trajectories, http_status=http_status):
                self.assert_exit(terminals, trajectories, allow_exit=False, error="incompatible", http_status=http_status)

    def assert_exit(self, terminals, trajectories, allow_exit, *, error="busy", http_status=200):
        requests = []

        def request(_verb, route, *_args):
            requests.append(route.rsplit("/", 1)[-1])

        def response():
            reply = {"ListTerminals": terminals, "GetAllCascadeTrajectories": trajectories}
            return SimpleNamespace(status=http_status, read=lambda _limit: json.dumps(reply[requests[-1]]).encode())

        server = Server(123, "start", 1234, "fixture-csrf")
        with patch("remote.http.client.HTTPConnection") as connect, patch("remote.process_start", return_value=""):
            connect.return_value.request.side_effect = request
            connect.return_value.getresponse.side_effect = response
            if allow_exit:
                stop_server(server)
            else:
                with self.assertRaisesRegex(SwitchError, error):
                    stop_server(server)
        self.assertEqual("Exit" in requests, allow_exit)


if __name__ == "__main__":
    unittest.main()
