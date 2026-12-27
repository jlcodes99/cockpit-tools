import type { CodexAccount } from '../types/codex';
export interface ProxyFormDraft { protocol: string; host: string; port: string; username: string; password: string }
export const emptyProxyForm = (): ProxyFormDraft => ({ protocol: 'http', host: '', port: '', username: '', password: '' });
/** Never return userinfo, query parameters or embedded node credentials. */
export function proxySummary(summary: CodexAccount['egress_proxy']): string {
  if (!summary) return '';
  if (summary.name) return summary.sourceName ? `${summary.sourceName} · ${summary.name}` : summary.name;
  const protocol = summary.protocol.toUpperCase();
  const host = summary.server;
  if (!host) return protocol;
  const displayHost = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
  return `${protocol} · ${displayHost}${summary.port ? `:${summary.port}` : ''}`;
}
export function proxyFormUrl(form: ProxyFormDraft): string | null {
  const host = form.host.trim();
  if (!['http', 'https', 'socks5', 'socks5h'].includes(form.protocol) || !host || /[\s\\/@?#]/.test(host)
    || !/^\d+$/.test(form.port) || Number(form.port) < 1 || Number(form.port) > 65535 || (form.password && !form.username)) return null;
  const address = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
  try {
    const auth = form.username ? `${encodeURIComponent(form.username)}:${encodeURIComponent(form.password)}@` : '';
    const result = `${form.protocol}://${auth}${address}:${form.port}`;
    new URL(result);
    return result;
  } catch { return null; }
}

export const PROXY_IMPORT_MAX_BYTES = 4 * 1024 * 1024;

/** The subscription downloader takes the same HTTP(S) and SOCKS endpoints as a manual proxy. */
export function isSubscriptionProxy(input: string): boolean {
  try {
    const url = new URL(input);
    return ['http:', 'https:', 'socks5:', 'socks5h:'].includes(url.protocol)
      && !!url.hostname && (!url.protocol.startsWith('socks') || !!url.port) && url.port !== '0'
      && (!url.pathname || url.pathname === '/') && !url.search;
  } catch { return false; }
}

/** Classify only. Decoding a nested subscription URL belongs to the backend. */
export function detectProxyInputKind(input: string): 'subscription' | 'manual' {
  const value = input.trim();
  if (/[\r\n]/.test(value)) return 'manual';
  try {
    const u = new URL(value);
    if (u.protocol === 'clash:' || u.protocol === 'clash-verge:') return 'subscription';
    return ['http:', 'https:'].includes(u.protocol) && (u.pathname !== '/' || !!u.search) ? 'subscription' : 'manual';
  } catch { return 'manual'; }
}
