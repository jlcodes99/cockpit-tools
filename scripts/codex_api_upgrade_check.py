#!/usr/bin/env python3
"""Preflight and readiness checks for Codex Local API upgrades."""

import argparse
from contextlib import closing
from http.client import HTTPConnection, HTTPException
import json
import os
from pathlib import Path
import sqlite3
import sys
import time


# Match identity_maintenance.rs. The app owns the actual migration.
REBUILD_THRESHOLD = 16 * 1024 * 1024
LEGACY_OBJECTS = {
    "native_rebuild_history_v1",
    "native_rebuild_items_v1",
    "native_archive_job_v1",
    "native_archive_order_v1",
    "native_archive_threads_v1",
    "native_archive_candidates_v1",
    "native_archive_changed_v1",
}


def inspect_identity(path):
    disk_bytes = path.stat().st_size
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True, timeout=2)) as db:
        db.execute("BEGIN")
        objects = db.execute("SELECT name FROM sqlite_master")
        legacy = LEGACY_OBJECTS.intersection(name for (name,) in objects)
        partial = {row[1] for row in db.execute("PRAGMA table_info(native_partial_history_v1)")}
        if partial and "transcript" not in partial:
            legacy.add("native_partial_history_v1")
        page_size = db.execute("PRAGMA page_size").fetchone()[0]
        total_bytes = page_size * db.execute("PRAGMA page_count").fetchone()[0]
        freelist_bytes = page_size * db.execute("PRAGMA freelist_count").fetchone()[0]
        auto_vacuum = db.execute("PRAGMA auto_vacuum").fetchone()[0]

    return {
        "database_bytes": disk_bytes,
        "logical_bytes": total_bytes,
        "freelist_bytes": freelist_bytes,
        "legacy_objects": sorted(legacy),
        "startup_rebuild_expected": (
            bool(legacy and max(disk_bytes, total_bytes) > REBUILD_THRESHOLD)
            or (freelist_bytes >= REBUILD_THRESHOLD and auto_vacuum != 2)
        ),
    }


def check_models(port, headers, timeout):
    with closing(HTTPConnection("127.0.0.1", port, timeout=timeout)) as client:
        client.request("GET", "/v1/models", headers=headers)
        with client.getresponse() as response:
            if response.status != 200:
                return False, f"HTTP {response.status}"
            payload = json.load(response)
    models = payload.get("data") if isinstance(payload, dict) else None
    if not isinstance(models, list) or not all(
        isinstance(model, dict) and isinstance(model.get("id"), str) for model in models
    ):
        return False, "Invalid model list"
    return True, f"HTTP 200, {len(models)} model(s)"


def wait_for_api(port, timeout):
    key = os.environ.get("COCKPIT_UPGRADE_API_KEY")
    headers = {"Authorization": f"Bearer {key}"} if key else {}
    deadline = time.monotonic() + timeout
    result = "No response"
    while (remaining := deadline - time.monotonic()) > 0:
        try:
            ready, result = check_models(port, headers, min(remaining, 2))
            if ready or result in ("HTTP 401", "HTTP 403"):
                return ready, result
        except (OSError, HTTPException, ValueError) as error:
            result = type(error).__name__
        time.sleep(min(1, max(0, deadline - time.monotonic())))
    return False, result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    inspect = commands.add_parser("inspect", help="check if identity.sqlite can trigger a startup rebuild")
    inspect.add_argument("database", type=Path)
    wait = commands.add_parser("wait", help="check readiness on the local /v1/models endpoint")
    wait.add_argument("--port", type=int, required=True)
    wait.add_argument("--timeout", type=int, default=120, metavar="SECONDS")
    args = parser.parse_args()

    if args.command == "inspect":
        try:
            print(json.dumps(inspect_identity(args.database)))
        except (OSError, sqlite3.Error) as error:
            print(f"Could not inspect the identity database: {error}", file=sys.stderr)
            return 1
        return 0

    if not 1 <= args.port <= 65535 or args.timeout <= 0:
        parser.error("--port must be between 1 and 65535 and --timeout must be positive")
    ready, result = wait_for_api(args.port, args.timeout)
    print(json.dumps({"ready": ready, "result": result}))
    return 0 if ready else 1


if __name__ == "__main__":
    sys.exit(main())
