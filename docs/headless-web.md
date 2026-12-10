# Browser UI on headless Linux

Run Cockpit's account manager in a browser without Tauri, GTK, WebKit, a display
server, or Node.js on the host. Browser assets are embedded in `cockpit-cli`.
This initial web interface has a smaller feature set than the desktop app.

| Feature | Codex | Cursor | GitHub Copilot |
| --- | --- | --- | --- |
| List and search saved accounts | Yes | Yes | Yes |
| Import Cockpit account JSON | Yes | Yes | Yes |
| Refresh tokens/quota through the shared core | Yes | Yes | Yes |
| Show available cached quota percentages | Yes | Yes | Yes |
| Switch the server's default client profile | Yes | Yes, with Cursor installed | Desktop required |
| Identify the active account in the server's default profile | Yes | Yes | — |
| Prepare an account's CLI instance and copy its launch command | Yes | — | — |

OAuth sign-in, desktop windows/tray, automatic refresh jobs, other providers,
instance editing, and the Codex API Service are not included in this web
interface. Import accounts exported by Cockpit; Codex also accepts `auth.json`.
Quota information remains unchanged until you select **Refresh quota**.

## Build and start

The **Headless browser UI** GitHub Actions workflow builds native release binaries
for both Linux architectures on pushes to this branch, relevant pull requests, and
manual runs:

| Artifact | Architecture | Build host |
| --- | --- | --- |
| `cockpit-web-linux-amd64` | x86_64 / amd64 | Ubuntu 22.04 |
| `cockpit-web-linux-arm64` | aarch64 / arm64 | Ubuntu 24.04 ARM |

Download the matching artifact from a successful workflow run. Each contains
`cockpit-cli_<version>_linux_<architecture>.tar.gz` and `SHA256SUMS.txt`. Verify
the checksum with `sha256sum -c SHA256SUMS.txt`, extract the archive, and run
`./cockpit-cli serve`. The archive includes this guide under `docs/`.
Artifacts are retained for 14 days. The binaries require the system OpenSSL 3
runtime. CLI/HTTP integration tests and a smoke test of the extracted release
binary run on both architectures; browser interaction tests run on amd64.

Build from this branch with a Rust toolchain and the system OpenSSL development
packages. On Ubuntu/Debian:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libssl-dev
cargo build --locked --release --package cockpit-cli
./target/release/cockpit-cli serve
```

The server prints its address, `http://127.0.0.1:1422`, and a randomly generated
access token. Open the address and enter that token. It changes after every restart.
For a fixed token, set `COCKPIT_WEB_TOKEN` to a strong random value containing at
least 32 printable ASCII characters without spaces. The supplied value is not
printed. Use `--port 2422` to choose another port.

Run as the OS user whose accounts and client profiles you want to manage. Set
`COCKPIT_TOOLS_DATA_DIR` to select an explicit data directory, especially when
sharing a profile with the desktop app or using a development build:

```sh
COCKPIT_TOOLS_DATA_DIR="$HOME/cockpit-data" ./target/release/cockpit-cli serve
```

Select **Switch to this account** on the Codex or Cursor tab and confirm. The
**Active** badge marks the saved account that matches the server's default
client profile. Use **Reload list** to check for changes made outside the web UI.
Switching changes client files on the server under that OS user. Running clients
may need to be restarted to pick up the change.
If Codex uses a non-default home, start the server with the same `CODEX_HOME` as
that client to switch its account with **Switch to this account**.

To launch an account in its own Codex home, select **CLI command** on that
account, then **Copy command**. Cockpit prepares the account in a bound CLI
instance, creating one under `instances/codex/cli-*` in the Cockpit data
directory when needed. Run the command in a shell on the server. It uses that
instance's `CODEX_HOME` and adds loopback addresses to the shell's proxy bypass
lists.

## Open from another computer

The server listens only on IPv4 loopback. Forward its port over SSH:

```sh
ssh -N -L 1422:127.0.0.1:1422 user@linux-server
```

Then open `http://127.0.0.1:1422` on your computer and enter the server's access
token. Keep the same local and remote port; Host validation expects the configured
server port. Direct public hosting and reverse proxy deployment are not supported.

## Access and storage

- Every account API request requires the access token in an Authorization header.
  The UI keeps the token in tab memory and clears it on disconnect. Reloading
  requires connecting again.
- The server checks Host and Origin, does not enable CORS, and serves only three
  embedded assets. It does not expose filesystem browsing or arbitrary commands.
- Account list responses include explicitly selected summary fields, never stored
  credentials. Imports intentionally send credentials to the server and use the
  existing shared core storage. Requests are limited to 1 MiB.
- Account operations are serialized within the web server. Avoid concurrent
  changes from another Cockpit process to the same profile.
- Press Ctrl+C to stop the server.

## Validation

```sh
cargo test --locked --package cockpit-cli --test web_server
```

The integration tests start the actual CLI with temporary account and Codex
directories. They cover static assets, authentication, origin/host checks, import
limits, account import and credential filtering, and headless Codex switching.
They do not contact providers or require real credentials. Live quota refresh
requires valid provider credentials and network access.

For browser interaction checks, install Node.js 22+ and a Chromium-based browser:

```sh
HEADLESS_WEB_BROWSER=/path/to/chromium npm run test:web
```

This covers login, imports (including file upload), switching, search, platform
tabs, mobile layout, and disconnect against an isolated server profile. No npm
dependencies are required by the browser test itself.
