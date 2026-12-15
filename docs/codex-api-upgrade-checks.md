# Codex Local API upgrade checks

When an upgrade starts with a large legacy continuation database, the app can
spend time rebuilding `identity.sqlite` before the API starts listening. Run
these checks with Python 3.8 or newer as part of a manual or scripted upgrade.

1. Before the upgrade, inspect `codex_native_api/identity.sqlite` in your
   Cockpit data directory. Pass the path to the actual database.

   ```text
   python scripts/codex_api_upgrade_check.py inspect "path/to/identity.sqlite"
   ```

   The script checks SQLite metadata in read-only mode. If
   `startup_rebuild_expected` is true, allow extra time for startup and keep a
   backup of the database. For a filesystem backup, exit Cockpit first and keep
   any SQLite `-wal` and `-shm` files with the database. The rebuild check
   reflects the migration in the version of Cockpit that ships this script.

2. After starting Cockpit, set `COCKPIT_UPGRADE_API_KEY` in the script's
   environment and pass your configured local API port.

   ```text
   python scripts/codex_api_upgrade_check.py wait --port 61578 --timeout 300
   ```

   The check connects directly to `127.0.0.1`. It exits with status 0 when
   `/v1/models` returns a valid list, including an empty list. An authentication
   failure or readiness timeout exits with status 1. The check verifies the local
   API and does not send a generation request to an upstream provider.
