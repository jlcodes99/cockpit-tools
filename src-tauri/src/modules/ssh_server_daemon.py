"""One-shot Linux SSH helper. No install, credentials, TCP listener or process search."""
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import socket
import stat
import struct
import subprocess
import sys
import time


def require(condition):
    if not condition:
        raise SystemExit(1)


def peer(control):
    # The control socket can be a symlink into a per-user runtime directory.
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(2)
        sock.connect(os.path.realpath(control))
        pid, uid, _ = struct.unpack("3i", sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
    require(uid == os.getuid() and pid > 1)
    proc = Path("/proc") / str(pid)
    exe = (proc / "exe").resolve(strict=True)
    require(exe.name == "codex" and exe.stat().st_uid in (0, uid))
    args = (proc / "cmdline").read_bytes().split(b"\0")
    require(b"app-server" in args and b"--listen" in args and b"unix://" in args)
    return pid, str(exe)


def daemon(exe, action):
    raw = subprocess.check_output([exe, "app-server", "daemon", action],
                                  stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=35)
    return json.loads(raw)


def header(kind, pid):
    os.write(1, struct.pack("!4sI", kind, pid))


def fail(kind):
    header(kind, 0)
    raise SystemExit(1)


def launch_args(pid):
    # daemon version also reports "running" for a plain Unix listener. Only
    # the CLI-managed process has a daemon lifecycle; never guess on failure.
    parts = (Path("/proc") / str(pid) / "cmdline").read_bytes().rstrip(b"\0").split(b"\0")
    args = [os.fsdecode(arg) for arg in parts[1:]]
    if "--managed-daemon" in args:
        return None
    listener = ["app-server", "--listen", "unix://"]
    if args == listener:
        return listener
    if (len(args) == 5 and args[0] in ("-c", "--config") and args[2:] == listener
            and args[1] in ("features.code_mode_host=true", "features.code_mode_host=false")):
        return args
    fail(b"MODE")


def wait_listener(control, old_pid, exe, seconds):
    deadline = time.monotonic() + seconds
    while True:
        try:
            current, binary = peer(control)
        except (FileNotFoundError, ConnectionRefusedError, socket.timeout):
            if time.monotonic() >= deadline:
                return None
            time.sleep(0.1)
            continue
        if current == old_pid or binary != exe:
            fail(b"PEER")
        return current


def stop_listener(handle, control, pid, exe, args, check_files):
    # The first TERM drains running turns. Codex handles a second TERM as a
    # request to finish the same shutdown without waiting for those turns.
    signal.pidfd_send_signal(handle, signal.SIGTERM)
    if select.select([handle], [], [], 2)[0]:
        return
    header(b"DRN2", pid)
    # Consume the reply even if the process just exited: stdin is reused for
    # the WebSocket handshake and must not contain any leftover control byte.
    reply = os.read(0, 1) if select.select([0], [], [], 5)[0] else b""
    if select.select([handle], [], [], 0)[0]:
        return
    # Only a still-selected target can get explicit approval from the client.
    if reply == b"F":
        check_files()
        try:
            if peer(control) != (pid, exe) or launch_args(pid) != args:
                fail(b"PEER")
            signal.pidfd_send_signal(handle, signal.SIGTERM)
        except (FileNotFoundError, ConnectionRefusedError, ProcessLookupError):
            # The listener can disappear while the selection is rechecked.
            # Wait on the original handle, never signal a new socket owner.
            pass
    if not select.select([handle], [], [], 13)[0]:
        fail(b"STOP")


def restart_listener(control, pid, exe, args, check_files):
    # Only handle the dedicated, detached SSH listener for this profile. Do
    # not signal a terminal, service manager or a process selected by name.
    if not hasattr(os, "pidfd_open") or not hasattr(signal, "pidfd_send_signal"):
        fail(b"MODE")
    proc = Path("/proc") / str(pid)
    log = control.parent / "app-server.log"
    if (not log.is_file() or log.is_symlink() or control.parent.is_symlink()
            or not os.path.samefile(proc / "fd/0", "/dev/null")
            or not os.path.samefile(proc / "fd/1", log)
            or not os.path.samefile(proc / "fd/2", log)
            or not os.path.samefile(proc / "exe", exe)):
        fail(b"MODE")
    cwd = (proc / "cwd").resolve(strict=True)
    fd = os.open(log, os.O_WRONLY | os.O_APPEND | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "ab", buffering=0) as output:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or info.st_nlink != 1:
            fail(b"MODE")
        handle = os.pidfd_open(pid)
        try:
            if peer(control) != (pid, exe) or launch_args(pid) != args:
                fail(b"PEER")
            # A pidfd pins this exact peer even if Linux recycles its PID.
            stop_listener(handle, control, pid, exe, args, check_files)
        finally:
            os.close(handle)
        # The original client may already have reattached and started a peer.
        replacement = wait_listener(control, pid, exe, 0.5)
        if replacement is None:
            try:
                subprocess.Popen([exe, *args], cwd=cwd, stdin=subprocess.DEVNULL,
                                 stdout=output, stderr=output, start_new_session=True)
            except OSError:
                fail(b"BOOT")
            replacement = wait_listener(control, pid, exe, 12)
        if replacement is None:
            fail(b"BOOT")
        return replacement


def confirm_restart(pid):
    # The caller re-checks the target and current account before dispatch.
    # Disconnect, cancellation or timeout must never mean "yes".
    header(b"RDY2", pid)
    require(select.select([0], [], [], 15)[0] and os.read(0, 1) == b"R")


def main(directory, previous, auth_hash, config_hash, marker_hash="-", catalog_hash="-"):
    require(sys.platform == "linux" and (directory == "~" or directory.startswith("~/")
                                         or os.path.isabs(directory)))
    home = Path(directory).expanduser().resolve(strict=True)
    require(home.is_dir() and home.stat().st_uid == os.getuid())
    os.environ["CODEX_HOME"] = str(home)
    control = home / "app-server-control" / "app-server-control.sock"
    files = (("auth.json", auth_hash), ("config.toml", config_hash),
             (".cockpit_codex_auth.json", marker_hash), ("cockpit-model-catalog.json", catalog_hash))

    def check_files():
        for name, digest in files:
            if digest == "-" and name not in ("auth.json", "config.toml"):
                continue
            target = home / name
            if (target.is_symlink() or not target.is_file()
                    or hashlib.sha256(target.read_bytes()).hexdigest() != digest):
                header(b"CHG2", 0)
                raise SystemExit(1)

    check_files()
    try:
        control.lstat()
    except FileNotFoundError:
        require(previous == "0")
        # Nothing to reload. Do not start a new daemon on a file-only target.
        header(b"OFF2", 0)
        return
    pid, exe = peer(control)
    # Non-interactive SSH's PATH can point to a different or broken CLI.
    version = daemon(exe, "version")
    require(version["status"] == "running" and version["appServerVersion"]
            and version["appServerVersion"] == version["cliVersion"]
            and os.path.samefile(version["socketPath"], control))
    if previous != "0":
        # The probe and restart use separate SSH connections. Do not
        # restart a replacement daemon or a profile updated by a newer switch.
        if pid != int(previous) or peer(control) != (pid, exe):
            fail(b"PEER")
        args = launch_args(pid)
        confirm_restart(pid)
        check_files()
        if peer(control) != (pid, exe):
            fail(b"PEER")
        if args is None:
            result = daemon(exe, "restart")
            require(result["status"] == "restarted" and result["pid"] != pid)
            expected = result["pid"]
        else:
            expected = restart_listener(control, pid, exe, args, check_files)
        pid, exe = peer(control)
        if expected != pid:
            fail(b"PEER")
    # Fixed-size header, then let Codex proxy the WebSocket bytes end-to-end.
    header(b"CTD2", pid)
    os.execv(exe, [exe, "app-server", "proxy", "--sock", str(control)])


if __name__ == "__main__":
    main(*sys.argv[1:])
