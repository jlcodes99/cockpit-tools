// A managed instance has a stable UUID. Never interpolate an editable label,
// a Windows path or arbitrary imported profile metadata into a shell command.
export function codexWslCommand(instanceId: string): string | null {
  if (!/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(instanceId)) return null;
  return `(dir="$HOME/.codex-cockpit/${instanceId}" && mkdir -p -m 700 "$dir" && exec env -u OPENAI_API_KEY -u CODEX_API_KEY CODEX_HOME="$dir" CODEX_SQLITE_HOME="$dir" codex -c 'cli_auth_credentials_store="file"')`;
}
