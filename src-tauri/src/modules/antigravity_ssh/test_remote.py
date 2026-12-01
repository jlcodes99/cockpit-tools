import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from remote import WIRE_PREFIX, Server, SwitchError, apply_fallback, main, stop_server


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
        gemini.mkdir()
        install.mkdir()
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

    def assert_exit(self, terminals, trajectories, allow_exit):
        requests = []

        def request(_verb, route, *_args):
            requests.append(route.rsplit("/", 1)[-1])

        def response():
            reply = {"ListTerminals": terminals, "GetAllCascadeTrajectories": trajectories}
            return SimpleNamespace(status=200, read=lambda _limit: json.dumps(reply[requests[-1]]).encode())

        server = Server(123, "start", 1234, "fixture-csrf")
        with patch("remote.http.client.HTTPConnection") as connect, patch("remote.process_start", return_value=""):
            connect.return_value.request.side_effect = request
            connect.return_value.getresponse.side_effect = response
            if allow_exit:
                stop_server(server)
            else:
                with self.assertRaisesRegex(SwitchError, "busy"):
                    stop_server(server)
        self.assertEqual("Exit" in requests, allow_exit)


if __name__ == "__main__":
    unittest.main()
