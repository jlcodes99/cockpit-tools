"""Exercise the SSH helper's preconditions without starting Codex or SSH."""
import hashlib
import importlib.util
import os
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import ANY, MagicMock, Mock, call, patch


HELPER = Path(__file__).resolve().parents[2] / "src-tauri/src/modules/ssh_server_daemon.py"
SPEC = importlib.util.spec_from_file_location("ssh_server_daemon", HELPER)
helper = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(helper)
read_launch_args = helper.launch_args


class DaemonTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.home = Path(directory.name).resolve()
        control = self.home / "app-server-control" / "app-server-control.sock"
        control.parent.mkdir()
        control.touch()
        self.version = dict(status="running", appServerVersion="0.x", cliVersion="0.x",
                            socketPath=str(control))
        self.restart = dict(status="restarted", pid=66)
        self.daemon = Mock(side_effect=[self.version, self.restart])
        self.peer = Mock(side_effect=[(44, "codex")] * 3 + [(66, "codex")])
        # Stub only the helper's environment; never exec or change the test runner's CODEX_HOME.
        self.os = Mock(path=os.path, environ={})
        self.os.fsdecode = os.fsdecode
        self.os.read.return_value = b"R"
        self.select = Mock()
        self.select.select.return_value = ([0], [], [])
        self.os.getuid.return_value = self.home.stat().st_uid
        self.launch = Mock(return_value=None)
        patches = patch.multiple(helper, os=self.os, sys=Mock(platform="linux"), launch_args=self.launch,
                                 daemon=self.daemon, peer=self.peer, select=self.select)
        patches.start()
        self.addCleanup(patches.stop)
        self.digests = []
        for name in ("auth.json", "config.toml", ".cockpit_codex_auth.json", "cockpit-model-catalog.json"):
            data = ("fixture-" + name).encode()
            (self.home / name).write_bytes(data)
            self.digests.append(hashlib.sha256(data).hexdigest())

    def assert_rejected(self, previous=44, calls=1):
        with self.assertRaises(SystemExit):
            helper.main(str(self.home), str(previous), *self.digests)
        self.assertEqual(self.daemon.call_count, calls)
        for write in self.os.write.call_args_list:
            self.assertIn(write.args[1][:4], (b"RDY2", b"CHG2", b"PEER", b"MODE"))
        self.os.execv.assert_not_called()

    def test_daemon_replaced_since_idle_probe(self):
        self.assert_rejected(previous=33)

    def test_daemon_replaced_during_file_checks(self):
        self.peer.side_effect = [(44, "codex"), (88, "codex")]
        self.assert_rejected()

    def test_wrong_executable_version(self):
        self.version["cliVersion"] = "other"
        self.assert_rejected()

    def test_wrong_profile_socket(self):
        self.version["socketPath"] = str(self.home / "config.toml")
        self.assert_rejected()

    def test_unexpected_restart_pid_is_not_retried(self):
        self.restart["pid"] = 123
        self.assert_rejected(calls=2)

    def test_no_control_socket_does_not_start_a_daemon(self):
        Path(self.version["socketPath"]).unlink()
        helper.main(str(self.home), "0", *self.digests)
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"OFF2", 0))
        self.daemon.assert_not_called()
        self.peer.assert_not_called()
        self.os.execv.assert_not_called()

    def test_no_control_socket_after_probe_is_not_success(self):
        Path(self.version["socketPath"]).unlink()
        self.assert_rejected(calls=0)

    def test_lost_approval_connection_never_restarts(self):
        self.os.read.return_value = b""
        self.assert_rejected()

    def test_idle_check_timeout_never_restarts(self):
        self.select.select.return_value = ([], [], [])
        self.assert_rejected()
        self.os.read.assert_not_called()

    def test_wrong_approval_byte_never_restarts(self):
        self.os.read.return_value = b"X"
        self.assert_rejected()

    def test_service_replaced_after_last_idle_check(self):
        self.peer.side_effect = [(44, "codex"), (44, "codex"), (55, "codex")]
        self.assert_rejected()

    def test_configuration_changed_during_final_idle_check(self):
        def alter(*_):
            (self.home / "config.toml").write_bytes(b"different")
            return b"R"
        self.os.read.side_effect = alter
        self.assert_rejected()
        self.assertEqual(self.os.write.call_args.args[1][:4], b"CHG2")

    def test_changed_marker_blocks_restart(self):
        (self.home / ".cockpit_codex_auth.json").write_bytes(b"newer")
        self.assert_rejected(calls=0)

    def test_changed_catalog_blocks_restart(self):
        (self.home / "cockpit-model-catalog.json").write_bytes(b"changed")
        self.assert_rejected(calls=0)

    def test_auth_changed_between_switches(self):
        (self.home / "auth.json").write_bytes(b"different")
        self.assert_rejected(calls=0)

    def test_config_changed_between_switches(self):
        (self.home / "config.toml").write_bytes(b"different")
        self.assert_rejected(calls=0)

    def test_probe_is_read_only(self):
        helper.main(str(self.home), "0", *self.digests)
        self.daemon.assert_called_once_with("codex", "version")
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"CTD2", 44))
        self.os.read.assert_not_called()
        self.launch.assert_not_called()
        self.os.execv.assert_called_once()

    def test_distinguishes_direct_ssh_listener_from_managed_daemon(self):
        base = [b"app-server", b"--listen", b"unix://"]
        for args in (base, [b"-c", b"features.code_mode_host=true"] + base,
                     [b"--config", b"features.code_mode_host=false"] + base,
                     base + [b"--managed-daemon"]):
            with self.subTest(args=args):
                buf = b"\0".join([b"/bin/codex", *args, b""])
                with patch.object(Path, "read_bytes", return_value=buf):
                    expected = None if b"--managed-daemon" in args else list(map(os.fsdecode, args))
                    self.assertEqual(read_launch_args(44), expected)

    def test_unknown_launch_flags_rejected_without_stopping_the_peer(self):
        self.launch.side_effect = read_launch_args
        original = Path.read_bytes
        def read(path):
            if path.name == "cmdline":
                return b"codex\0-c\0custom=true\0app-server\0--listen\0unix://\0"
            return original(path)
        with patch.object(Path, "read_bytes", read), patch.object(helper, "restart_listener") as restart:
            self.assert_rejected()
            restart.assert_not_called()
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"MODE", 0))
        self.os.read.assert_not_called()

    def test_direct_listener_does_not_call_daemon_restart(self):
        args = ["-c", "features.code_mode_host=true", "app-server", "--listen", "unix://"]
        self.launch.return_value = args
        with patch.object(helper, "restart_listener", return_value=66) as restart:
            helper.main(str(self.home), "44", *self.digests)
            restart.assert_called_once_with(Path(self.version["socketPath"]), 44, "codex", args, ANY)
        self.daemon.assert_called_once_with("codex", "version")
        self.os.write.assert_called_with(1, struct.pack("!4sI", b"CTD2", 66))
        self.os.execv.assert_called_once()

    def test_replacement_must_be_a_new_process_using_expected_executable(self):
        control = Path(self.version["socketPath"])
        for peer in ((44, "codex"), (66, "other")):
            self.peer.side_effect = [peer]
            with self.assertRaises(SystemExit):
                helper.wait_listener(control, 44, "codex", 0)
            self.os.write.assert_called_with(1, struct.pack("!4sI", b"PEER", 0))
        self.peer.side_effect = [ConnectionRefusedError(), FileNotFoundError(), (66, "codex")]
        with patch.object(helper.time, "sleep"):
            self.assertEqual(helper.wait_listener(control, 44, "codex", 1), 66)
        self.peer.side_effect = [FileNotFoundError()]
        self.assertIsNone(helper.wait_listener(control, 44, "codex", 0))

    def stub_detached_listener(self):
        control = Path(self.version["socketPath"])
        log = control.parent / "app-server.log"
        log.touch()
        self.os.path = Mock()
        self.os.path.samefile.return_value = True
        self.os.O_WRONLY = self.os.O_APPEND = self.os.O_NOFOLLOW = self.os.O_NONBLOCK = 0
        self.os.fdopen.return_value = MagicMock()
        self.os.fstat.return_value = log.stat()
        self.os.pidfd_open.return_value = 101
        self.launch.return_value = ["app-server", "--listen", "unix://"]
        self.select.select.return_value = ([101], [], [])
        self.signals = Mock(SIGTERM=15)
        self.wait = Mock()
        self.spawn = Mock()
        for stub in (patch.object(Path, "resolve", return_value=self.home),
                     patch.object(helper.subprocess, "Popen", self.spawn),
                     patch.multiple(helper, signal=self.signals, wait_listener=self.wait)):
            stub.start()
            self.addCleanup(stub.stop)
        return control, 44, "codex", self.launch.return_value, Mock()

    def test_detached_peer_already_recreated_by_client_is_not_duplicated(self):
        argv = self.stub_detached_listener()
        self.wait.return_value = 66
        self.assertEqual(helper.restart_listener(*argv), 66)
        self.os.pidfd_open.assert_called_once_with(44)
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
        self.os.close.assert_called_once_with(101)
        self.spawn.assert_not_called()

    def test_direct_listener_preserves_flags_and_redirects_after_grace_period(self):
        argv = self.stub_detached_listener()
        self.wait.side_effect = [None, 66]
        self.assertEqual(helper.restart_listener(*argv), 66)
        self.assertEqual(self.wait.call_args_list,
                         [call(*argv[:3], 0.5), call(*argv[:3], 12)])
        output = self.os.fdopen.return_value.__enter__.return_value
        self.spawn.assert_called_once_with(["codex", *argv[3]], cwd=self.home,
                                           stdin=helper.subprocess.DEVNULL, stdout=output,
                                           stderr=output, start_new_session=True)

    def test_non_detached_process_is_not_signalled(self):
        argv = self.stub_detached_listener()
        self.os.path.samefile.return_value = False
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"MODE", 0))
        self.signals.pidfd_send_signal.assert_not_called()
        self.spawn.assert_not_called()

    def test_pid_changed_while_opening_handle_cancels_stop(self):
        argv = self.stub_detached_listener()
        self.peer.side_effect = [(88, "codex")]
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"PEER", 0))
        self.signals.pidfd_send_signal.assert_not_called()
        self.os.close.assert_called_once_with(101)
        self.spawn.assert_not_called()

    def test_slow_exit_without_approval_is_not_forced_or_relaunched(self):
        argv = self.stub_detached_listener()
        self.select.select.return_value = ([], [], [])
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_with(1, struct.pack("!4sI", b"STOP", 0))
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
        self.spawn.assert_not_called()

    def stub_drain(self, approval=b"F", exited=False):
        argv = self.stub_detached_listener()
        self.select.select.side_effect = [
            ([], [], []), ([0], [], []), ([101] if exited else [], [], []), ([101], [], [])
        ]
        self.os.read.return_value = approval
        self.wait.return_value = 66
        return argv

    def test_restart_revalidates_immediately_without_waiting_for_active_turns(self):
        argv = self.stub_drain()
        self.assertEqual(helper.restart_listener(*argv), 66)
        # Only poll for exit before revalidating. Do not grant a task grace period.
        self.assertEqual(self.select.select.call_args_list[0], call([101], [], [], 0))
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"DRN2", 44))
        argv[-1].assert_called_once()
        self.assertEqual(self.signals.pidfd_send_signal.call_args_list, [call(101, 15)] * 2)
        self.wait.assert_called_once()
        self.spawn.assert_not_called()

    def test_missing_or_invalid_confirmation_cannot_interrupt_drain(self):
        for reply in (b"W", b"", b"R"):
            with self.subTest(reply=reply):
                argv = self.stub_drain(reply)
                # A mistaken second signal must fail the assertion, not exhaust the mock.
                self.peer.side_effect = None
                self.peer.return_value = (44, "codex")
                self.assertEqual(helper.restart_listener(*argv), 66)
                self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
                argv[-1].assert_not_called()

    def test_exit_during_confirmation_consumes_control_byte_without_signalling_again(self):
        argv = self.stub_drain(exited=True)
        self.assertEqual(helper.restart_listener(*argv), 66)
        self.os.read.assert_called_once_with(0, 1)
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)

    def test_changed_socket_owner_cancels_second_signal(self):
        argv = self.stub_drain()
        self.peer.side_effect = [(44, "codex"), (55, "codex")]
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_with(1, struct.pack("!4sI", b"PEER", 0))
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
        self.spawn.assert_not_called()

    def test_changed_projection_cancels_second_signal(self):
        argv = self.stub_drain()
        argv[-1].side_effect = lambda: helper.fail(b"CHG2")
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_with(1, struct.pack("!4sI", b"CHG2", 0))
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
        self.spawn.assert_not_called()

    def test_failed_boot_is_not_repeated(self):
        argv = self.stub_detached_listener()
        self.wait.return_value = None
        with self.assertRaises(SystemExit):
            helper.restart_listener(*argv)
        self.os.write.assert_called_once_with(1, struct.pack("!4sI", b"BOOT", 0))
        self.signals.pidfd_send_signal.assert_called_once_with(101, 15)
        self.spawn.assert_called_once()

    def test_matching_projection_restarts_once_then_proxies(self):
        helper.main(str(self.home), "44", *self.digests)
        self.assertEqual([c.args[1] for c in self.daemon.call_args_list], ["version", "restart"])
        self.assertEqual([c.args[1] for c in self.os.write.call_args_list], [
            struct.pack("!4sI", b"RDY2", 44), struct.pack("!4sI", b"CTD2", 66)])
        self.os.read.assert_called_once_with(0, 1)
        self.os.execv.assert_called_once()
        self.assertEqual(self.os.execv.call_args.args[1][1:4], ["app-server", "proxy", "--sock"])


if __name__ == "__main__":
    unittest.main()
