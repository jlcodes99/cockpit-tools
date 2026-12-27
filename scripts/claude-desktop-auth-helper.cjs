const fs = require('node:fs');
const path = require('node:path');
const { app, BrowserWindow, session, shell } = require('electron');

function parseArgs(argv) {
  const result = {};
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (!arg.startsWith('--')) continue;
    const key = arg.slice(2);
    const next = argv[i + 1];
    if (next && !next.startsWith('--')) {
      result[key] = next;
      i += 1;
    } else {
      result[key] = 'true';
    }
  }
  return result;
}

const args = parseArgs(process.argv.slice(2));
const userDataDir = args['user-data-dir'];
const statusFile = args['status-file'];
const exportFile = args['export-file'];
const cookieFile = args['cookie-file'];
const startUrl = args.url || 'https://claude.ai/';
const mode = args.mode || 'auth';
const probeTimeoutMs = Number.parseInt(args['probe-timeout-ms'] || '15000', 10);
const hiddenProbe = mode === 'probe' || mode === 'cookie_probe';

if (!userDataDir || !statusFile || !exportFile) {
  console.error('Missing required args: --user-data-dir, --status-file, --export-file');
  process.exit(2);
}

fs.mkdirSync(userDataDir, { recursive: true });
fs.mkdirSync(path.dirname(statusFile), { recursive: true });
fs.mkdirSync(path.dirname(exportFile), { recursive: true });

app.setName('Cockpit Claude Auth');
app.setPath('userData', userDataDir);
app.setPath('logs', path.join(userDataDir, 'Logs'));
app.commandLine.appendSwitch('disable-features', 'CalculateNativeWinOcclusion');
if (hiddenProbe) {
  // The owning Cockpit process may exit before it can stop its Electron child.
  const lifetime = setTimeout(() => app.exit(1), 30_000);
  lifetime.unref();
  app.once('will-quit', () => clearTimeout(lifetime));
}
if (process.platform === 'darwin' && hiddenProbe && app.dock) {
  app.dock.hide();
}

function writeJsonAtomic(file, data, options = {}) {
  const tmp = `${file}.tmp`;
  const writeOpts = options.mode ? { encoding: 'utf8', mode: options.mode } : 'utf8';
  fs.writeFileSync(tmp, `${JSON.stringify(data, null, 2)}\n`, writeOpts);
  if (options.mode && process.platform !== 'win32') {
    fs.chmodSync(tmp, options.mode);
  }
  fs.renameSync(tmp, file);
}

function readJsonFile(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function publicCookie(cookie) {
  return {
    name: cookie.name,
    value: cookie.value,
    domain: cookie.domain,
    hostOnly: cookie.hostOnly,
    path: cookie.path || '/',
    secure: Boolean(cookie.secure),
    httpOnly: Boolean(cookie.httpOnly),
    session: Boolean(cookie.session),
    expirationDate: cookie.expirationDate || null,
    sameSite: cookie.sameSite || 'unspecified',
  };
}

function isClaudeCookie(cookie) {
  const domain = String(cookie.domain || '').toLowerCase();
  return domain === 'claude.ai' ||
    domain === '.claude.ai' ||
    domain.endsWith('.claude.ai') ||
    domain === 'claude.com' ||
    domain === '.claude.com' ||
    domain.endsWith('.claude.com');
}

function isUuid(value) {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value);
}

async function readClaudeCookies() {
  const cookies = await session.defaultSession.cookies.get({});
  return cookies.filter(isClaudeCookie).map(publicCookie);
}

function findCookie(cookies, name) {
  return cookies.find((cookie) => cookie.name === name && cookie.value);
}

function matchesAllowedHttpsHost(rawUrl, allowedHosts) {
  try {
    const parsed = new URL(String(rawUrl || ''));
    if (parsed.protocol !== 'https:' || parsed.username || parsed.password) {
      return false;
    }
    const host = parsed.hostname.toLowerCase();
    return allowedHosts.some((allowed) => host === allowed || host.endsWith(`.${allowed}`));
  } catch {
    return false;
  }
}

function isSafeExternalUrl(rawUrl) {
  try {
    const parsed = new URL(String(rawUrl || ''));
    return parsed.protocol === 'https:' || parsed.protocol === 'http:';
  } catch {
    return false;
  }
}

function isClaudeAppUrl(url) {
  return matchesAllowedHttpsHost(url, ['claude.ai']);
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function loadUrlWithTimeout(win, url, timeoutMs) {
  return Promise.race([
    win.loadURL(url),
    new Promise((resolve) => setTimeout(resolve, Math.max(1000, timeoutMs))),
  ]);
}

let cachedWebProfile = null;
let cachedWebProfileKey = '';
let webProfileRequestId = 0;

function cookieHeader(cookies) {
  return cookies
    .filter((cookie) => cookie.name && cookie.value && isClaudeCookie(cookie))
    .map((cookie) => `${cookie.name}=${cookie.value}`)
    .join('; ');
}

async function fetchJsonWithCookies(url, cookies, extraHeaders = {}) {
  const cookie = cookieHeader(cookies);
  if (!cookie) {
    throw new Error('missing Claude cookies');
  }
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 10000);
  try {
    const response = await fetch(url, {
      method: 'GET',
      redirect: 'manual',
      headers: {
        accept: 'application/json',
        'user-agent': 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126 Safari/537.36',
        origin: 'https://claude.ai',
        referer: 'https://claude.ai/',
        'sec-fetch-site': 'same-origin',
        'sec-fetch-mode': 'cors',
        'sec-fetch-dest': 'empty',
        cookie,
        ...extraHeaders,
      },
      signal: controller.signal,
    });
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`HTTP ${response.status} ${text.slice(0, 500)}`);
    }
    return text ? JSON.parse(text) : null;
  } finally {
    clearTimeout(timer);
  }
}

async function fetchClaudeWebProfileInPage(webContents, lastActiveOrg) {
  if (!webContents || webContents.isDestroyed()) {
    throw new Error('missing Claude page context');
  }
  if (!isClaudeAppUrl(webContents.getURL())) {
    throw new Error(`Claude page context is not active: ${webContents.getURL() || 'blank'}`);
  }
  const script = `
    (async () => {
      const lastActiveOrg = ${JSON.stringify(lastActiveOrg || '')};
      const orgHeaders = lastActiveOrg ? { 'x-organization-uuid': lastActiveOrg } : {};
      const result = {
        version: 1,
        fetchContext: 'page',
        lastActiveOrg,
        fetchedAt: new Date().toISOString(),
        endpoints: {},
      };
      const errors = {};

      async function fetchEndpoint(key, url, headers = {}, options = {}) {
        try {
          const response = await fetch(url, {
            method: 'GET',
            credentials: 'include',
            redirect: 'follow',
            signal: AbortSignal.timeout(10000),
            referrer: options.referrer || 'https://claude.ai/',
            headers: {
              accept: 'application/json',
              ...headers,
            },
          });
          const text = await response.text();
          if (!response.ok) {
            throw new Error(\`HTTP \${response.status} \${text.slice(0, 500)}\`);
          }
          result.endpoints[key] = text ? JSON.parse(text) : null;
        } catch (error) {
          errors[key] = String(error && error.message ? error.message : error);
        }
      }

      await fetchEndpoint('accountProfile', 'https://claude.ai/api/account_profile', orgHeaders);
      await fetchEndpoint('account', 'https://claude.ai/api/account', orgHeaders);

      if (lastActiveOrg) {
        const bootstrapUrl =
          \`https://claude.ai/api/bootstrap/\${encodeURIComponent(lastActiveOrg)}\` +
          '/app_start?statsig_hashing_algorithm=djb2&growthbook_format=sdk&include_system_prompts=false';
        await fetchEndpoint('bootstrapAppStart', bootstrapUrl, orgHeaders);
        const orgBase = \`https://claude.ai/api/organizations/\${encodeURIComponent(lastActiveOrg)}\`;
        const usageReferrer = 'https://claude.ai/settings/usage';
        await fetchEndpoint('organizationUsage', \`\${orgBase}/usage\`, orgHeaders, {
          referrer: usageReferrer,
        });
        await fetchEndpoint('subscriptionDetails', \`\${orgBase}/subscription_details\`, orgHeaders, {
          referrer: usageReferrer,
        });
        await fetchEndpoint('overageSpendLimit', \`\${orgBase}/overage_spend_limit\`, orgHeaders, {
          referrer: usageReferrer,
        });
      } else {
        errors.bootstrapAppStart = 'missing lastActiveOrg';
        errors.organizationUsage = 'missing lastActiveOrg';
        errors.subscriptionDetails = 'missing lastActiveOrg';
        errors.overageSpendLimit = 'missing lastActiveOrg';
      }

      if (Object.keys(errors).length > 0) {
        result.errors = errors;
      }
      return result;
    })()
  `;
  return webContents.executeJavaScript(script, true);
}

function cookieUrl(cookie) {
  const domain = String(cookie.domain || 'claude.ai').trim().replace(/^\./, '') || 'claude.ai';
  const cookiePath = String(cookie.path || '/').trim() || '/';
  return `https://${domain}${cookiePath.startsWith('/') ? cookiePath : `/${cookiePath}`}`;
}

function cookieSetDetails(cookie) {
  const name = String(cookie.name);
  const domain = String(cookie.domain || '').trim();
  const hostPrefixed = name.startsWith('__Host-');
  const imported = {
    url: cookieUrl(cookie),
    name,
    value: String(cookie.value),
    // `__Host-` cookies must be host-only, on "/" and secure, or Chromium
    // rejects them (EXCLUDE_INVALID_PREFIX).
    path: hostPrefixed ? '/' : cookie.path || '/',
    secure: hostPrefixed || name.startsWith('__Secure-') || cookie.secure !== false,
    httpOnly: Boolean(cookie.httpOnly),
  };
  // Exported cookies carry Chromium's host_key: ".claude.ai" for domain
  // cookies and "claude.ai" for host-only ones. Passing a domain always makes
  // a domain cookie, so only pass it for real domain cookies.
  if (!hostPrefixed && domain.startsWith('.')) {
    imported.domain = domain;
  }
  if (cookie.expirationDate) {
    imported.expirationDate = Number(cookie.expirationDate);
  }
  if (cookie.sameSite && cookie.sameSite !== 'unspecified') {
    imported.sameSite = cookie.sameSite;
  }
  return imported;
}

async function importCookiesFromFile(file) {
  if (!file) {
    throw new Error('missing --cookie-file');
  }
  const payload = readJsonFile(file);
  const cookies = Array.isArray(payload.cookies) ? payload.cookies : [];
  const skipped = [];
  for (const cookie of cookies) {
    if (!cookie || !cookie.name || !cookie.value || !isClaudeCookie(cookie)) {
      continue;
    }
    // One cookie Chromium refuses must not stop the rest (sessionKey,
    // lastActiveOrg) from being imported.
    try {
      await session.defaultSession.cookies.set(cookieSetDetails(cookie));
    } catch {
      // Electron errors may contain the full cookie. Only report the rejected name.
      skipped.push(cookie.name);
    }
  }
  if (skipped.length > 0) {
    console.error(`[cookie_probe] skipped cookies: ${skipped.join('; ')}`);
  }
}

async function fetchClaudeWebProfileWithCookies(cookies, pageContextError) {
  const lastActiveOrg = findCookie(cookies, 'lastActiveOrg')?.value;
  const orgHeaders = lastActiveOrg ? { 'x-organization-uuid': lastActiveOrg } : {};
  const result = {
    version: 1,
    fetchContext: 'cookie',
    lastActiveOrg,
    fetchedAt: new Date().toISOString(),
    endpoints: {},
  };
  const errors = {};
  if (pageContextError) {
    errors.pageContext = pageContextError;
  }

  async function fetchEndpoint(key, url, headers = {}) {
    try {
      result.endpoints[key] = await fetchJsonWithCookies(url, cookies, headers);
    } catch (error) {
      errors[key] = String(error && error.message ? error.message : error);
    }
  }

  await fetchEndpoint('accountProfile', 'https://claude.ai/api/account_profile', orgHeaders);
  await fetchEndpoint('account', 'https://claude.ai/api/account', orgHeaders);

  if (lastActiveOrg) {
    const bootstrapUrl =
      `https://claude.ai/api/bootstrap/${encodeURIComponent(lastActiveOrg)}` +
      '/app_start?statsig_hashing_algorithm=djb2&growthbook_format=sdk&include_system_prompts=false';
    await fetchEndpoint('bootstrapAppStart', bootstrapUrl, orgHeaders);
    const orgBase = `https://claude.ai/api/organizations/${encodeURIComponent(lastActiveOrg)}`;
    // Keep the default `https://claude.ai/` referer: Cloudflare challenges these
    // endpoints when a non-browser client claims to come from /settings/usage.
    const usageHeaders = {
      ...orgHeaders,
      origin: 'https://claude.ai',
    };
    await fetchEndpoint('organizationUsage', `${orgBase}/usage`, usageHeaders);
    await fetchEndpoint('subscriptionDetails', `${orgBase}/subscription_details`, usageHeaders);
    await fetchEndpoint('overageSpendLimit', `${orgBase}/overage_spend_limit`, usageHeaders);
  } else {
    errors.bootstrapAppStart = 'missing lastActiveOrg';
    errors.organizationUsage = 'missing lastActiveOrg';
    errors.subscriptionDetails = 'missing lastActiveOrg';
    errors.overageSpendLimit = 'missing lastActiveOrg';
  }

  if (Object.keys(errors).length > 0) {
    result.errors = errors;
  }
  return result;
}

async function fetchClaudeWebProfile(cookies, webContents) {
  const lastActiveOrg = findCookie(cookies, 'lastActiveOrg')?.value;
  if (webContents && !webContents.isDestroyed() && isClaudeAppUrl(webContents.getURL())) {
    try {
      return await fetchClaudeWebProfileInPage(webContents, lastActiveOrg);
    } catch (error) {
      return fetchClaudeWebProfileWithCookies(
        cookies,
        String(error && error.message ? error.message : error),
      );
    }
  }
  return fetchClaudeWebProfileWithCookies(cookies, null);
}

async function writeStatus(status, extra = {}, webContents = null, options = {}) {
  const cookies = await readClaudeCookies().catch(() => null);
  if (!cookies) return false;
  const sessionKey = ['sessionKey', 'sessionKeyV3', 'sessionKeyV2']
    .map((name) => findCookie(cookies, name)).find(Boolean);
  const lastActiveOrg = findCookie(cookies, 'lastActiveOrg');
  const authenticated = Boolean(sessionKey && lastActiveOrg && isUuid(lastActiveOrg.value));
  const profileKey = authenticated ? `${sessionKey.value}:${lastActiveOrg.value}` : '';
  if (!authenticated) {
    if (cachedWebProfileKey) {
      webProfileRequestId += 1;
      if (mode === 'auth') fs.rmSync(exportFile, { force: true });
    }
    cachedWebProfileKey = '';
    cachedWebProfile = null;
  } else if (!options.skipWebProfile && profileKey !== cachedWebProfileKey) {
    cachedWebProfileKey = profileKey;
    cachedWebProfile = null;
    const requestId = ++webProfileRequestId;
    const loadProfile = fetchClaudeWebProfile(cookies, webContents).catch((error) => ({
      version: 1,
      fetchedAt: new Date().toISOString(),
      errors: {
        profile: String(error && error.message ? error.message : error),
      },
    }));
    if (options.onProfileReady) {
      void loadProfile.then((profile) => {
        if (requestId !== webProfileRequestId) return;
        cachedWebProfile = profile;
        options.onProfileReady();
      });
    } else {
      cachedWebProfile = await loadProfile;
    }
  }
  const webProfile = authenticated ? cachedWebProfile : null;
  const payload = {
    version: 1,
    status,
    authenticated,
    exportedAt: new Date().toISOString(),
    userDataDir,
    cookieNames: cookies.map((cookie) => cookie.name).sort(),
    hasSessionKey: Boolean(sessionKey),
    hasLastActiveOrg: Boolean(lastActiveOrg),
    ...extra,
  };
  writeJsonAtomic(statusFile, payload);
  if (authenticated) {
    writeJsonAtomic(exportFile, {
      version: 1,
      source: 'cockpit-claude-desktop-auth-helper',
      exportedAt: payload.exportedAt,
      userDataDir,
      cookies,
      webProfile,
    }, { mode: 0o600 });
  }
  return authenticated;
}

app.whenReady().then(async () => {
  if (mode === 'cookie_probe') {
    try {
      await importCookiesFromFile(cookieFile);
    } catch (error) {
      // Report and exit instead of leaving the hidden window running until
      // Cockpit's wait times out.
      writeJsonAtomic(statusFile, {
        version: 1,
        status: 'probe_error',
        authenticated: false,
        exportedAt: new Date().toISOString(),
        userDataDir,
        error: String(error && error.message ? error.message : error),
      });
      app.quit();
      return;
    }
    await writeStatus('starting', {}, null, { skipWebProfile: true });

    const probeWin = new BrowserWindow({
      width: 960,
      height: 760,
      show: false,
      autoHideMenuBar: true,
      webPreferences: {
        nodeIntegration: false,
        contextIsolation: true,
        sandbox: true,
        webSecurity: true,
      },
    });
    let lastError = null;
    try {
      await loadUrlWithTimeout(probeWin, startUrl, probeTimeoutMs);
      await writeStatus('probe', {
        url: probeWin.webContents.isDestroyed() ? null : probeWin.webContents.getURL(),
      }, probeWin.webContents);
    } catch (error) {
      lastError = String(error && error.message ? error.message : error);
    }
    if (probeWin && !probeWin.isDestroyed()) {
      probeWin.destroy();
    }
    if (lastError) {
      writeJsonAtomic(statusFile, {
        version: 1,
        status: 'probe_error',
        authenticated: false,
        exportedAt: new Date().toISOString(),
        userDataDir,
        error: lastError,
      });
    }
    app.quit();
    return;
  }

  await writeStatus('starting', {}, null, { skipWebProfile: mode === 'probe' });

  if (mode === 'probe') {
    let probeWin = null;
    const startedAt = Date.now();
    let authenticated = false;
    let lastError = null;
    try {
      probeWin = new BrowserWindow({
        width: 960,
        height: 760,
        show: false,
        autoHideMenuBar: true,
        webPreferences: {
          nodeIntegration: false,
          contextIsolation: true,
          sandbox: true,
          webSecurity: true,
        },
      });
      await loadUrlWithTimeout(probeWin, startUrl, probeTimeoutMs);
    } catch (error) {
      lastError = String(error && error.message ? error.message : error);
    }
    let checkedOnce = false;
    while (!checkedOnce || Date.now() - startedAt <= Math.max(1000, probeTimeoutMs)) {
      checkedOnce = true;
      try {
        authenticated = await writeStatus('probe', {
          url: probeWin && !probeWin.webContents.isDestroyed() ? probeWin.webContents.getURL() : null,
        }, probeWin ? probeWin.webContents : null);
        if (authenticated) break;
      } catch (error) {
        lastError = String(error && error.message ? error.message : error);
      }
      await sleep(500);
    }
    if (probeWin && !probeWin.isDestroyed()) {
      probeWin.destroy();
    }
    if (!authenticated && lastError) {
      writeJsonAtomic(statusFile, {
        version: 1,
        status: 'probe_error',
        authenticated: false,
        exportedAt: new Date().toISOString(),
        userDataDir,
        error: lastError,
      });
    }
    app.quit();
    return;
  }

  const win = new BrowserWindow({
    width: 1200,
    height: 900,
    minWidth: 920,
    minHeight: 720,
    title: 'Claude Login',
    show: true,
    autoHideMenuBar: true,
    webPreferences: {
      nodeIntegration: false,
      contextIsolation: true,
      sandbox: true,
      webSecurity: true,
    },
  });

  win.once('ready-to-show', () => {
    win.show();
    win.focus();
  });

  win.webContents.setWindowOpenHandler(({ url }) => {
    if (matchesAllowedHttpsHost(url, ['claude.ai', 'claude.com', 'google.com', 'googleusercontent.com', 'apple.com', 'anthropic.com'])) {
      return {
        action: 'allow',
        overrideBrowserWindowOptions: {
          width: 960,
          height: 760,
          autoHideMenuBar: true,
          webPreferences: {
            nodeIntegration: false,
            contextIsolation: true,
            sandbox: true,
            webSecurity: true,
          },
        },
      };
    }
    if (isSafeExternalUrl(url)) {
      shell.openExternal(url).catch(() => {});
    }
    return { action: 'deny' };
  });

  let pendingStatus = null;
  let refreshing = false;
  let closing = false;
  const cookies = session.defaultSession.cookies;
  function queueStatus(status = 'running', extra = {}) {
    if (closing) return;
    pendingStatus = { status, extra };
    if (refreshing) return;
    refreshing = true;
    setImmediate(async () => {
      try {
        while (pendingStatus && !closing) {
          const next = pendingStatus;
          pendingStatus = null;
          const contents = win.webContents;
          const authenticated = await writeStatus(next.status, {
            url: contents.isDestroyed() ? null : contents.getURL(),
            ...next.extra,
          }, contents, { onProfileReady: queueStatus }).catch(() => false);
          if (authenticated && !win.isDestroyed()) {
            win.setTitle('Claude Login - authenticated');
          }
        }
      } finally {
        refreshing = false;
      }
    });
  }

  const onCookieChanged = (_, cookie) => {
    if (isClaudeCookie(cookie)) queueStatus();
  };
  cookies.on('changed', onCookieChanged);
  win.on('closed', () => {
    closing = true;
    cookies.removeListener('changed', onCookieChanged);
    app.quit();
  });
  win.webContents.on('did-navigate', (_, url) => queueStatus('running', { url }));
  win.webContents.on('did-navigate-in-page', (_, url, isMainFrame) => {
    if (isMainFrame) queueStatus('running', { url });
  });
  win.webContents.on('did-fail-load', (_, errorCode, errorDescription, url, isMainFrame) => {
    if (isMainFrame) queueStatus('load_error', { errorCode, errorDescription, url });
  });
  win.webContents.on('did-finish-load', () => queueStatus('loaded'));

  void win.loadURL(startUrl).catch(() => {});
});

app.on('window-all-closed', () => app.quit());
