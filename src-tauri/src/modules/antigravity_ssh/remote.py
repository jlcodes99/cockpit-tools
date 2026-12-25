"""Switch the credential used by the Antigravity SSH server of this login user."""
import contextlib
import errno
import grp
import hashlib
import http.client
import json
import os
import platform
import pwd
import re
import socket
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import NamedTuple


APP_DATA = "antigravity"
WORKSPACE = "agy-hub-ssh"
DISCOVERY_NAME = "ls_" + hashlib.sha256(WORKSPACE.encode()).hexdigest()[:16] + ".json"
FILE_LIMIT = 64 * 1024
ACTIVITY_LIMIT = 1024 * 1024
UNSUPPORTED_RPC_STATUS = (404, 405, 501)
WIRE_PREFIX = "cockpit-antigravity-ssh "


class SwitchError(RuntimeError):
    pass


class Server(NamedTuple):
    pid: int
    started_at: str
    port: int
    csrf: str


def read_owned_file(path, private=True):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        info = os.fstat(stream.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_mode & (0o077 if private else 0o022)):
            raise SwitchError("manualSignIn")
        data = stream.read(FILE_LIMIT + 1)
    if len(data) > FILE_LIMIT:
        raise SwitchError("manualSignIn")
    return data


def consumer_credential(value):
    if isinstance(value, dict) and value.get("auth_method") == "consumer":
        token = value.get("token")
        if isinstance(token, dict) and all(
            isinstance(token.get(key), str) and token[key]
            for key in ("access_token", "refresh_token", "expiry")
        ):
            return value
    raise SwitchError("manualSignIn")


def apply_fallback(path, payload, stop_server):
    replacement = json.dumps(consumer_credential(payload), separators=(",", ":")).encode()
    original = read_owned_file(path)
    if consumer_credential(json.loads(original)) == payload:
        stop_server()
        return

    fd, temp_name = tempfile.mkstemp(prefix=".cockpit-antigravity-", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as staged:
            staged.write(replacement)
            staged.flush()
            os.fsync(staged.fileno())
        stop_server()
        try:
            if read_owned_file(path) != original:
                raise SwitchError("interrupted")
            os.replace(temp_name, path)
        except (OSError, SwitchError):
            raise SwitchError("interrupted") from None
    finally:
        Path(temp_name).unlink(missing_ok=True)


def owned_directory(path):
    info = path.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o022:
        raise SwitchError("manualSignIn")


def private_primary_group(gid):
    try:
        user = pwd.getpwuid(os.getuid())
        group = grp.getgrgid(gid)
        return (user.pw_gid == gid and group.gr_name == user.pw_name
                and set(group.gr_mem) <= {user.pw_name}
                and not any(member.pw_gid == gid and member.pw_uid != user.pw_uid
                            for member in pwd.getpwall()))
    except (KeyError, OSError):
        return False


def check_xattr(fd, name):
    getxattr = getattr(os, "getxattr", None)
    if getxattr is not None:
        getxattr(fd, name)
        return
    # Some Linux CPython builds omit os.getxattr even though libc exposes
    # fgetxattr. Query the same open directory, never a path that can change.
    if sys.platform != "linux":
        raise SwitchError("manualSignIn")
    try:
        import ctypes
        read_size = ctypes.CDLL(None, use_errno=True).fgetxattr
    except (ImportError, AttributeError, OSError):
        raise SwitchError("manualSignIn") from None
    read_size.argtypes = (ctypes.c_int, ctypes.c_char_p, ctypes.c_void_p, ctypes.c_size_t)
    read_size.restype = ctypes.c_ssize_t
    if read_size(fd, name.encode("ascii"), None, 0) < 0:
        number = ctypes.get_errno()
        raise OSError(number, os.strerror(number))


def has_posix_acl(fd):
    for name in ("system.posix_acl_access", "system.posix_acl_default"):
        try:
            check_xattr(fd, name)
        except OSError as error:
            if error.errno in (errno.ENODATA, errno.ENOTSUP):
                continue
        return True
    return False


@contextlib.contextmanager
def owned_profile_directory(path, *, parent_fd=None):
    try:
        fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent_fd)
    except (NotADirectoryError, PermissionError):
        raise SwitchError("manualSignIn") from None
    try:
        info = os.fstat(fd)
        mode = stat.S_IMODE(info.st_mode)
        if info.st_uid != os.getuid() or mode & stat.S_IWOTH:
            raise SwitchError("manualSignIn")
        if mode & stat.S_IWGRP and (not private_primary_group(info.st_gid) or has_posix_acl(fd)):
            raise SwitchError("manualSignIn")
        yield fd, mode
    finally:
        os.close(fd)


def ensure_profile_directories(gemini, *, server=None):
    with owned_profile_directory(gemini) as root:
        with owned_profile_directory(APP_DATA, parent_fd=root[0]) as app_data:
            writable = [(fd, mode) for fd, mode in (root, app_data) if mode & stat.S_IWGRP]
            if not writable:
                return
            owned_directory(gemini.parent)
            # A private user group can be writable by default. Remove only
            # the group write bit on the selected, idle Host before writing.
            if server is not None:
                require_idle_server(server)
                for fd, mode in writable:
                    os.fchmod(fd, mode & ~stat.S_IWGRP)


def process_start(pid):
    try:
        fields = (Path("/proc") / str(pid) / "stat").read_text().rsplit(") ", 1)[1].split()
        return "" if fields[0] == "Z" else fields[19]
    except (FileNotFoundError, ProcessLookupError):
        return ""


def valid_endpoint(pid, port, token):
    return (type(pid) is int and 1 < pid and type(port) is int and 0 < port <= 65535
            and isinstance(token, str) and 16 <= len(token) <= 256 and token.isascii()
            and token.replace("-", "").replace("_", "").isalnum())


def verify_server_process(install, discovery, pid, version):
    start = process_start(pid)
    proc = Path("/proc") / str(pid)
    server_executable = install / "bin" / f"{version}-x64" / "language_server"
    if (not start or proc.stat().st_uid != os.getuid()
            or (proc / "exe").resolve(strict=True) != server_executable):
        raise SwitchError("unavailable")
    cmd = (proc / "cmdline").read_bytes().split(b"\0")
    options = set(zip(cmd, cmd[1:]))
    if not {(b"--app_data_dir", APP_DATA.encode()), (b"--workspace_id", WORKSPACE.encode())} <= options:
        raise SwitchError("unavailable")
    if b"--persistent_mode" not in cmd:
        raise SwitchError("unavailable")
    owner = read_owned_file(discovery.with_suffix(".json.host"), private=False).decode().strip()
    if owner != f"{socket.gethostname()} {pid}":
        raise SwitchError("unavailable")
    return start


def running_server(gemini, install):
    daemon = gemini / APP_DATA / "daemon"
    ensure_profile_directories(gemini)
    for directory in (daemon, install):
        owned_directory(directory)
    discovery = daemon / DISCOVERY_NAME
    found = json.loads(read_owned_file(discovery))
    # Use the published release tag only as a safe directory name. The live
    # process and RPC checks determine whether this installation can be switched.
    version = found.get("lsVersion") if isinstance(found, dict) else None
    if (platform.machine() != "x86_64" or not isinstance(version, str)
            or re.fullmatch(r"[0-9][0-9A-Za-z.+-]{0,63}", version) is None):
        raise SwitchError("incompatible")
    pid, port, token = (found.get(key) for key in ("pid", "httpPort", "csrfToken"))
    if not valid_endpoint(pid, port, token):
        raise SwitchError("unavailable")
    return Server(pid, verify_server_process(install, discovery, pid, version), port, token)


def require_legacy_slot(fallback, forced, error="manualSignIn"):
    # Match the server's selected slot. The inactive backend can retain a
    # marker after switching storage, even during a valid legacy session.
    marker = ("jetski-standalone-oauth-token-unified-session" if forced
              else "antigravity-unified-session")
    try:
        info = (fallback.parent / marker).stat()
    except FileNotFoundError:
        return
    except OSError:
        raise SwitchError(error) from None
    if forced or stat.S_ISREG(info.st_mode):
        raise SwitchError(error)


def ensure_file_storage(pid, fallback):
    try:
        consumer_credential(json.loads(read_owned_file(fallback)))
    except (OSError, ValueError):
        raise SwitchError("manualSignIn") from None
    proc = Path("/proc") / str(pid)
    env = dict(part.split(b"=", 1) for part in (proc / "environ").read_bytes().split(b"\0") if b"=" in part)
    if os.path.realpath(os.fsdecode(env.get(b"HOME", b""))) != str(fallback.parent.parent):
        raise SwitchError("manualSignIn")

    forced = env.get(b"AGY_CLI_FORCE_FILE_TOKEN_STORAGE", b"").strip().lower() in (b"1", b"true")
    require_legacy_slot(fallback, forced)
    if forced:
        return forced
    runtime = os.fsdecode(env.get(b"XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}".encode()))
    bus = env.get(b"DBUS_SESSION_BUS_ADDRESS")
    if not bus and not (Path(runtime) / "bus").exists() and not env.get(b"DISPLAY"):
        return forced
    try:
        names = subprocess.run(
            ["busctl", "--user", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus",
             "org.freedesktop.DBus", "ListNames"],
            env=env, capture_output=True, timeout=3, check=True,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        raise SwitchError("manualSignIn") from None
    if b'"org.freedesktop.secrets"' in names or env.get(b"KDE_FULL_SESSION"):
        raise SwitchError("manualSignIn")
    return forced


@contextlib.contextmanager
def install_lock(install):
    # Same lock and holder format used by Antigravity's attach-or-start script.
    lock = install / "install.lock.d"
    marker = lock / "pid"
    try:
        lock.mkdir(mode=0o700)
    except FileExistsError:
        raise SwitchError("busy") from None
    try:
        marker.write_text(f"{socket.gethostname()} {os.getpid()} {process_start(os.getpid())}\n")
        yield
    finally:
        marker.unlink(missing_ok=True)
        lock.rmdir()


@contextlib.contextmanager
def server_response(server, method, timeout):
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", server.port, timeout=timeout)) as conn:
        conn.request("POST", f"/exa.language_server_pb.LanguageServerService/{method}", b"{}", {
            "content-type": "application/json",
            "connect-protocol-version": "1",
            "x-codeium-csrf-token": server.csrf,
        })
        yield conn.getresponse()


def read_activity(server, method):
    try:
        with server_response(server, method, timeout=3) as response:
            if response.status in UNSUPPORTED_RPC_STATUS:
                raise SwitchError("incompatible")
            if response.status != 200:
                raise SwitchError("unavailable")
            payload = response.read(ACTIVITY_LIMIT + 1)
    except (OSError, http.client.HTTPException):
        raise SwitchError("unavailable") from None
    if len(payload) > ACTIVITY_LIMIT:
        raise SwitchError("unavailable")
    try:
        return json.loads(payload)
    except ValueError:
        raise SwitchError("incompatible") from None


def activity_items(data, fields, empty):
    # Proto JSON omits empty repeated fields and maps, producing {}.
    if data == {}:
        return empty
    if isinstance(data, dict):
        value = next((data[field] for field in fields if field in data), None)
        if isinstance(value, type(empty)):
            return value
    raise SwitchError("incompatible")


def idle_trajectory(summary):
    return (isinstance(summary, dict) and summary.get("status") == "CASCADE_RUN_STATUS_IDLE"
            and not any(summary.get(field) for field in ("notFullyIdle", "hasActivity", "backgroundTaskCount")))


def require_idle_server(server):
    terminals = read_activity(server, "ListTerminals")
    if activity_items(terminals, ("terminals",), []):
        raise SwitchError("busy")
    activity = read_activity(server, "GetAllCascadeTrajectories")
    summaries = activity_items(activity, ("trajectorySummaries", "trajectory_summaries"), {})
    if not all(map(idle_trajectory, summaries.values())):
        raise SwitchError("busy")


def stop_server(server):
    require_idle_server(server)
    try:
        with server_response(server, "Exit", timeout=4) as response:
            if response.status in UNSUPPORTED_RPC_STATUS:
                raise SwitchError("incompatible")
            if response.status != 200:
                raise SwitchError("stopFailed")
    except (http.client.RemoteDisconnected, ConnectionResetError):
        # The service can exit before the response is sent.
        pass

    deadline = time.monotonic() + 6
    while process_start(server.pid) == server.started_at:
        if time.monotonic() > deadline:
            raise SwitchError("stopFailed")
        time.sleep(0.1)


def emit(state, **fields):
    print(WIRE_PREFIX + json.dumps({"state": state, **fields}), flush=True)


def main():
    if sys.version_info < (3, 8):
        raise SwitchError("manualSignIn")
    home = Path.home().resolve(strict=True)
    gemini = home / ".gemini"
    install = home / ".antigravity-hub-server"
    fallback = gemini / "jetski-standalone-oauth-token"
    apply = sys.argv[1] == "switch"
    server = running_server(gemini, install)
    if apply:
        ensure_file_storage(server.pid, fallback)
    emit("ready", port=server.port, csrf=server.csrf)
    if not apply:
        return

    request = sys.stdin.buffer.readline(FILE_LIMIT + 1)
    if not request or len(request) > FILE_LIMIT:
        return
    payload = consumer_credential(json.loads(request))
    with install_lock(install):
        if running_server(gemini, install) != server:
            raise SwitchError("changed")
        forced = ensure_file_storage(server.pid, fallback)
        ensure_profile_directories(gemini, server=server)

        def stop_legacy_server():
            require_legacy_slot(fallback, forced)
            stop_server(server)
            require_legacy_slot(fallback, forced, "interrupted")

        apply_fallback(fallback, payload, stop_legacy_server)
    emit("written")


if __name__ == "__main__":
    try:
        main()
    except SwitchError as error:
        emit(str(error))
    except (FileNotFoundError, ProcessLookupError):
        emit("unavailable")
    except (OSError, ValueError, TypeError, AttributeError, IndexError, http.client.HTTPException):
        emit("failed")
