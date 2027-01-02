// Serialized with the statusline wrapper; all strings and data come from the host.
(() => {
  const esc = value => String(value ?? '').replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
  const label = key => usageLabels[key] || missingLabel;
  const finite = value => typeof value === 'number' && Number.isFinite(value) && value >= 0;
  const number = (value, locale) => finite(value) ? value.toLocaleString(locale, {maximumFractionDigits: value >= 1000 ? 1 : 0, notation: value >= 1000 ? 'compact' : 'standard'}) : missingLabel;
  const ms = value => !finite(value) ? missingLabel : value < 1000 ? Math.round(value) + 'ms' : (value / 1000).toFixed(2) + 's';
  const usd = value => !finite(value) ? missingLabel : value === 0 ? '$0.00' : value < 0.000001 ? '<$0.000001' : '$' + value.toFixed(value < 0.01 ? 6 : value < 1 ? 4 : 2);
  const percentage = value => finite(value) ? Math.round(value) + '%' : missingLabel;
  // Keep in parity with getCodexQuotaClass / getGrokQuotaClass in account overview.
  const quotaTone = (value, kind = 'codex') => !finite(value) ? null : kind === 'grok'
    ? value <= 10 ? 'critical' : value <= 30 ? 'low' : value <= 60 ? 'medium' : 'high'
    : value >= 80 ? 'high' : value >= 40 ? 'medium' : value >= 10 ? 'low' : 'critical';
  const quotaPercentage = (value, kind = 'codex') => '<span class="quota-percent"' + (quotaTone(value,kind) ? ' data-cockpit-quota-tone="' + quotaTone(value,kind) + '"' : '') + '>' + esc(percentage(value)) + '</span>';
  const badge = (value, raw = false, style = '', appearance) => {
    if (typeof value !== 'string' || !value.trim()) return '';
    const key = (appearance ?? value).trim().toLowerCase().replace(/^chatgpt[-_\s]?/, '').replace(/[-_\s]?plan$/, '');
    // Match API Service's known subscription categories. The user explicitly
    // requested these short labels; retain the raw source in the tooltip.
    const known = {
      plus: ['PLUS', 'plus'], team: ['TEAM', 'team'], teams: ['TEAM', 'team'],
      business: ['BUSINESS', 'team'], pro: ['PRO', 'pro'], free: ['FREE', 'free'],
      enterprise: ['ENTERPRISE', 'enterprise'], edu: ['EDU', 'team'], go: ['GO', 'plus'],
      ultra: ['ULTRA', 'ultra'], max: ['MAX', 'pro'], 'max-5x': ['MAX 5X', 'pro'],
      'max-20x': ['MAX 20X', 'ultra'], 'pro-100': ['PRO 100', 'codex-pro-lite'],
      'pro-200': ['PRO 200', 'codex-pro-max'], 'pro-500': ['PRO 500', 'codex-pro-500'],
      api_key: ['API', 'api-key'], 'api-key': ['API', 'api-key'],
      'official-api': ['官API', 'codex-official-api'], 'cockpit-api': ['Cockpit Api', 'new-api-exclusive'],
    };
    const [text,tone] = Object.hasOwn(known,key) ? known[key] : [value, 'unknown'];
    const variant = ['outline','soft','mono'].includes(style) ? ' t3-plan-' + style : '';
    return '<span class="badge ' + tone + variant + '" title="' + esc(value) + '">' + esc(raw ? value : text) + '</span>';
  };
  const dot = tone => '<i class="dot ' + tone + '" aria-hidden="true"></i>';
  const metricValue = value => {
    const parts = String(value).match(/^(.*?)\s*(tok\/s|%|ms|s)$/);
    return parts ? esc(parts[1]) + '<small class="metric-unit">' + (parts[2] === '%' ? '' : ' ') + esc(parts[2]) + '</small>' : esc(value);
  };
  const metric = (name, value) => '<dl class="session-metric"><dt>' + esc(name) + '</dt><dd>' + metricValue(value) + '</dd></dl>';
  function apiKeyCount(root) {
    const pool = root.usageState?.__accountPool;
    if (typeof pool?.binding !== 'string' || !pool.binding) {
      delete root.poolState;
      return null;
    }
    if (root.poolState?.binding !== pool.binding) root.poolState = {binding:pool.binding,count:null};
    if (Number.isSafeInteger(pool.gptApiKeyCount) && pool.gptApiKeyCount >= 0) root.poolState.count = pool.gptApiKeyCount;
    else if (pool.pending !== true) root.poolState.count = null;
    // The scope cache survives chat changes and host disconnection, but never
    // a different service/key binding or an explicitly unavailable snapshot.
    return root.poolState.count;
  }
  // Select by provider before inspecting the underlying model name. A WorkBuddy
  // DeepSeek model uses the WorkBuddy credit pool, never a DeepSeek API balance.
  const platformKind = model => String(model || '').trim().toLowerCase()
    .match(/(?:^|\/)(workbuddy|antigravity)(?:\/|\s*·\s*|$)/)?.[1] || null;
  const platformPools = typeof acpPools === 'undefined' ? [] : acpPools;
  const coverage = (n, total) => n > 0 && n < total ? ' (' + n + '/' + total + ')' : '';
  const amount = (pool, locale) => finite(pool.credits)
    ? pool.credits.toLocaleString(locale, {maximumFractionDigits: 2}) + coverage(pool.reported, pool.count)
    : missingLabel;
  const average = (w, pool) => label('poolAverage').replace('{{value}}', String(w.remainingPercent)) + coverage(w.count, pool.count);
  const periodLabel = w => periodKey(w) === '5h' ? fiveHourLabel : periodKey(w) === 'weekly' ? weeklyLabel : '';
  function poolFields(driver, selectedModel, locale, periodsOnly = false, account = undefined) {
    // Explicit null means the binding changed. Never show a previous key's pool.
    const individual = account?.driver === driver;
    const pool = individual ? account : account === null ? null : platformPools.find(item => item.driver === driver);
    const name = pool?.name || (driver === 'workbuddy' ? 'WorkBuddy' : 'Antigravity');
    const missing = {key: driver, label: name, value: missingLabel, title: label('providerQuotaUnavailable'), unknown: true};
    if (!pool) return [missing];
    const fields = [];
    if (driver === 'antigravity') {
      const model = String(selectedModel || '').replace(/^.*?antigravity(?:\/|\s*·\s*)/i, '').trim();
      const groups = new Map();
      for (const w of pool.windows) {
        if (!w.group) continue;
        const {id, name, models, period} = w.group;
        if (!groups.has(id)) groups.set(id, {id, name, models, windows: []});
        groups.get(id).windows.push({id: w.id, period, percentage: w.remainingPercent});
      }
      const relevant = quotaSelection.relevantWindows(pool.windows, {driver, model, modelLabel: model}, [...groups.values()]);
      for (const selected of periodsOnly ? quotaSelection.periodWindows(relevant) : relevant) {
        const w = pool.windows.find(item => item.id === selected.id);
        if (!w) continue;
        fields.push({key: driver + '-' + fields.length, label: periodLabel(w) || name,
          value: !individual && pool.count > 1 ? average(w, pool) : percentage(w.remainingPercent),
          tone: quotaTone(w.remainingPercent), title: name + ' · ' + w.label + ' · ' +
            (individual ? percentage(w.remainingPercent) : average(w, pool))});
      }
    }
    if (!periodsOnly && finite(pool.credits)) fields.push({key: driver + '-credits',
      label: !individual && pool.count > 1 ? label('accountPool') + ' · ' + label('aiCredits') : label('aiCredits'), value: amount(pool, locale),
      title: name + ' · ' + label('aiCredits') + ' ' + amount(pool, locale)});
    return fields.length ? fields : [missing];
  }
  function accountBadge(plan, driver) {
    if (driver === 'antigravity') {
      const tier = antigravityTierBadge({subscription_tier:plan});
      return '<span class="badge pool-ag-tier ' + tier.className + '" title="' + esc(tier.label) + '">' + esc(tier.label) + '</span>';
    }
    return badge(plan || missingLabel, driver === 'workbuddy');
  }
  function poolPlans(pool) {
    const totals = new Map();
    for (const [raw, count] of Object.entries(pool.plans || {})) {
      const name = pool.driver === 'antigravity' ? antigravityTierBadge({subscription_tier:raw}).label : raw;
      const item = totals.get(name) || {raw, count:0};
      item.count += count;
      totals.set(name, item);
    }
    return [...totals.values()].map(({raw, count}) =>
      '<span class="pool-plan">' + accountBadge(raw, pool.driver) + ' × ' + esc(count) + '</span>').join('');
  }
  function periodKey(w) {
    if ((w.group?.period || w.period) === '5h' || /[-:]5h$/.test(w.id)) return '5h';
    if ((w.group?.period || w.period) === 'weekly' || /[-:]weekly$/.test(w.id)) return 'weekly';
    return '';
  }
  function groupedWindows(windows) {
    const groups = new Map();
    for (const w of windows) {
      const period = periodKey(w);
      const key = w.group?.id || (period ? w.id.replace(/[-:](5h|weekly)$/, '') : w.id);
      const name = w.group?.name || w.label || key;
      const item = groups.get(key) || {name};
      // Unclassified windows do not belong under either the five-hour or weekly column.
      if (!period || item[period]) groups.set('other:' + w.id, {name, other:w});
      else { item[period] = w; groups.set(key, item); }
    }
    return [...groups.values()];
  }
  function windowCell(w, pool, locale) {
    if (!w) return '<td>' + esc(missingLabel) + '</td>';
    const date = Date.parse(w.resetTime);
    const reset = Number.isFinite(date) && date > 0 ? new Date(date).toLocaleString(locale,
      {month:'numeric', day:'numeric', hour:'2-digit', minute:'2-digit', hour12:false}) : '';
    const hint = average(w, pool) + (reset ? ' · ' + label('nextReset') + ' ' + reset : '');
    return '<td' + (!periodKey(w) ? ' colspan="2"' : '') + ' title="' + esc(hint) + '">'
      + quotaPercentage(w.remainingPercent) + '<small>' + esc(coverage(w.count, pool.count)) + '</small>'
      + (reset ? '<time>' + esc(reset) + '</time>' : '') + '</td>';
  }
  function platformWindows(pool, locale) {
    if (!pool.windows.length) return '';
    const rows = groupedWindows(pool.windows);
    const periodic = rows.filter(row => !row.other);
    const others = rows.filter(row => row.other);
    const rowName = name => '<th scope="row" title="' + esc(name) + '">' + esc(name) + '</th>';
    const title = label('model') + ' · ' + label('averageRemaining');
    return (periodic.length ? '<table class="pool-windows"><thead><tr><th>' + esc(title)
      + '</th><th>' + esc(fiveHourLabel) + '</th><th>' + esc(weeklyLabel) + '</th></tr></thead><tbody>'
      + periodic.map(row => '<tr>' + rowName(row.name) + windowCell(row['5h'],pool,locale)
        + windowCell(row.weekly,pool,locale) + '</tr>').join('') + '</tbody></table>' : '')
      + (others.length ? '<table class="pool-windows"><thead><tr><th>' + esc(label('model'))
        + '</th><th colspan="2">' + esc(label('averageRemaining')) + '</th></tr></thead><tbody>'
        + others.map(row => '<tr>' + rowName(row.name) + windowCell(row.other,pool,locale)
          + '</tr>').join('') + '</tbody></table>' : '');
  }
  function poolHeader(pool, locale, summary, detail, open) {
    const extra = (key, count) => count > 0 ? '<span>' + esc(label(key)) + ' ' + number(count,locale) + '</span>' : '';
    const health = finite(pool.count) && pool.count > 0 ? '<span class="pool-health">'
      + '<span>' + dot(pool.available > 0 ? 'green' : '') + esc(label('available')) + ' '
      + number(pool.available,locale) + '/' + number(pool.count,locale) + '</span>'
      + extra('issues',pool.abnormal) + extra('cooling',pool.cooling)
      + extra('contextWindowPending',pool.unconfirmed) + '</span>' : '';
    const trigger = detail ? '<button type="button" class="pool-head" data-cockpit-dialog-action="pool" data-value="'
      + esc(pool.driver) + '" aria-expanded="' + open + '">' : '<div class="pool-head">';
    return '<section class="platform-pool" data-pool="' + esc(pool.driver) + '">' + trigger
      + '<b>' + esc(pool.name) + '</b>' + summary + health
      + (detail ? '<span class="pool-chevron" aria-hidden="true"></span></button>' : '</div>')
      + (detail && open ? detail : '') + '</section>';
  }
  function platformSection(pool, locale, open) {
    const credit = finite(pool.credits) ? '<strong>' + esc(label('aiCredits')) + ' ' + esc(amount(pool, locale)) + '</strong>' : '';
    const plans = poolPlans(pool);
    const detail = platformWindows(pool, locale);
    const summary = (detail && open ? '' : plans) + credit
      + (!detail && !credit ? '<span class="subtle">' + esc(label('providerQuotaUnavailable')) + '</span>' : '');
    return poolHeader(pool, locale, summary,
      detail && ((plans ? '<div class="pool-plans">' + plans + '</div>' : '') + detail), open);
  }
  const segmented = (name, choices, selected) => '<div class="segmented">' + choices.map(([value,key]) => '<button type="button" data-cockpit-dialog-action="' + name + '" data-value="' + value + '" aria-pressed="' + (value === selected) + '">' + esc(label(key)) + '</button>').join('') + '</div>';
  const binding = root => typeof root.usageState?.__binding?.binding === 'string' ? root.usageState.__binding.binding : null;
  const retryDelays = [2000, 5000, 10000];

  // The home composer has no server thread yet. Keep its selection in this
  // renderer until the desktop manager supplies the actual conversation ID.
  function clearDraft(root) {
    root.draftChoice?.detach();
    delete root.draftChoice;
    if (root.dialogState?.accountChoice && !root.dialogState.threadId) {
      root.dialogState.accountChoice = {revision:0,selected:null};
    }
  }
  function bindFirstTurn(root, draft, threadId) {
    return new Promise((resolve, reject) => {
      const failed = () => reject(new Error(label('choiceFailed')));
      if (binding(root) !== draft.binding || root.firstTurnChoice || !threadId) return failed();
      const query = { requestToken:'first-' + crypto.randomUUID(), threadId, binding:draft.binding,
        scope:'chat', period:'week', cursor:null, view:'accounts',
        choice:{driver:draft.selected.driver, page:0, target:'draft:' + draft.selected.reference, revision:0} };
      const finish = response => {
        if (root.firstTurnChoice?.query !== query) return;
        clearTimeout(timer);
        delete root.firstTurnChoice;
        if (!response?.available || response.threadId !== threadId || response.binding !== draft.binding
          || !response.accountChoice?.selected) return failed();
        if (root.dialogState?.threadId === threadId && binding(root) === draft.binding) {
          root.dialogState.accountChoice = response.accountChoice;
        }
        resolve();
      };
      const timer = setTimeout(finish, 5000);
      root.firstTurnChoice = {query, accept:finish};
      try { window.__cockpitUsageRequest?.(JSON.stringify(query)); } catch { /* host polling */ }
    });
  }

  // The desktop RPC stub resolves method names through its prototype. Intercept
  // only the foreground composer start, leaving prewarming and turn retries alone.
  function armDraft(root, selected, proto) {
    clearDraft(root);
    if (!selected) return;
    const draft = {selected, binding:binding(root), detach() {
      if (Object.getOwnPropertyDescriptor(proto,'startConversation')?.value === start) delete proto.startConversation;
    }};
    function start(params, options, ...rest) {
      draft.detach();
      const original = this.startConversation;
      if (!Object.hasOwn(params || {},'useUserMessageAdmission') || params.sideConversation || !options
        || binding(root) !== draft.binding) {
        if (binding(root) === draft.binding) install();
        else clearDraft(root);
        return original(params, options, ...rest);
      }
      clearDraft(root);
      let timer;
      const host = Promise.race([
        Promise.resolve(this.getHostId()).catch(() => null),
        new Promise(resolve => { timer = setTimeout(() => resolve(null), 3000); }),
      ]).finally(() => clearTimeout(timer));
      // Desktop skips the whole callback for Git projects with warm metadata.
      // Preserve that optimization for native setup only, never for the pin.
      return original(params, {...options, skipBeforeFirstTurnWithProjectGitInfo:false, beforeFirstTurn:async context => {
        if (!(options.skipBeforeFirstTurnWithProjectGitInfo && context.workspaceKind !== 'projectless' && context.gitInfo != null)) {
          await options.beforeFirstTurn?.(context);
        }
        const id = await host;
        if (!id) throw Error(label('choiceFailed'));
        if (id === 'local') await bindFirstTurn(root, draft, context.conversationId);
      }}, ...rest);
    }
    function install() {
      Object.defineProperty(proto,'startConversation',{configurable:true,value:start});
    }
    install();
    root.draftChoice = draft;
  }

  function isManagerProto(proto) {
    return Boolean(
      proto && typeof proto === 'object'
      && typeof proto.onRpcBroken === 'function'
      && typeof proto.dup === 'function'
      && !Object.hasOwn(proto, 'startConversation')
      && !('startConversation' in proto)
    );
  }
  function collectProtosFromModule(mod, found) {
    const exports = mod?.exports;
    if (!exports || typeof exports !== 'object') return;
    let keys;
    try { keys = Object.keys(exports); } catch { return; }
    for (const key of keys) {
      let val;
      try { val = exports[key]; } catch { continue; }
      if (typeof val === 'function' && isManagerProto(val.prototype)) {
        found.add(val.prototype);
      }
    }
  }
  function hasExportedFunction(mod) {
    const exports = mod?.exports;
    if (!exports || typeof exports !== 'object') return false;
    let keys;
    try { keys = Object.keys(exports); } catch { return false; }
    return keys.some(key => {
      try { return typeof exports[key] === 'function'; } catch { return false; }
    });
  }
  function findDraftPrototypeInRuntime(runtime) {
    if (!runtime?.c || typeof runtime.c !== 'object') return null;
    if (runtime.c.ZG9f) {
      const targeted = new Set();
      collectProtosFromModule(runtime.c.ZG9f, targeted);
      if (targeted.size === 1 && (!runtime.c.Dgwo || hasExportedFunction(runtime.c.Dgwo))) {
        return [...targeted][0];
      }
    }
    const found = new Set();
    for (const mod of Object.values(runtime.c)) {
      collectProtosFromModule(mod, found);
      if (found.size > 1) return null;
    }
    return found.size === 1 ? [...found][0] : null;
  }
  async function draftPrototype() {
    const scripts = [...(document.scripts || [])].map(script => script.src)
      .filter(url => /^app:\/\/-\/assets\/[\w.-]+\.js$/.test(url))
      .sort((a, b) => Number(b.includes('/348410.')) - Number(a.includes('/348410.')));
    if (!scripts.length) throw Error(label('choiceFailed'));
    const load = typeof globalThis.__cockpitDraftImport === 'function'
      ? globalThis.__cockpitDraftImport
      : url => import(url);
    return new Promise((resolve, reject) => {
      let settled = false;
      let remaining = scripts.length;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        reject(Error(label('choiceFailed')));
      }, 3000);
      const finish = (ok, value) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (ok) resolve(value);
        else reject(Error(label('choiceFailed')));
      };
      for (const url of scripts) {
        Promise.resolve().then(() => load(url)).then(entry => {
          if (settled) return;
          const proto = findDraftPrototypeInRuntime(entry?.__webpack_require__);
          if (proto) finish(true, proto);
        }).catch(() => { /* ignore failing chunk */ }).finally(() => {
          remaining -= 1;
          if (remaining === 0) finish(false);
        });
      }
    });
  }
  function draftSelection(root, s, value) {
    if (!s.threadId && value && root.draftChoice?.binding === s.binding) {
      return {...value,selected:root.draftChoice.selected};
    }
    return value;
  }

  function state(root) {
    const onlyQuota = quotaOnly(root);
    if (!root.dialogState || root.dialogState.threadId !== (root.threadId || null)
        || root.dialogState.binding !== binding(root) || Boolean(root.dialogState.onlyQuota) !== onlyQuota) {
      if (root.dialogState) cancel(root);
      root.dialogState = {onlyQuota, threadId:root.threadId || null, binding:binding(root), tab:'overview', scope:'chat', period:'week', rows:[], nextCursor:null,
        summary:null, session:null, pending:null, handled:null, loaded:false, available:null, unavailableReason:null, remoteLogs:null,
        error:false, requestedAt:0, paged:false, retryCount:0, retryAt:null, hostAvailable:root.hostAvailable !== false,
        scopeCaches:Object.create(null), summaryCaches:Object.create(null)};
    }
    return root.dialogState;
  }
  function issue(root, cursor = null, automaticRetry = false, view = null, choice = null) {
    const s = state(root);
    if (!automaticRetry) s.retryCount = 0;
    s.retryAt = null;
    s.pending = {requestToken:Date.now().toString(36) + '-' + Math.random().toString(36).slice(2),
      threadId:s.threadId,binding:s.binding,scope:choice ? 'chat' : s.scope,period:s.period,cursor,view:view || s.tab};
    if (choice) s.pending.choice = choice;
    s.choiceError = null;
    s.choiceSaved = false;
    s.requestedAt = Date.now();
    s.error = false;
    if (s.available === false) s.available = null;
    s.unavailableReason = null;
    // The persistent CDP binding is optional. A disconnected binding leaves the
    // same token available to the bounded host poller, rather than losing it.
    if (!root.firstTurnChoice && typeof window.__cockpitUsageRequest === 'function') {
      try { window.__cockpitUsageRequest(JSON.stringify(s.pending)); } catch { /* Poll fallback. */ }
    }
  }
  function scheduleRetry(s) {
    s.retryAt = s.retryCount < retryDelays.length ? Date.now() + retryDelays[s.retryCount] : null;
  }
  function fail(s) {
    s.handled = s.pending.requestToken;
    if (s.pending.choice) {
      // An unacknowledged save may have completed. Refresh the selection
      // on request, never replay a write after timeout or reconnect.
      s.choiceError = s.pending.choice.target ? 'choiceFailed' : 'dataFailed';
      return;
    }
    s.error = true;
    if (s.pending.view !== 'openLogs') scheduleRetry(s);
  }
  function accept(root) {
    const s = state(root), q = s.pending;
    if (!q) return;
    const response = root.usageState?.__dialog?.[q.requestToken];
    if (!response || response.loading || s.handled === q.requestToken) return;
    if (response.requestToken !== q.requestToken) return;
    // Never show a response from a former chat, scope, period or pagination request.
    if (['threadId','binding','scope','period','cursor','view'].some(key => (response[key] ?? null) !== (q[key] ?? null))) return;
    if (response.error) { fail(s); return; }
    s.handled = q.requestToken;
    if (q.choice) {
      if (!response.available || !response.accountChoice) {
        const reason = response.unavailableReason;
        s.choiceError = reason === 'choice_changed' ? 'choiceChanged'
          : reason === 'choice_unavailable' ? 'choiceUnavailable' : 'choiceFailed';
        return;
      }
      s.accountChoice = draftSelection(root,s,response.accountChoice);
      if (q.choice.target) {
        s.picker = null;
        s.returnToChoice = true;
        s.choiceSaved = true;
      } else if (s.picker && response.members?.page === q.choice.page) {
        s.picker = {...s.picker, ...response.members};
        s.focusOption = true;
      }
      return;
    }
    s.available = response.available === true;
    s.unavailableReason = response.unavailableReason || null;
    // Unavailability is not an empty successful query. Keep only the already
    // verified snapshot in this exact thread/service binding and scope.
    if (!s.available) {
      if (['service_unavailable','remote_unreachable','statistics_preparing'].includes(s.unavailableReason)) scheduleRetry(s);
      return;
    }
    s.retryCount = 0;
    s.retryAt = null;
    if (q.view === 'openLogs') { issue(root); return; }
    const page = response.requests;
    if (q.view === 'logs' && page && Array.isArray(page.rows)) {
      if (typeof response.remote === 'boolean') s.remoteLogs = response.remote;
      if (q.cursor == null) s.rows = [];
      const known = new Set(s.rows.map(row => row.id));
      for (const row of page.rows) if (row && !known.has(row.id)) { s.rows.push(row); known.add(row.id); }
      s.nextCursor = typeof page.nextCursor === 'string' && page.nextCursor !== q.cursor ? page.nextCursor : null;
      s.loaded = true;
    }
    if (q.view === 'overview') {
      s.accountChoice = draftSelection(root,s,response.accountChoice || null);
      if (response.choiceReadFailed) s.choiceError = 'dataFailed';
      s.summary = response.summary || null;
      s.summaryCaches[s.period] = s.summary;
    }
    if (q.view === 'overview') s.session = response.session?.threadId === s.threadId && s.threadId ? response.session : null;
  }
  function quotaOnly(root) {
    const remote = root.usageState?.__remoteService;
    return remote?.product === 'cockpit-statusline' && !(remote.keyViewsVersion >= 1);
  }
  function query(root) {
    if (quotaOnly(root)) return null;
    if (root.firstTurnChoice) {
      const {query,accept} = root.firstTurnChoice;
      const reply = root.usageState?.__dialog?.[query.requestToken];
      if (!reply || reply.loading) return query;
      accept(reply);
    }
    if (!root.quotaDetailsOpen) return null;
    const s = state(root);
    accept(root);
    const wasAvailable = s.hostAvailable;
    s.hostAvailable = root.hostAvailable !== false;
    if (!s.hostAvailable) return null;
    // A restored bridge must use a fresh token: a former failed token stays
    // settled in both the renderer and host cache. Keep the verified snapshot.
    if (!wasAvailable && s.pending?.choice) {
      s.picker = null;
      issue(root);
    } else if (!wasAvailable && s.pending && s.pending.view !== 'openLogs' && (s.error || s.available === false || loading(s))) {
      issue(root,s.pending.cursor,false,s.pending.view);
    }
    if (loading(s) && Date.now() - s.requestedAt > 10000) {
      fail(s);
    }
    const completed = !s.pending || s.handled === s.pending.requestToken;
    if (completed && (s.picker || s.choiceError)) return null;
    if (completed && s.retryAt !== null && Date.now() >= s.retryAt) {
      s.retryCount += 1;
      issue(root,s.pending?.cursor || null,true);
    }
    // Do not refresh a paginated snapshot underneath the reader. A manual refresh starts a new one.
    else if (!s.pending || (completed && !s.error && s.available !== false && !s.paged && Date.now() - s.requestedAt > 5000)) issue(root);
    return completed && s.pending?.choice ? null : s.pending;
  }
  function loading(s) { return Boolean(s.pending && s.handled !== s.pending.requestToken); }
  function cancel(root) {
    if (!root.firstTurnChoice && typeof window.__cockpitUsageRequest === 'function') {
      try { window.__cockpitUsageRequest('null'); } catch { /* Disconnected host. */ }
    }
    if (root.dialogState) {
      root.dialogState.pending = null;
      root.dialogState.picker = null;
      root.dialogState.choiceSaved = false;
      root.dialogState.choiceError = null;
      root.dialogState.focusOption = false;
      root.dialogState.returnToChoice = false;
      root.dialogState.retryCount = 0;
      root.dialogState.retryAt = null;
    }
  }
  function reset(root) { cancel(root); delete root.dialogState; }
  function refresh(root) {
    if (quotaOnly(root)) return;
    const s = state(root);
    s.picker = null;
    s.paged = false;
    s.resetScroll = true;
    issue(root);
  }
  function rowSpeed(row) {
    return row.success === true && !row.errorCategory && Number.isSafeInteger(row.outputTokens) && row.outputTokens >= 100
      && Number.isSafeInteger(row.outputGenerationMs) && row.outputGenerationMs >= 100
      ? row.outputTokens / (row.outputGenerationMs / 1000) : null;
  }
  function rate(value) { return finite(value) && value > 0 ? (value >= 1 ? String(Math.round(value)) : value < 0.1 ? '< 0.1' : value.toFixed(1)) + ' tok/s' : missingLabel; }
  function metricList(items) { return '<dl class="cell-metrics">' + items.map(([key,value]) => '<div><dt>' + esc(label(key)) + '</dt><dd>' + esc(value) + '</dd></div>').join('') + '</dl>'; }
  function requestSpeedLabel(row) {
    // Match the short speed labels in API Service request logs.
    const adaptation = row.serviceTierAdaptation;
    const adjusted = adaptation?.reason === 'official_default_only' && adaptation.sentTier === 'default'
      && typeof adaptation.requestedTier === 'string' && adaptation.requestedTier.trim();
    const requested = adjusted ? adaptation.requestedTier.trim() : String(row.requestedServiceTier || '').trim();
    const keys = {priority:'tierFast',fast:'tierFast',ultrafast:'tierUltrafast',standard:'tierStandard',default:'tierStandard'};
    const key = requested.toLowerCase();
    const speed = Object.hasOwn(keys,key) ? label(keys[key]) : '';
    if (adjusted) {
      const text = label('speedAdjusted').replace(/\{\{\s*tier\s*\}\}/g, () => speed || (key === 'auto' ? label('tierAuto') : requested));
      return '<span class="cell-tier adjusted" title="' + esc(label('officialDefaultSpeed')) + '">' + esc(text) + '</span>';
    }
    return speed ? '<span class="cell-tier">' + esc(speed) + '</span>' : '';
  }
  function requestRow(row, remote = false, locale) {
    const date = finite(row.timestamp) && row.timestamp > 0 ? new Date(row.timestamp) : null;
    const timestamp = date && Number.isFinite(date.getTime()) ? date : null;
    const category = String(row.errorCategory || '').trim().toLowerCase();
    const outcome = row.httpStatus === 499 || ['client_canceled','client_cancelled'].includes(category) ? 'cancelled' : category === 'stream_incomplete' ? 'incomplete' : row.success ? 'success' : 'failed';
    const reason = category === 'client_disconnected' || (!category && row.httpStatus === 499) ? label('clientDisconnected')
      : ['server_is_overloaded', 'model_at_capacity'].includes(category) ? label('upstreamOverloaded')
      : !category && row.httpStatus === 503 ? label('requestServiceUnavailable') : row.errorCategory;
    const reasonTitle = reason === row.errorCategory ? row.errorMessage || reason : reason;
    const authorization = row.authorizationRoute || (['official','local_gateway'].includes(row.transport) ? row.transport : null);
    const route = authorization === 'official' ? label('official') : authorization === 'local_gateway' ? label('local')
      : row.accountId ? label(String(row.accountId).startsWith('chatgpt_plan_') ? 'official' : 'local') : missingLabel;
    const address = typeof row.accountEmail === 'string' ? row.accountEmail.trim() : '';
    const visibleAddress = !/^(?:codex_|chatgpt_plan_|api-key-[a-f0-9]{8}$)/i.test(address) || address.includes('@') ? address : '';
    const accountHint = row.accountReference ? label('account') + ' · ' + row.accountReference : missingLabel;
    const account = [row.accountPlatform, row.accountDisplayName || visibleAddress || accountHint].filter(Boolean).join(' · ');
    const imageKind = {image_generation:'imageGeneration',image_edit:'imageEdit'}[row.requestKind];
    return '<tr class="request-row"><td><span class="cell-date">' + esc(timestamp ? timestamp.toLocaleDateString(locale, {month:'2-digit',day:'2-digit'}) : missingLabel)
      + '</span><time class="cell-time">' + esc(timestamp ? timestamp.toLocaleTimeString(locale, {hour12:false}) : missingLabel) + '</time></td>'
      + (remote ? '<td><span class="cell-email" title="' + esc(row.requestId || missingLabel) + '">' + esc(row.requestId || missingLabel) + '</span></td>' : '<td><span class="cell-email" title="' + esc(account) + '">' + esc(account) + '</span>' + accountBadge(row.plan,row.accountPlatform?.toLowerCase()) + '<span class="cell-route">' + esc(route) + '</span></td>')
      + '<td><span class="cell-model" title="' + esc(row.requestedModel || row.model || missingLabel) + '">' + esc(row.requestedModel || row.model || missingLabel) + '</span>'
      + (!remote && row.upstreamModel ? '<span class="cell-upstream" title="' + esc(row.upstreamModel) + '">↳ ' + esc(row.upstreamModel) + '</span>' : '')
      + (imageKind ? '<span class="cell-muted">' + esc(label(imageKind)) + '</span>' : '<span class="cell-muted">' + esc(row.reasoningEffort || missingLabel) + '</span>' + requestSpeedLabel(row)) + '</td>'
      + '<td>' + (row.usageStatus === 'turn' || row.usageStatus === 'unknown'
        ? '<span class="cell-muted">' + esc(label(row.usageStatus === 'turn' ? 'turnAccounting' : 'usageUnknown')) + '</span>'
        : metricList([['input',number(row.inputTokens,locale)],['output',number(row.outputTokens,locale)],['cached',number(row.cachedTokens,locale)],['total',number(row.totalTokens,locale)]])) + '</td>'
      + '<td>' + metricList([['firstResponse',ms(row.firstResponseMs)],['totalDuration',ms(row.latencyMs)],['speed',rate(rowSpeed(row))]]) + '</td>'
      + '<td><span class="cell-result ' + (outcome === 'success' ? '' : 'failed') + '">' + dot(outcome === 'success' ? 'green' : '') + esc(label(outcome)) + '</span>'
      + '<span class="cell-code">' + esc(row.httpStatus ? 'HTTP ' + row.httpStatus : missingLabel) + '</span>'
      + (row.recovered ? '<span class="cell-recovery">↳ ' + esc(label('recovered')) + '</span>' : '')
      + (reason ? '<span class="cell-error" title="' + esc(reasonTitle) + '">' + esc(reason) + '</span>' : '') + '</td></tr>';
  }
  function updatedStamp({updatedText, updatedTitle}, className) {
    return updatedText ? '<span class="' + className + '" title="' + esc(updatedTitle || updatedText) + '">' + esc(updatedText) + '</span>' : '';
  }
  function quotaContent(root, input) {
    const error = !root.refreshing && root.usageState?.__quotaReadError;
    const notice = error ? '<div role="alert" data-cockpit-quota-error>' + esc(label(error)) + '</div>' : '';
    return notice + quotaResources(root, input, Boolean(error));
  }
  function relayFields(remote, formatMoney) {
    const q = remote.quotaDisplay;
    const rows = [];
    if (Number.isFinite(q.balanceUsd)) {
      rows.push({key:'relay-balance',label:balanceLabel,value:formatMoney(q.balanceUsd,'USD')});
    }
    for (const [key,name,percent,time] of [
      ['five-hour',fiveHourLabel,q.fiveHourRemainingPercent,q.fiveHourResetsAt],
      ['weekly',weeklyLabel,q.weeklyRemainingPercent,q.weeklyResetsAt],
    ]) {
      if (!finite(percent)) continue;
      const reset = finite(time) && time > 0 && time <= 8640000000000000
        ? new Date(time).toLocaleString(undefined,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'}) : '';
      rows.push({key,label:name,percent,value:percentage(percent),reset});
    }
    return rows;
  }
  function quotaResources(root, input, readFailed) {
    const {badgeKind:kind,formatMoney,shortProductLabel,locale} = input;
    if (input.direct) {
      const {account, plan, windows, balances, resetLabel, emptyText} = input.direct;
      const accountRow = '<div class="direct-account"><span title="' + esc(account) + '">' + esc(account) + '</span>' + (input.accountBadge ?? badge(plan))
        + updatedStamp(input.direct, 'direct-updated') + '</div>';
      const quotaTable = windows.length ? '<table class="resource-table direct-windows"><tbody>' + windows.map(row =>
        '<tr><td title="' + esc(row.label) + '">' + esc(row.label) + '</td><td>' + (row.amount != null ? esc(row.amount) : quotaPercentage(row.remainingPercent))
        + '</td><td title="' + esc(row.resetTitle || (row.reset ? resetLabel + ' ' + row.reset : '')) + '">' + esc(row.reset || missingLabel) + '</td></tr>').join('') + '</tbody></table>' : '';
      const balanceTable = balances.length ? resourceTable([label('provider'), quotaOverviewLabel], balances.map(row => [row.name, row.value])) : '';
      return accountRow + (quotaTable || balanceTable ? quotaTable + balanceTable : '<p class="empty-state">' + esc(emptyText || quotaEmptyLabel) + '</p>');
    }
    const remote = root.usageState?.__remoteService;
    if (remote?.product === 'cockpit-statusline') {
      const name = esc(remote.serviceName), plan = esc(remote.quotaDisplay.planName);
      const rows = relayFields(remote, formatMoney);
      return '<div class="direct-account"><span title="' + name + '">' + name + '</span>'
        + (plan ? '<span title="' + esc(planLabel) + ' · ' + plan + '">' + plan + '</span>' : '') + '</div>'
        + '<table class="resource-table direct-windows"><tbody>' + rows.map(row => {
          const reset = row.reset ? label('nextReset') + ' · ' + row.reset : '';
          return '<tr><td title="' + esc(row.label) + '">' + esc(row.label) + '</td><td title="' + esc(row.value) + '">'
            + (finite(row.percent) ? quotaPercentage(row.percent) : esc(row.value))
            + '</td><td title="' + esc(reset) + '">' + esc(row.reset) + '</td></tr>';
        }).join('') + '</tbody></table>';
    }
    if (remote?.product === 'cockpit-tools') {
      const budget = remote.budget;
      const remaining = budget?.remainingMicrousd;
      return resourceTable([label('provider'),label('remoteBudget'),label('remoteUsed')], [[
        label('remoteGatewayName') + ' · ' + remote.keyLabel,
        finite(remaining) ? formatMoney(remaining / 1000000, 'USD') : label('remoteUnlimited'),
        finite(budget?.usedMicrousd) ? formatMoney(budget.usedMicrousd / 1000000, 'USD') : missingLabel,
      ]]);
    }
    if (kind === 'deepseek') {
      const lines = balanceLines.length ? balanceLines : [{currency:null,totalBalance:null}];
      return resourceTable([label('provider'),accountPoolLabel,balanceLabel],lines.map(line => [
        'DeepSeek' + (line.currency ? ' · ' + line.currency : ''),number(line.accountCount,locale),formatMoney(line.totalBalance,line.currency)
      ]));
    }
    if (kind === 'grok') {
      return grokLines.length ? resourceTable([label('provider'),accountPoolLabel,quotaOverviewLabel],grokLines.map(line => [
        'Grok · ' + shortProductLabel(line.product),number(line.count,locale),percentage(line.remainingPercent)
      ]),grokLines.map(line => quotaTone(line.remainingPercent,'grok'))) : '<p class="empty-state">' + esc(grokEmptyLabel) + '</p>';
    }
    // API_KEY in the generic quota reply includes other providers. Only the
    // routing-aware backend count can establish how many actually supply GPT.
    const apiCount = apiKeyCount(root);
    const gptPlans = plans.filter(plan => String(plan.plan).toUpperCase() !== 'API_KEY' || apiCount !== 0)
      .map(plan => String(plan.plan).toUpperCase() === 'API_KEY' ? {...plan,count:apiCount} : plan);
    if (apiCount > 0 && !gptPlans.some(plan => String(plan.plan).toUpperCase() === 'API_KEY')) gptPlans.push({plan:'API_KEY',count:apiCount});
    const table = gptPlans.length ? '<table class="plan-table"><thead><tr>' + [planLabel,accountPoolLabel,fiveHourLabel,weeklyLabel].map(value => '<th scope="col">' + esc(value) + '</th>').join('') + '</tr></thead><tbody>'
      + gptPlans.map(plan => '<tr><td>' + badge(plan.plan) + (plan.official ? '<span class="cell-muted">' + esc(officialLabel) + '</span>' : '') + '</td><td>' + number(plan.count,locale) + '</td><td>' + quotaPercentage(plan.fiveHourRemainingPercent) + '</td><td>' + quotaPercentage(plan.weeklyRemainingPercent) + '</td></tr>').join('') + '</tbody></table>' : readFailed ? '' : '<p class="empty-state">' + esc(quotaEmptyLabel) + '</p>';
    const providers = typeof providerQuotas === 'undefined' ? [] : providerQuotas;
    const s = state(root);
    const expanded = driver => s.openPools[driver] ?? (driver === kind || (driver === 'codex' && !kind)
      || (!gptPlans.length && platformPools.length === 1));
    const gptOpen = expanded('codex');
    const single = gptPlans.length === 1 ? gptPlans[0] : null;
    const five = single ? single.fiveHourRemainingPercent : root.fiveHourPercent;
    const weekly = single ? single.weeklyRemainingPercent : root.weeklyPercent;
    const summary = gptOpen ? '' : (single ? badge(single.plan) : '')
      + (finite(five) || finite(weekly) ? '<span class="pool-brief" title="' + esc(label('aggregateHint')) + '">'
        + esc(fiveHourLabel) + ' ' + quotaPercentage(five) + ' · ' + esc(weeklyLabel) + ' ' + quotaPercentage(weekly) + '</span>' : '');
    const gpt = gptPlans.length || accountCount > 0
      ? poolHeader({driver:'codex',name:'ChatGPT',available:availableAccountCount,count:accountCount,
        abnormal:abnormalAccountCount,cooling:cooldownAccountCount}, locale, summary, table, gptOpen)
      : providers.length || platformPools.length ? '' : table;
    return gpt
      + (providers.length ? resourceTable([label('provider'), quotaOverviewLabel], providers.map(row => [
        row.name, providerQuotaText(row,locale),
      ])) : '') + platformPools.map(pool => platformSection(pool, locale, expanded(pool.driver))).join('');
  }
  function providerQuotaText(row, locale) {
    if (row.status === 'stale') return label('providerQuotaStale');
    if (row.status === 'failed') return label('providerQuotaFailed');
    if (row.status !== 'ready') return label('providerQuotaUnavailable');
    if (!Number.isFinite(row.remaining)) return label('remoteUnlimited');
    const suffix = row.unit === '%' ? '%' : row.unit ? ' ' + row.unit : '';
    const format = value => value.toLocaleString(locale, {maximumFractionDigits: 6}) + suffix;
    const amount = format(row.remaining) + (!row.unlimited && Number.isFinite(row.total) ? ' / ' + format(row.total) : '');
    return amount + (row.unit ? '' : ' · ' + label('providerQuotaUnitUnknown'));
  }
  function resourceTable(headers, rows, tones = []) {
    return '<table class="resource-table"><thead><tr>' + headers.map(value => '<th scope="col">' + esc(value) + '</th>').join('')
      + '</tr></thead><tbody>' + rows.map((row,index) => '<tr>' + row.map((value,column) => '<td title="' + esc(value) + '">' + (column === 2 && tones[index] ? '<span class="quota-percent" data-cockpit-quota-tone="' + tones[index] + '">' + esc(value) + '</span>' : esc(value)) + '</td>').join('') + '</tr>').join('') + '</tbody></table>';
  }
  function saving(s) { return Boolean(s.pending?.choice?.target && loading(s)); }
  const choiceDriver = kind => ['antigravity','workbuddy'].includes(kind) ? kind : 'codex';
  function footerChoice(root) {
    const current = binding(root);
    if (!current || root.usageState?.__remoteService || root.usageState?.__acp) return null;
    if (!root.threadId) return root.draftChoice?.binding === current ? root.draftChoice : null;
    const chat = root.usageState[root.threadId];
    const snapshot = chat?.threadId === root.threadId && chat.accountChoice?.binding === current
      ? chat.accountChoice : null;
    const s = root.dialogState;
    if (s?.threadId !== root.threadId || s.binding !== current) return snapshot;
    // The save reply may arrive before the next metrics poll. An older
    // snapshot must not undo a successful pin or a return to automatic mode.
    if (root.quotaDetailsOpen && s.pending?.choice) accept(root);
    if (!snapshot || s.accountChoice?.revision > snapshot.revision) return s.accountChoice || snapshot;
    return snapshot;
  }
  function choiceExhausted(item, model) {
    if (item?.driver !== 'codex') return false;
    return /^gpt[\s-]*reserve$/i.test(String(model || '').trim()) ? item.reserveExhausted : item.exhausted;
  }
  function openPicker(root, page = 0) {
    const s = state(root);
    if (!s.accountChoice || !s.binding || saving(s) || root.hostAvailable === false) return;
    const driver = choiceDriver(s.poolKind);
    if (!s.threadId && !root.draftPrototype) {
      root.draftPrototype = draftPrototype().catch(() => null);
    }
    s.picker = {driver, page, items:[]};
    issue(root,null,false,'accounts',{driver,page});
  }
  function dismissPicker(root, restoreFocus = true) {
    const s = state(root);
    if (!s.picker) return false;
    s.picker = null;
    s.returnToChoice = restoreFocus;
    if (!saving(s)) issue(root);
    root.render();
    return true;
  }
  function identityLabel(item) {
    const name = item.name || (item.plan === 'API_KEY' ? label('choiceApiKey') : label('choiceUnknown'));
    return '<span class="choice-name" title="' + esc(name) + '">' + esc(name) + '</span>' + accountBadge(item.plan,item.driver);
  }
  function sessionAccounts(root,input,recent) {
    const s = state(root);
    const identity = recent ? '<div class="choice-recent"><span title="' + esc(label('recentAccountHint')) + '">'
      + esc(label('recentAccount')) + '</span>' + identityLabel({name:recent,plan:s.session?.plan,
        driver:s.session?.accountPlatform?.toLowerCase()}) + '</div>' : '';
    if (!input.allowChoice || !s.accountChoice || !s.binding || s.available !== true) {
      return identity ? '<div class="session-accounts">' + identity + '</div>' : '';
    }
    const selected = s.accountChoice.selected;
    const value = selected ? identityLabel(selected) : '<span class="choice-name">' + esc(label('choiceAuto')) + '</span>';
    const inactive = selected?.unavailable || selected?.paused
      || (selected?.driver && selected.driver !== choiceDriver(input.badgeKind));
    const current = footerChoice(root);
    const quota = current?.revision === s.accountChoice.revision ? current.selected : selected;
    const exhausted = !inactive && choiceExhausted(quota, input.selectedModel);
    const warning = inactive ? 'choiceUnavailable' : exhausted ? 'choiceExhaustedHint' : '';
    const restore = warning && s.threadId ? '<button type="button" class="retry" data-cockpit-dialog-action="restore-auto"'
      + (saving(s) || s.choiceError || root.hostAvailable === false ? ' disabled' : '') + '>' + esc(label('choiceRestore')) + '</button>' : '';
    return '<div class="session-accounts">' + identity
      + '<div class="choice-next"><span>' + esc(label(s.threadId ? 'choiceNext' : 'account')) + '</span>'
      + '<button class="choice-trigger" type="button" data-cockpit-dialog-action="choose" aria-haspopup="dialog" aria-expanded="'
      + Boolean(s.picker) + '" aria-label="' + esc(label(s.threadId ? 'choiceNext' : 'account') + ' · ' + (selected?.name || label(selected ? 'choiceUnknown' : 'choiceAuto')))
      + '"' + (saving(s) || root.hostAvailable === false ? ' disabled' : '') + '>'
      + value + '<i class="pool-chevron" aria-hidden="true"></i></button></div></div>'
      + (warning ? '<div class="choice-inactive"><span>' + esc(label(warning)) + '</span>' + restore + '</div>' : '');
  }
  function choiceQuota(item, input) {
    if (item.paused) return esc(label('choicePaused'));
    if (item.unavailable) return esc(label('choiceUnknown'));
    if (choiceExhausted(item, input.selectedModel)) return '<span data-cockpit-quota-tone="critical">' + esc(label('choiceExhausted')) + '</span>';
    if (item.stale) return esc(label('providerQuotaStale'));
    const fields = [];
    if (item.driver === 'codex') {
      if (finite(item.fiveHour)) fields.push(esc(fiveHourLabel) + ' ' + quotaPercentage(item.fiveHour));
      if (finite(item.weekly)) fields.push(esc(weeklyLabel) + ' ' + quotaPercentage(item.weekly));
    } else {
      const windows = item.windows || [];
      const model = String(input.selectedModel || '').replace(/^.*?antigravity(?:\/|\s*·\s*)/i,'').trim();
      if (item.driver === 'antigravity' && quotaSelection) {
        const selected = quotaSelection.relevantWindows(windows,{driver:item.driver,model,modelLabel:model},item.groups);
        for (const w of selected) {
          if (finite(w.remainingPercent)) fields.push(esc(periodLabel(w) || w.label || w.id) + ' ' + quotaPercentage(w.remainingPercent));
        }
      }
      const credits = item.credits ?? windows.find(w => finite(w.remainingAmount))?.remainingAmount;
      if (finite(credits)) fields.push(esc(label('aiCredits')) + ' ' + esc(credits.toLocaleString(input.locale,{maximumFractionDigits:2})));
    }
    return fields.join(' · ') || esc(missingLabel);
  }
  function pickerHtml(root, input) {
    const s = state(root), picker = s.picker;
    if (!picker || !input.allowChoice || s.tab !== 'overview') return '';
    const pending = loading(s), disabled = pending || Boolean(s.choiceError) || root.hostAvailable === false;
    const current = s.accountChoice?.selected?.reference || (s.accountChoice?.selected ? '' : 'auto');
    const option = item => {
      const ref = item?.reference || 'auto';
      return '<button class="choice-option" type="button" data-cockpit-dialog-action="select" data-value="' + esc(ref)
        + '" aria-pressed="' + (ref === current) + '"' + (disabled || item?.paused || item?.unavailable ? ' disabled' : '') + '>'
        + '<span class="choice-identity">' + (item ? identityLabel(item) : esc(label('choiceAuto'))) + '</span>'
        + (item ? '<span class="choice-quota">' + choiceQuota(item,input) + '</span>' : '')
        + '<span class="choice-check" aria-hidden="true">' + (current === ref ? '✓' : '') + '</span></button>';
    };
    const pageButton = (key,index,blocked) => '<button class="choice-page" type="button" data-cockpit-dialog-action="account-page" data-value="'
      + index + '"' + (blocked || disabled ? ' disabled' : '') + '>' + esc(label(key)) + '</button>';
    return '<div class="choice-popover" role="dialog" aria-label="' + esc(label(s.threadId ? 'choiceNext' : 'account')) + '">'
      + '<div class="choice-top"><span>' + esc(label('choiceHint')) + '</span><button class="close" type="button" data-cockpit-dialog-action="account-close" aria-label="' + esc(closeLabel) + '">×</button></div>'
      + '<div class="choice-list" aria-busy="' + pending + '">' + option(null) + picker.items.map(option).join('')
      + (!pending && !s.choiceError && !picker.items.length ? '<p class="empty-state">' + esc(label('choiceEmpty')) + '</p>' : '') + '</div>'
      + (picker.page || picker.more ? '<div class="choice-paging">' + pageButton('choicePrevPage',picker.page-1,picker.page === 0)
        + '<span>' + (picker.page+1) + '</span>' + pageButton('choiceNextPage',picker.page+1,!picker.more) + '</div>' : '')
      + '</div>';
  }
  function positionPicker(details) {
    const picker = details.querySelector('.choice-popover'), trigger = details.querySelector('.choice-trigger');
    if (!picker || !trigger) return;
    const rect = details.getBoundingClientRect(), anchor = trigger.getBoundingClientRect();
    const top = (details.querySelector('.tabs')?.getBoundingClientRect().bottom || rect.top) - rect.top + 6;
    const bottom = (details.querySelector('.footer')?.getBoundingClientRect().top || rect.bottom) - rect.top - 6;
    const above = anchor.top - rect.top - top - 5, below = bottom - (anchor.bottom - rect.top) - 5;
    const room = Math.max(above,below);
    const height = Math.max(0,Math.min(320,bottom-top,room >= 160 ? room : bottom-top));
    picker.style.maxHeight = height + 'px';
    const actual = picker.getBoundingClientRect().height;
    const y = above > below ? anchor.top - rect.top - actual - 5 : anchor.bottom - rect.top + 5;
    picker.style.top = Math.max(top,Math.min(y,bottom-actual)) + 'px';
  }
  function overview(root, input) {
    const s = state(root), summary = s.summary, session = s.session;
    const locale = input.locale;
    const recent = [session?.accountPlatform, session?.accountDisplayName ||
      (session?.accountReference ? label('account') + ' · ' + session.accountReference : '')].filter(Boolean).join(' · ');
    const sessionModel = session?.requestedModel || session?.model || input.direct?.model || missingLabel;
    const statsTitle = summary?.incomplete ? label('verifiedStatistics') : label('statistics');
    const statsHint = summary?.incomplete ? label('excludedHistory').replace(/\{\{\s*count\s*\}\}/g, String(summary.excludedUnknownRequests || 0)) : '';
    const successRate = summary && summary.requests > 0 && finite(summary.successRequests) ? percentage(summary.successRequests / summary.requests * 100) : missingLabel;
    const cost = usd(summary?.estimatedCostUsd);
    const dateOptions = root.usageState?.__remoteService ? {timeZone:'UTC'} : undefined;
    const range = summary && finite(summary.sinceMs) && finite(summary.untilMs) ? new Date(summary.sinceMs).toLocaleDateString(locale,dateOptions) + ' — ' + new Date(Math.max(summary.sinceMs,summary.untilMs - 1)).toLocaleDateString(locale,dateOptions) : missingLabel;
    const responseSpeeds = input.speedDetails
      ? '<dl class="response-speeds">' + input.speedDetails.map(([name, value]) =>
        '<dt title="' + esc(name) + '">' + esc(name) + '</dt><dd>' + metricValue(value) + '</dd>').join('') + '</dl>'
      : '';
    const speedMetrics = input.speedDetails ? '' :
      (input.latestSpeed ? metric(input.speedLabel, input.latestSpeed) : '')
      + metric(label('averageSpeed'),input.averageSpeed || missingLabel);
    const sessionMetrics = (input.contextDetail ? metric(input.contextLabel, input.contextDetail) : '')
      + (input.showSessionMetrics === false ? '' : speedMetrics + metric(label('averageCache'),input.averageCache || missingLabel)
      + metric(label('firstResponse'),ms(session?.firstResponseMs ?? input.direct?.firstResponseMs)) + responseSpeeds);
    const updated = input.direct ? '' : updatedStamp(input, 'quota-updated');
    const heading = root.usageState?.__remoteService?.product === 'cockpit-tools' ? label('remoteBudget')
      : !root.usageState?.__remoteService && input.badgeKind === 'deepseek' ? balanceLabel : label('quotaTitle');
    const quotaSection = '<div class="overview-sections"><section class="business-section quota-block" data-resource-kind="' + esc(input.badgeKind) + '"><div class="business-label"><h3 class="section-title">' + dot('purple') + esc(heading) + '</h3></div><div class="business-content">' + quotaContent(root,input) + (updated ? '<div class="health">' + updated + '</div>' : '') + '</div></section>';
    if (quotaOnly(root)) return quotaSection + '</div>';
    return quotaSection + '<section class="business-section session-block"><div class="business-label"><h3 class="section-title">' + dot('blue') + esc(label('session')) + '</h3></div><div class="business-content">'
      + sessionAccounts(root,input,recent) + '<div class="session-metrics"><dl class="session-metric model"><dt>' + esc(label('model')) + '</dt><dd title="' + esc(sessionModel) + '">' + esc(sessionModel) + '</dd>'
      + (session?.upstreamModel && session.upstreamModel !== sessionModel ? '<dd class="metric-sub" title="' + esc(session.upstreamModel) + '">↳ ' + esc(session.upstreamModel) + '</dd>' : '') + '<dd class="metric-sub">' + esc(session?.reasoningEffort || '') + '</dd></dl>'
      + sessionMetrics + '</div></div></section>'
      + (input.direct ? '' : '<section class="business-section stats-block"><div class="business-label"><h3 class="section-title" title="' + esc(statsHint) + '">' + dot('green') + esc(statsTitle) + '</h3>' + segmented('period',[['today','periodToday'],['week','periodWeek']],s.period) + '</div><div class="business-content"><div class="stats-grid">'
      + '<dl><dt>' + esc(label('requestsCount')) + '</dt><dd>' + number(summary?.requests,locale) + '</dd><dd class="stats-sub">' + esc(label('successRate')) + ' ' + esc(successRate) + '</dd></dl>'
      + '<dl><dt>' + esc(label('totalTokens')) + '</dt><dd>' + number(summary?.totalTokens,locale) + '</dd></dl><dl><dt>' + esc(label('estimatedValue')) + '</dt><dd class="value">' + esc(cost) + '</dd></dl><dl><dt>' + esc(label('avgLatency')) + '</dt><dd>' + metricValue(ms(summary?.averageLatencyMs)) + '</dd></dl></div><p class="stats-date">' + esc(range) + '</p></div></section>') + '</div>';
  }
  function logs(root, locale) {
    const s = state(root), busy = loading(s);
    const remote = isRemoteLogView(root, s);
    const empty = root.hostAvailable === false ? label('hostUnavailable') : s.error ? label('dataFailed') : busy ? label('loading')
      : !s.threadId && s.scope === 'chat' || s.unavailableReason === 'unlinked_session' ? label('unlinkedSession')
      : s.available === false ? unavailableText(s) : label('noRequests');
    return '<section class="logs-view"><div class="log-toolbar">' + segmented('scope',[['chat','scopeChat'],['service',remote ? 'remoteKeyScope' : 'scopeService']],s.scope) + '<span class="log-caption">' + esc(label('newestFirst')) + '</span></div>'
      + '<div class="request-scroll" role="region" tabindex="0" aria-label="' + esc(label('requestsTitle')) + '"><table class="request-table"><colgroup>' + ['time','account','model','token','performance','result'].map(name => '<col class="' + name + '-col">').join('') + '</colgroup><thead><tr>'
      + ['requestTime',remote ? 'requestId' : 'account','model','token','performance','result'].map(key => '<th scope="col">' + esc(label(key)) + '</th>').join('') + '</tr></thead><tbody>' + s.rows.map(row => requestRow(row,remote,locale)).join('')
      + (!s.rows.length ? '<tr><td colspan="6" class="empty-state">' + esc(empty) + '</td></tr>' : '') + '</tbody></table></div><div class="load-more-row"><span class="records-count" role="status" aria-live="polite">'
      + esc(label('shownRows').replace(/\{\{\s*count\s*\}\}/g, String(s.rows.length))) + '</span><button class="load-more" type="button" data-cockpit-dialog-action="more"' + (busy || (remote && (!s.nextCursor || s.rows.length >= 200)) || (s.scope === 'chat' && !s.threadId) || root.hostAvailable === false ? ' disabled' : '') + '>'
      + esc(label('more')) + '</button></div></section>';
  }
  function isRemoteLogView(root, s) {
    return s.remoteLogs ?? Boolean(root.usageState?.__remoteService);
  }
  function fit(details, availableHeight = Infinity) {
    const width = details.getBoundingClientRect().width;
    const chrome = ['.topbar','.tabs','.footer'].reduce((height, selector) => height + (details.querySelector(selector)?.getBoundingClientRect().height || 0), 2);
    const key = width + '|' + chrome + '|' + details.__cockpitOverviewHtml;
    if (details.__cockpitDialogSize?.key !== key) {
      // Measure the same overview at the actual dialog width, regardless of the
      // selected tab. The temporary probe never enters focus or scroll layout.
      const probe = document.createElement('div');
      probe.setAttribute('class','panel cockpit-usage-measure');
      probe.setAttribute('aria-hidden','true');
      probe.setAttribute('inert','');
      probe.innerHTML = details.__cockpitOverviewHtml;
      details.appendChild(probe);
      const height = probe.getBoundingClientRect().height;
      probe.remove();
      if (!Number.isFinite(height) || height <= 0) return;
      details.__cockpitDialogSize = {key,height:Math.ceil(chrome + height)};
    }
    details.style.height = Math.min(details.__cockpitDialogSize.height,700,window.innerHeight * 0.85,
      Math.max(0,window.innerHeight - 32), Math.max(chrome, availableHeight)) + 'px';
  }
  function place(details, host, fitAbove = false) {
    const anchor = host.getBoundingClientRect();
    const width = Math.min(660, Math.max(0, window.innerWidth - 24));
    details.style.width = width + 'px';
    details.style.left = Math.max(12, Math.min(anchor.left + (anchor.width - width) / 2, window.innerWidth - width - 12)) + 'px';
    fit(details, fitAbove ? anchor.top - 20 : Infinity);
    const height = details.getBoundingClientRect().height;
    details.style.top = Math.max(12, Math.min(anchor.top - height - 8, window.innerHeight - height - 12)) + 'px';
    positionPicker(details);
  }
  function unavailableText(s) {
    const keys = {unlinked_session:'unlinkedSession',remote_unsupported:'remoteUpgradeRequired',remote_unreachable:'dataFailed',statistics_preparing:'remotePreparing'};
    return label(keys[s.unavailableReason] || 'serviceUnavailable');
  }
  function render(root, details, input) {
    const hideTabs = input.direct || quotaOnly(root);
    if (!hideTabs) query(root);
    const s = state(root);
    if (!s.openPools || input.badgeKind !== s.poolKind) {
      s.poolKind = input.badgeKind;
      s.openPools = Object.create(null);
      if (s.picker && !saving(s)) {
        s.picker = null;
        issue(root);
      }
    }
    const busy = loading(s);
    const disabled = root.refreshing || root.hostAvailable === false || saving(s);
    const unavailable = s.available === false ? unavailableText(s) : '';
    const readError = s.tab === 'logs' && !root.refreshing && root.usageState?.__quotaReadError;
    const error = s.choiceError ? label(s.choiceError) : root.refreshError ? usageLabels[root.refreshError] || label('refreshFailed')
      : s.error ? label('dataFailed') : unavailable || (readError ? label(readError) : '');
    details.__cockpitOverviewHtml = overview(root,input);
    const html = '<header class="topbar"><span>' + esc(label('title')) + '</span><button class="close" type="button" data-cockpit-quota-close aria-label="' + esc(closeLabel) + '">×</button></header>'
      + (hideTabs ? '' : '<nav class="tabs" role="tablist" aria-label="' + esc(label('title')) + '">' + [['overview','overview'],['logs','requestsTitle']].map(([value,key]) => '<button class="tab" role="tab" id="cockpit-dialog-tab-' + value + '" aria-controls="cockpit-dialog-panel" aria-selected="' + (s.tab === value) + '" tabindex="' + (s.tab === value ? '0' : '-1') + '" type="button" data-cockpit-dialog-action="tab" data-value="' + value + '">' + esc(label(key)) + '</button>').join('') + '</nav>')
      + '<div id="cockpit-dialog-panel"' + (hideTabs ? '' : ' role="tabpanel" aria-labelledby="cockpit-dialog-tab-' + s.tab + '"') + ' class="panel modal-body cockpit-usage-body" data-view="' + s.tab + '">' + (s.tab === 'overview' ? details.__cockpitOverviewHtml : logs(root,input.locale)) + '</div>'
      + '<footer class="footer"><div class="cockpit-usage-feedback" role="status" aria-live="polite">' + (error ? '<span role="alert" data-cockpit-quota-error>' + esc(error) + '</span>' : '')
      + (s.choiceSaved ? '<span class="choice-saved">' + esc(label('choiceSaved')) + '</span>' : '')
      + (s.error || s.available === false || s.choiceError ? '<button type="button" class="retry" data-cockpit-dialog-action="retry">' + esc(label('retry')) + '</button>' : '')
      + (root.hostAvailable === false ? '<span>' + esc(label('hostUnavailable')) + '</span>' : busy ? '<span class="feedback">' + esc(label('loading')) + '</span>' : '')
      + '</div>' + (input.canRefresh === false ? '' : '<button class="refresh" type="button" data-cockpit-quota-refresh' + (disabled ? ' disabled' : '') + '>' + esc(root.refreshing ? label('refreshing') : label('refreshData')) + '</button>') + '</footer>' + pickerHtml(root,input);
    if (details.__cockpitDialogHtml !== html) {
      const body = details.querySelector('.cockpit-usage-body'), scroll = details.querySelector('.request-scroll');
      const top = body?.scrollTop || 0, listTop = scroll?.scrollTop || 0;
      const pickerTop = details.querySelector('.choice-list')?.scrollTop || 0;
      const active = document.activeElement;
      let selector = null;
      if (details.contains(active)) {
        if (active?.hasAttribute('data-cockpit-quota-refresh')) selector = '[data-cockpit-quota-refresh]';
        else if (active?.hasAttribute('data-cockpit-quota-close')) selector = '[data-cockpit-quota-close]';
        else if (active?.getAttribute('class')?.split(' ').includes('request-scroll')) selector = '.request-scroll';
        else if (active?.hasAttribute('data-cockpit-dialog-action')) {
          const action = active.getAttribute('data-cockpit-dialog-action'), value = active.getAttribute('data-value');
          if (action === 'pool' && ['codex','workbuddy','antigravity'].includes(value)) selector = '[data-cockpit-dialog-action="pool"][data-value="' + value + '"]';
          else if (['choose','account-close'].includes(action)) selector = '[data-cockpit-dialog-action="' + action + '"]';
          else if (action === 'select' && /^(auto|[a-f0-9]{64})$/.test(value)) selector = '[data-cockpit-dialog-action="select"][data-value="' + value + '"]';
          else if (['tab','scope','period','more','retry'].includes(action)) selector = '[data-cockpit-dialog-action="' + action + '"]' + (['overview','logs','chat','service','today','week'].includes(value) ? '[data-value="' + value + '"]' : '');
        }
      }
      details.innerHTML = html; details.__cockpitDialogHtml = html;
      if (details.querySelector('.cockpit-usage-body')) details.querySelector('.cockpit-usage-body').scrollTop = top;
      if (details.querySelector('.request-scroll')) details.querySelector('.request-scroll').scrollTop = listTop;
      if (details.querySelector('.choice-list')) details.querySelector('.choice-list').scrollTop = s.focusOption ? 0 : pickerTop;
      if (selector) {
        const target = details.querySelector(selector);
        (target?.disabled ? details.querySelector('.request-scroll') : target)?.focus({preventScroll:true});
      }
    }
    if (s.resetScroll) {
      for (const selector of ['.cockpit-usage-body','.request-scroll']) { const node = details.querySelector(selector); if (node) node.scrollTop = 0; }
      s.resetScroll = false;
    }
    if (s.returnToChoice) {
      details.querySelector('.choice-trigger')?.focus({preventScroll:true});
      s.returnToChoice = false;
    }
    if (s.focusOption) {
      const options = [...details.querySelectorAll('.choice-option')].filter(button => !button.disabled);
      const selected = options.find(button => button.getAttribute('aria-pressed') === 'true') || options[0];
      selected?.focus({preventScroll:true});
      selected?.scrollIntoView?.({block:'nearest'});
      s.focusOption = false;
    }
    if (error && details.__cockpitDialogError !== error) {
      details.querySelector('[data-cockpit-quota-error]')?.scrollIntoView?.({block:'nearest'});
    }
    details.__cockpitDialogError = error;
    // Let buttons handle their own clicks before a redraw replaces their nodes.
    details.onclick = s.picker ? event => {
      if (!event.target.closest('.choice-popover, button')) dismissPicker(root, false);
    } : null;
    details.querySelectorAll('[data-cockpit-dialog-action]').forEach(button => {
      const kind = button.getAttribute('data-cockpit-dialog-action');
      if (saving(s) && kind !== 'account-close') button.disabled = true;
      button.onclick = () => {
        if (button.disabled || s !== root.dialogState || !details.contains(button)) return;
        const action = button.getAttribute('data-cockpit-dialog-action'), value = button.getAttribute('data-value');
        if (action === 'account-close') { dismissPicker(root); return; }
        if (saving(s)) return;
        if (action === 'choose') {
          if (s.picker) { dismissPicker(root); return; }
          openPicker(root);
        }
        else if (action === 'restore-auto' && s.threadId && s.accountChoice?.selected && !s.choiceError
            && root.hostAvailable !== false && root.threadId === s.threadId && binding(root) === s.binding) {
          issue(root,null,false,'accounts',{driver:choiceDriver(s.poolKind),page:0,target:'auto',revision:s.accountChoice.revision});
        }
        else if (action === 'account-page' && s.picker && !loading(s)) openPicker(root, Number(value));
        else if (action === 'select' && s.picker && !loading(s) && !s.choiceError && root.hostAvailable !== false) {
          if (value !== 'auto' && !s.picker.items.some(item => item.reference === value && !item.paused && !item.unavailable)) return;
          if (button.getAttribute('aria-pressed') === 'true') { dismissPicker(root); return; }
          if (!s.threadId) {
            const picker = s.picker;
            const selected = picker.items.find(item => item.reference === value) || null;
            if (!selected) {
              clearDraft(root);
              s.accountChoice = {revision:0,selected:null};
              s.picker = null;
              s.returnToChoice = true;
              root.render();
              return;
            }
            const loadProto = () => (root.draftPrototype || (root.draftPrototype = draftPrototype().catch(() => null)));
            loadProto().then(async proto => {
              if (!proto) {
                delete root.draftPrototype;
                proto = await loadProto();
              }
              if (s !== root.dialogState || picker !== s.picker || binding(root) !== s.binding) return;
              if (!proto) {
                delete root.draftPrototype;
                s.choiceError = 'choiceFailed';
                root.render();
                return;
              }
              try {
                armDraft(root,selected,proto);
                s.accountChoice = {revision:0,selected};
                s.picker = null;
                s.returnToChoice = true;
              } catch { s.choiceError = 'choiceFailed'; }
              root.render();
            });
            return;
          }
          issue(root,null,false,'accounts',{driver:s.picker.driver,page:s.picker.page,target:value,revision:s.accountChoice.revision});
        }
        else if (action === 'pool' && Object.hasOwn(s, 'openPools')) {
          s.openPools[value] = button.getAttribute('aria-expanded') !== 'true';
        }
        else if (action === 'tab' && ['overview','logs'].includes(value)) { if (s.tab === value) return; s.picker = null; s.tab = value; s.resetScroll = true; s.paged = false; issue(root); }
        else if (action === 'scope' && ['chat','service'].includes(value)) {
          if (s.scope === value) return;
          s.scopeCaches[s.scope] = {rows:s.rows,nextCursor:s.nextCursor,paged:s.paged,loaded:s.loaded,available:s.available,unavailableReason:s.unavailableReason};
          s.scope = value; s.resetScroll = true;
          Object.assign(s,s.scopeCaches[value] || {rows:[],nextCursor:null,paged:false,loaded:false,available:null,unavailableReason:null});
          issue(root);
        }
        else if (action === 'period' && ['today','week'].includes(value)) { if (s.period === value) return; s.picker = null; s.period = value; s.summary = s.summaryCaches[value] || null; issue(root); }
        else if (action === 'more' && (s.scope === 'service' || s.threadId)) {
          if (isRemoteLogView(root, s)) {if(s.nextCursor && s.rows.length < 200) issue(root,s.nextCursor,true,'logs');}
          else issue(root,null,false,'openLogs');
        }
        else if (action === 'retry' && s.choiceError) {
          if (s.picker) openPicker(root,s.picker.page);
          else issue(root);
        }
        else if (action === 'retry') { issue(root,s.pending?.cursor || null,false,s.pending?.view); }
        else return;
        root.render();
      };
      if (kind === 'select') button.onkeydown = event => {
        const items = [...details.querySelectorAll('.choice-option')].filter(item => !item.disabled);
        if (!items.length) return;
        const index = items.indexOf(button);
        const next = {ArrowDown:(index+1)%items.length,ArrowUp:(index+items.length-1)%items.length,Home:0,End:items.length-1}[event.key];
        if (next == null) return;
        event.preventDefault(); event.stopPropagation(); items[next].focus();
      };
      if (kind === 'tab') button.onkeydown = event => {
        if (saving(s)) return;
        let next;
        if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') next = s.tab === 'overview' ? 'logs' : 'overview';
        else if (event.key === 'Home') next = 'overview';
        else if (event.key === 'End') next = 'logs';
        else return;
        event.preventDefault(); if (next !== s.tab) { s.picker = null; s.tab = next; s.resetScroll = true; s.paged = false; issue(root); root.render(); }
        details.querySelector('[data-cockpit-dialog-action="tab"][data-value="' + next + '"]')?.focus();
      };
    });
  }
  return {render, place, relayFields, query, clearDraft, reset, cancel, refresh, dismissPicker, rowSpeed, quotaTone, badge, accountBadge, platformKind, poolFields, footerChoice, choiceExhausted};
})()
