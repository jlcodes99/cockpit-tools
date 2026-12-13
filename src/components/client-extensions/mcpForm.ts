import type { McpServerSpec } from '../../types/clientExtensions';

export function formatMap(record: Record<string, string> | undefined) {
  return Object.entries(record ?? {})
    .map(([k, v]) => k + '=' + v)
    .join('\n');
}

export function parseMap(raw: string): Record<string, string> | null {
  const fields: [string, string][] = [];
  for (const line of raw.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const sep = line.indexOf('=');
    const key = line.slice(0, sep).trim();
    if (sep < 1 || !key) return null;
    fields.push([key, line.slice(sep + 1)]);
  }
  return Object.fromEntries(fields);
}

export function editValues(spec?: McpServerSpec) {
  return {
    transport: spec?.transport ?? 'stdio',
    command: spec?.command ?? '',
    url: spec?.url ?? '',
    args: spec?.args.join('\n') ?? '',
    cwd: spec?.cwd ?? '',
    env: formatMap(spec?.env),
    headers: formatMap(spec?.headers),
    bearerTokenEnvVar: spec?.bearerTokenEnvVar ?? '',
  };
}

export type FormValues = ReturnType<typeof editValues>;
export function buildSpec(
  fields: FormValues,
  original?: McpServerSpec,
): McpServerSpec | 'command' | 'url' | 'env' | 'headers' {
  const local = fields.transport === 'stdio';
  if (local && !fields.command.trim()) return 'command';
  if (!local && !fields.url.trim()) return 'url';
  const env = original && fields.env === formatMap(original.env) ? original.env : parseMap(fields.env);
  if (!env) return 'env';
  const headers =
    original && fields.headers === formatMap(original.headers)
      ? original.headers
      : parseMap(fields.headers);
  if (!headers) return 'headers';
  const args =
    original && fields.args === original.args.join('\n')
      ? original.args
      : fields.args.split(/\r?\n/).filter((v) => v.length > 0);
  return {
    transport: fields.transport,
    command: local ? fields.command.trim() : null,
    args: local ? args : [],
    env,
    headers: local ? {} : headers,
    cwd: local ? fields.cwd.trim() || null : null,
    url: local ? null : fields.url.trim(),
    bearerTokenEnvVar: local ? null : fields.bearerTokenEnvVar.trim() || null,
    disabled: false,
  };
}

export function parseMcpJson(raw: string): { name: string; spec: McpServerSpec } | null {
  try {
    const root = JSON.parse(raw);
    const container = root?.mcpServers ?? root?.servers ?? root?.mcp_servers;
    let value = root,
      name = '';
    if (container) {
      const keys = Object.keys(container);
      if (keys.length !== 1) return null;
      name = keys[0];
      value = container[name];
    }
    if (!value || typeof value !== 'object') return null;
    const command = value.command,
      url = value.url ?? value.serverUrl ?? value.httpUrl;
    if ((typeof command === 'string') === (typeof url === 'string')) return null;
    const args = value.args ?? [],
      env = value.env ?? {},
      headers = value.headers ?? value.http_headers ?? {};
    if (
      !Array.isArray(args) ||
      args.some((a) => typeof a !== 'string') ||
      [env, headers].some(
        (m) =>
          typeof m !== 'object' ||
          Array.isArray(m) ||
          Object.values(m).some((v) => typeof v !== 'string'),
      )
    )
      return null;
    const transport = command ? 'stdio' : (value.type ?? value.transport) === 'sse' ? 'sse' : 'http';
    if ([value.cwd, value.bearer_token_env_var].some((v) => v != null && typeof v !== 'string'))
      return null;
    return {
      name,
      spec: {
        command: command ?? null,
        url: url ?? null,
        transport,
        args,
        env,
        headers,
        cwd: value.cwd ?? null,
        bearerTokenEnvVar: value.bearer_token_env_var ?? null,
        disabled: false,
      },
    };
  } catch {
    return null;
  }
}
