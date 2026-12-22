"""Switch remote Antigravity SSH consumer credential safely (running-idle or stopped)."""
import contextlib
import hashlib
import http.client
import json
import os
import re
import socket
import stat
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
WIRE_PREFIX = "cockpit-remote-antigravity "


class SwitchError(RuntimeError):
    pass


class Server(NamedTuple):
    pid: int
    started_at: str
    port: int
    csrf: str


def expand_path(raw):
    if raw == "~":
        return Path.home()
    if raw.startswith("~/"):
        return Path.home() / raw[2:]
    return Path(raw)


def consumer_credential(value):
    if isinstance(value, dict) and value.get("auth_method") == "consumer":
        token = value.get("token")
        if isinstance(token, dict) and all(
            isinstance(token.get(key), str) and token[key]
            for key in ("access_token", "refresh_token", "expiry")
        ):
            return value
    raise SwitchError("invalidPayload")


def read_owned_file(path, private=True):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        info = os.fstat(stream.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_mode & (0o077 if private else 0o022)):
            raise SwitchError("permissionDenied")
        data = stream.read(FILE_LIMIT + 1)
    if len(data) > FILE_LIMIT:
        raise SwitchError("fileTooLarge")
    return data


def process_start(pid):
    try:
        fields = (Path("/proc") / str(pid) / "stat").read_text().rsplit(") ", 1)[1].split()
        return "" if fields[0] == "Z" else fields[19]
    except (FileNotFoundError, ProcessLookupError, OSError):
        return ""


def valid_endpoint(pid, port, token):
    return (type(pid) is int and 1 < pid and type(port) is int and 0 < port <= 65535
            and isinstance(token, str) and 16 <= len(token) <= 256 and token.isascii()
            and token.replace("-", "").replace("_", "").isalnum())


def find_running_server(gemini, install):
    daemon = gemini / APP_DATA / "daemon"
    discovery = daemon / DISCOVERY_NAME
    if not discovery.exists():
        return None
    try:
        found = json.loads(read_owned_file(discovery))
    except (OSError, ValueError, SwitchError):
        return None
    if not isinstance(found, dict):
        return None
    version = found.get("lsVersion")
    pid, port, token = (found.get(key) for key in ("pid", "httpPort", "csrfToken"))
    if not isinstance(version, str) or re.fullmatch(r"[0-9][0-9A-Za-z.+-]{0,63}", version) is None:
        return None
    if not valid_endpoint(pid, port, token):
        return None
    start = process_start(pid)
    if not start:
        return None
    proc = Path("/proc") / str(pid)
    try:
        if proc.stat().st_uid != os.getuid():
            return None
        cmd = (proc / "cmdline").read_bytes().split(b"\0")
        options = set(zip(cmd, cmd[1:]))
        if not {(b"--app_data_dir", APP_DATA.encode()), (b"--workspace_id", WORKSPACE.encode())} <= options:
            return None
    except OSError:
        return None
    return Server(pid, start, port, token)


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
    return json.loads(payload)


def activity_items(data, fields, empty):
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
        pass

    deadline = time.monotonic() + 6
    while process_start(server.pid) == server.started_at:
        if time.monotonic() > deadline:
            raise SwitchError("stopFailed")
        time.sleep(0.1)


def atomic_write_token(path, payload):
    path.parent.mkdir(parents=True, exist_ok=True)
    os.chmod(path.parent, 0o700)
    encoded = json.dumps(consumer_credential(payload), separators=(",", ":")).encode()
    fd, temp_name = tempfile.mkstemp(prefix=".cockpit-antigravity-", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as staged:
            staged.write(encoded)
            staged.flush()
            os.fsync(staged.fileno())
        os.chmod(temp_name, 0o600)
        os.replace(temp_name, path)
    finally:
        Path(temp_name).unlink(missing_ok=True)


def emit(state, **fields):
    print(WIRE_PREFIX + json.dumps({"state": state, **fields}), flush=True)


def main():
    gemini_raw = sys.argv[1] if len(sys.argv) > 1 else "~/.gemini"
    gemini = expand_path(gemini_raw).resolve(strict=False)
    install = Path.home().resolve(strict=True) / ".antigravity-hub-server"
    fallback = gemini / "jetski-standalone-oauth-token"

    request = sys.stdin.buffer.read(FILE_LIMIT + 1)
    if not request or len(request) > FILE_LIMIT:
        raise SwitchError("invalidPayload")
    payload = consumer_credential(json.loads(request.decode("utf-8")))

    server = find_running_server(gemini, install)
    daemon_stopped = False
    if server is not None:
        stop_server(server)
        daemon_stopped = True

    atomic_write_token(fallback, payload)
    emit("written", daemonStopped=daemon_stopped)


if __name__ == "__main__":
    try:
        main()
    except SwitchError as error:
        emit(str(error))
    except Exception as error:
        emit("failed", detail=str(error))
