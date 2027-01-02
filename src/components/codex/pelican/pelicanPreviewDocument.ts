/** The native preview endpoint is a one-use loopback page, separate from the app origin. */
export function isPelicanFrameUrl(value: string): boolean {
  try {
    const parsed = new URL(value);
    return parsed.href === value && parsed.protocol === 'http:' && parsed.hostname === '127.0.0.1'
      && !!parsed.port && !parsed.username && !parsed.password && !parsed.search && !parsed.hash
      && /^\/cockpit-pelican\/[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\/result\.html$/.test(parsed.pathname);
  } catch { return false; }
}
