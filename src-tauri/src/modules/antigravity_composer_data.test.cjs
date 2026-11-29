const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');
const { runInNewContext, runInThisContext } = require('node:vm');

const { quotaWindows, sessionMetrics, formatQuotaReset } = runInThisContext(readFileSync(
  join(__dirname, 'antigravity_composer_data.js'), 'utf8',
));
const formatContextUsage = runInThisContext(readFileSync(join(__dirname, 'composer_context_usage.js'), 'utf8'));

test('quota reset is compact in the configured language and handles elapsed or missing values', () => {
  const now = Date.parse('2026-11-29T10:00:00Z');
  assert.equal(formatQuotaReset('2026-12-01T10:00:00Z', 'en', now), 'in 2 days');
  assert.match(formatQuotaReset('2026-11-29T13:00:00Z', 'zh-CN', now), /3\s*小时/);
  assert.equal(formatQuotaReset('2026-11-29T10:00:00Z', 'en', now), 'now');
  assert.equal(formatQuotaReset('invalid', 'en', now), null);
  assert.equal(formatQuotaReset(null, 'en', now), null);
});

function mountComposer(metadata = null, reportedSummary = null) {
  const focused = [];
  let deliver;
  const createNode = (left = 0, right = 100) => {
    const bounds = { left, right, top: 700, height: 30 };
    const attributes = new Map();
    const node = {
      children: [], style: {}, listeners: new Map(), nodeType: 1,
      getAttribute: name => attributes.get(name) ?? null,
      setAttribute: (name, value) => attributes.set(name, value),
      removeAttribute: name => attributes.delete(name),
      getBoundingClientRect: () => bounds,
      getClientRects: () => [bounds],
      matches(selectors) {
        return selectors.split(/,\s*/).some(selector => {
          if (selector === '.agy-overlay-item') return attributes.get('class') === 'agy-overlay-item';
          const parts = /^\[([^=\]]+)(?:="([^"]+)")?\]$/.exec(selector);
          return parts && attributes.has(parts[1]) && (parts[2] === undefined || attributes.get(parts[1]) === parts[2]);
        });
      },
      closest(selector) { return this.matches(selector) ? this : this.parentElement?.closest?.(selector) ?? null; },
      querySelectorAll(selector) {
        return this.children.flatMap(child => [
          ...(child.matches(selector) ? [child] : []), ...child.querySelectorAll(selector),
        ]);
      },
      querySelector(selector) { return this.querySelectorAll(selector)[0] ?? null; },
      append(...children) {
        for (const child of children) {
          child.remove();
          this.children.push(child);
          child.parentElement = this;
        }
      },
      remove() {
        if (this.parentElement?.children) {
          const siblings = this.parentElement.children;
          siblings.splice(siblings.indexOf(this), 1);
          this.parentElement = null;
        }
      },
      replaceChildren(...children) {
        for (const child of [...this.children]) child.remove();
        this.append(...children);
      },
      addEventListener(name, callback) { this.listeners.set(name, callback); },
      focus() { focused.push(this); },
    };
    return node;
  };
  const picker = createNode(30, 175);
  picker.innerText = 'Gemini 4 Hydrogen\nHigh';
  picker.setAttribute('data-testid', 'model-selector-trigger');
  const conversation = createNode();
  conversation.setAttribute('data-cascade-id', 'test-conversation');
  const footer = createNode(20, 800);
  footer.parentElement = { querySelectorAll: () => [conversation] };
  footer.querySelector = () => picker;
  const left = createNode(20, 180);
  left.querySelectorAll = () => [picker];
  footer.append(left, createNode(620, 800));
  const body = createNode();
  const head = createNode();
  const listeners = new Map();
  const requestSignals = [];
  const window = {
    addEventListener(name, callback, { signal } = {}) {
      listeners.set(name, callback);
      signal?.addEventListener('abort', () => listeners.delete(name));
    },
  };
  window.top = window;
  const script = runInNewContext(readFileSync(join(__dirname, 'antigravity_composer_status.js'), 'utf8'), {
    window, location: { protocol: 'https:', hostname: '127.0.0.1' },
    document: {
      body, head, querySelector: () => footer,
      querySelectorAll: selector => selector.includes('data-agent-composer-root') ? [footer] : body.querySelectorAll(selector),
      createElement: () => createNode(),
      getElementById: id => body.querySelector(`[id="${id}"]`),
    },
    localStorage: { getItem: () => metadata || reportedSummary ? 'fixture-token' : null },
    fetch: async (url, { signal }) => {
      requestSignals.push(signal);
      const method = url.split('/').at(-1);
      const body = {
        RetrieveUserQuotaSummary: reportedSummary,
        GetCascadeTrajectory: { numTotalGeneratorMetadata: metadata?.length },
        GetCascadeTrajectoryGeneratorMetadata: { generatorMetadata: metadata },
      }[method] ?? {};
      return { ok: true, json: async () => body };
    },
    AbortController, AbortSignal,
    Node: { ELEMENT_NODE: 1, TEXT_NODE: 3 },
    getComputedStyle: () => ({ visibility: 'visible' }),
    ResizeObserver: class { disconnect() {} observe() {} },
    MutationObserver: class {
      constructor(callback) { deliver = callback; }
      observe() {}
      disconnect() { deliver = undefined; }
    },
    requestAnimationFrame: callback => callback(), innerWidth: 800, innerHeight: 750,
  });
  const summary = reportedSummary ?? { groups: [
    { modelIds: ['Gemini 4 Hydrogen'], buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.99 }] },
    { modelIds: ['Gemini 4 Neon'], buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.42 }] },
  ] };
  const settings = {
    missing: '—', fiveHour: '5h', weekly: 'Weekly', noData: 'No data', token: 'Token',
    resetsAt: 'Resets', unknown: 'Unknown',
    responseSpeed: 'Response speed', overallSpeed: 'Speed incl. thinking', streamingSpeed: 'Streaming speed',
  };
  const data = {
    quotaWindows: (response, status, model) => quotaWindows(reportedSummary ? response : summary, status, model),
    formatQuotaReset,
    sessionMetrics,
  };

  const mount = () => script(settings, data, [], formatContextUsage);
  assert.equal(mount(), true);
  const [capsule, details] = body.children;
  return {
    picker, capsule, details, listeners, focused, body, head, createNode, requestSignals, mount, window,
    changed: (...records) => deliver?.(records),
    refresh: () => window.__cockpitAntigravityComposer.refresh(settings),
    dispose: () => window.__cockpitAntigravityComposer.dispose(),
  };
}

test('disabling the quota capsule removes the open UI and cancels requests until it is remounted', () => {
  const summary = { groups: [{ modelIds: ['Gemini 4 Hydrogen'],
    buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.99 }] }] };
  const { capsule, details, body, head, listeners, requestSignals, dispose, mount } =
    mountComposer(null, summary);
  capsule.listeners.get('click')();
  assert.equal(details.hidden, false);
  assert.ok(requestSignals.length > 0);

  dispose();
  assert.equal(body.children.length, 0);
  assert.equal(head.children.length, 0);
  assert.equal(listeners.size, 0);
  assert.ok(requestSignals.every(signal => signal.aborted));

  assert.equal(mount(), true);
  assert.equal(body.children.length, 2);
  assert.equal(head.children.length, 1);
  assert.notEqual(body.children[0], capsule);
  assert.equal(requestSignals.at(-1).aborted, false);
});

test('the Antigravity footer uses the visible model label and stays visible while the label is unavailable', () => {
  const { picker, capsule, details, refresh } = mountComposer();
  const metricKeys = () => Array.from(capsule.children, metric => metric.getAttribute('data-cockpit-metric-key'));
  const quotaValue = () => capsule.children[0].children.at(-1).textContent;
  assert.equal(capsule.hidden, false);
  assert.deepEqual(metricKeys(), ['quota', 'context', 'speed']);
  assert.equal(quotaValue(), '99%');

  picker.setAttribute('data-model-label', 'Gemini 4 Neon');
  refresh();
  assert.equal(quotaValue(), '42%');

  picker.removeAttribute('data-model-label');
  picker.innerText = '  ';
  refresh();
  assert.equal(capsule.hidden, false);
  assert.deepEqual(metricKeys(), ['context', 'speed']);
  capsule.listeners.get('click')();
  assert.equal(details.hidden, false);
});

test('the footer follows the planner selected inside Orchestrator', () => {
  const { picker, capsule, changed } = mountComposer();
  const quotaValue = () => capsule.children.find(metric =>
    metric.getAttribute('data-cockpit-metric-key') === 'quota')?.children.at(-1).textContent;
  for (const [label, value] of [
    ['Orchestrator Gemini 4 Neon Medium', '42%'],
    ['Orchestrator Gemini 4 Hydrogen High · Extended', '99%'],
    ['Orchestrator Default (Gemini Pro)', undefined],
  ]) {
    picker.setAttribute('data-model-label', label);
    changed({ type: 'attributes', target: picker, attributeName: 'data-model-label' });
    assert.equal(quotaValue(), value, label);
  }
});

test('selecting an Orchestrator planner updates only the composer quota', async () => {
  const summary = { groups: [
    { modelIds: ['Gemini 4 Neon', 'Gemini 4 Argon'], buckets: [
      { bucketId: 'gemini-5h', remainingFraction: 0.42 },
      { bucketId: 'gemini-weekly', remainingFraction: 0.88 },
    ] },
    { buckets: [{ bucketId: 'gemini-carbon-wtu-weekly', remainingFraction: 0 }] },
  ] };
  const { picker, capsule, body, createNode, changed } = mountComposer(null, summary);
  const nativeMenu = createNode();
  nativeMenu.setAttribute('data-testid', 'model-selector-panel');
  const modelPopup = createNode();
  modelPopup.setAttribute('id', 'model-popup');
  modelPopup.append(nativeMenu);
  const setUpRow = (testId, label) => {
    const row = createNode();
    row.setAttribute('class', 'agy-overlay-item');
    row.setAttribute('data-testid', testId);
    row.setAttribute('data-model-label', label);
    const name = createNode();
    name.textContent = label;
    row.append(name);
    return { row, name };
  };
  const neon = setUpRow('model-selector-item', 'Gemini 4 Neon');
  const orchestrator = setUpRow('model-selector-orchestrator', 'Orchestrator');
  nativeMenu.append(neon.row, orchestrator.row);
  const plannerMenu = createNode();
  plannerMenu.setAttribute('id', 'planner-popup');
  const carbon = setUpRow('orchestrator-picker-row', 'Gemini 4 Carbon');
  plannerMenu.append(carbon.row);
  orchestrator.row.setAttribute('aria-controls', 'planner-popup');
  body.append(modelPopup, plannerMenu);
  picker.setAttribute('aria-controls', 'model-popup');
  picker.setAttribute('aria-expanded', 'true');
  changed({ type: 'childList', target: body, addedNodes: [modelPopup, plannerMenu], removedNodes: [] });
  await new Promise(resolve => setImmediate(resolve));

  const showPlanner = (label, quotas) => {
    picker.setAttribute('data-model-label', label);
    changed({ type: 'attributes', target: picker, attributeName: 'data-model-label' });
    assert.deepEqual(capsule.children.filter(metric => metric.getAttribute('data-cockpit-metric-key') === 'quota')
      .map(metric => metric.children.at(-1).textContent), quotas);
    for (const { row, name } of [neon, orchestrator, carbon]) assert.deepEqual(row.children, [name]);
  };
  showPlanner('Orchestrator Gemini 4 Neon Medium', ['42%', '88%']);
  showPlanner('Orchestrator Gemini 4 Carbon High', ['0%']);
  showPlanner('Orchestrator (Neon)', ['42%', '88%']);
  showPlanner('Orchestrator (Carbon)', ['0%']);
  showPlanner('Orchestrator (Argon)', ['42%', '88%']);
});

test('standalone Orchestrator uses its reported quota before its planner pool', () => {
  const summary = { groups: [
    { modelIds: ['Gemini 4 Neon'], buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.92 }] },
    { modelIds: ['gemini-pro-orchestrator-neon'], buckets: [
      { bucketId: 'orchestrator-weekly', remainingFraction: 0.27, resetTime: '2026-12-02T08:00:00Z' },
    ] },
    { buckets: [{ bucketId: 'gemini-carbon-wtu-weekly', remainingFraction: 0.68 }] },
  ] };
  const status = { cascadeModelConfigData: { clientModelConfigs: [
    { label: 'Orchestrator (Neon)', modelId: 'gemini-pro-orchestrator-neon' },
    { label: 'Orchestrator (Carbon)', modelId: 'gemini-pro-orchestrator-carbon',
      quotaInfo: { remainingFraction: 0 } },
  ] } };

  assert.deepEqual(quotaWindows(summary, status, 'Orchestrator (Neon)'), [
    { period: 'weekly', percent: 27, reset: '2026-12-02T08:00:00Z' },
  ]);
  assert.deepEqual(quotaWindows(summary, null, 'Orchestrator (Neon) · Extended').map(window => window.percent), [27]);
  assert.deepEqual(quotaWindows(summary, status, 'Orchestrator (Carbon)').map(window => window.percent), [0]);
  assert.deepEqual(quotaWindows(summary, null, 'Orchestrator (Carbon)').map(window => window.percent), [68]);
});

test('outside pointer presses close the Antigravity quota popover without moving focus', () => {
  const { capsule, details, listeners, focused } = mountComposer();
  capsule.listeners.get('click')();
  assert.equal(details.hidden, false);
  const focusBeforePresses = focused.length;
  const press = nodes => listeners.get('pointerdown')?.({ composedPath: () => nodes });

  press([details.children[0], details]);
  press([capsule.children[0], capsule]);
  assert.equal(details.hidden, false);
  press([{}]);
  assert.equal(details.hidden, true);
  assert.equal(capsule.getAttribute('aria-expanded'), 'false');
  assert.equal(focused.length, focusBeforePresses);
});

test('context rings distinguish unused and unreported context and retain counts in the tooltip', () => {
  const labels = { context: '上下文', token: 'Token', noData: '暂无数据' };
  const amount = `${(315000).toLocaleString()} / ${(490000).toLocaleString()}`;
  assert.deepEqual(formatContextUsage(315000, 490000, labels), {
    percent: '64%', label: '上下文 64%', amount, tooltip: `上下文 64%\n${amount} Token`,
  });
  assert.equal(formatContextUsage(315000, 490000, labels, true).tooltip, `上下文 64%\n≈ ${amount} Token`);
  assert.equal(formatContextUsage(0, 490000, labels).percent, '0%');
  assert.equal(formatContextUsage(500000, 490000, labels).percent, '100%');
  const unreported = { percent: null, label: '上下文 · 暂无数据', amount: null, tooltip: '上下文 · 暂无数据' };
  assert.deepEqual(formatContextUsage(undefined, 490000, labels), unreported);
  assert.deepEqual(formatContextUsage(0, 0, labels), unreported);
});

test('composer quotas follow the selected model’s reported pool and retain real zeroes', () => {
  const summary = { response: { groups: [
    { modelIds: ['MODEL_PLACEHOLDER_H'], buckets: [
      { bucketId: 'gemini-weekly', remainingFraction: 0 },
      { bucketId: 'gemini-5h', remainingFraction: 0.99 },
    ] },
    { description: 'Models within this group: Claude Opus 5.5',
      buckets: [{ bucketId: '3p-5h', remainingFraction: 0.49 }] },
  ] } };
  const status = { userStatus: { cascadeModelConfigData: { clientModelConfigs: [
    { label: 'Gemini 4 Hydrogen', modelOrAlias: { model: 'MODEL_PLACEHOLDER_H' } },
  ] } } };

  assert.deepEqual(quotaWindows(summary, status, '4 Hydrogen High · 1M').map(({ period, percent }) => [period, percent]),
    [['5h', 99], ['weekly', 0]]);
  assert.deepEqual(quotaWindows(summary, status, 'Gemini 4 Hydrogen Extra High').map(({ period, percent }) => [period, percent]),
    [['5h', 99], ['weekly', 0]]);
  assert.deepEqual(quotaWindows(summary, status, 'Gemini 4 Hydrogen (Extra High)').map(({ period, percent }) => [period, percent]),
    [['5h', 99], ['weekly', 0]]);
  assert.deepEqual(quotaWindows(summary, status, 'Claude Opus 5.5 Medium').map(({ percent }) => percent), [49]);
  assert.deepEqual(quotaWindows(summary, status, 'Gemini 4 Argon'), []);
});

test('composer quotas skip the retired Argon bucket and fall back to the shared Gemini pool', () => {
  const status = { userStatus: { cascadeModelConfigData: { clientModelConfigs: [] } } };
  const summary = { response: { groups: [
    { description: 'Models within this group: Gemini 4 Carbon',
      buckets: [{ bucketId: 'gemini-carbon-wtu-weekly', remainingFraction: 0.3 }] },
    { description: 'Models within this group: Gemini 4 Neon',
      buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.71 },
        { bucketId: 'gemini-weekly', remainingFraction: 0.83 }] },
    { description: 'Models within this group: Gemini 4 Argon',
      buckets: [{ bucketId: 'gemini-argon-wtu-weekly', remainingFraction: 0 }] },
  ] } };
  assert.deepEqual(quotaWindows(summary, status, 'Gemini 4 Argon').map(({ period, percent }) => [period, percent]),
    [['5h', 71], ['weekly', 83]]);
});

test('composer quotas dedupe a shared group listing Argon from a retired Argon group', () => {
  const status = { userStatus: { cascadeModelConfigData: { clientModelConfigs: [] } } };
  const summary = { response: { groups: [
    { description: 'Models within this group: Gemini 4 Neon, Gemini 4 Argon',
      buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.71 }] },
    { description: 'Models within this group: Gemini 4 Argon',
      buckets: [{ bucketId: 'gemini-argon-wtu-weekly', remainingFraction: 0 }] },
  ] } };
  assert.deepEqual(quotaWindows(summary, status, 'Gemini 4 Argon').map(({ period, percent }) => [period, percent]),
    [['5h', 71]]);
});

test('composer speed ignores failed, partial, and other-model samples', () => {
  const chatModel = { modelDisplayName: 'Gemini 4 Hydrogen', timeToFirstToken: '1.250s',
    streamingDuration: '2s', usage: { outputTokens: 184, responseOutputTokens: 156 },
    chatStartMetadata: { contextWindowMetadata: { estimatedTokensUsed: '124000', maxContextTokens: '200000' } } };
  const rows = [
    { chatModel },
    { chatModel: { ...chatModel, modelDisplayName: 'Claude Opus 5.5', usage: { outputTokens: 999 } } },
    { chatModel: { ...chatModel, error: 'server failed' } },
    { isStreaming: true, chatModel: { ...chatModel, usage: { outputTokens: 110 } } },
  ];

  assert.deepEqual(sessionMetrics(rows, null, '4 Hydrogen High'), {
    context: { used: 124000, max: 200000 },
    speed: { rate: 48, overallRate: 184 / 3.25, streamingRate: 92,
      first: 1.25, outputTokens: 156, elapsedSeconds: 3.25, totalTokens: 184, streamingSeconds: 2 },
    hasCompletedSample: true,
  });
  assert.deepEqual(sessionMetrics(rows, null, 'Gemini 4 Hydrogen Extra High'), {
    context: { used: 124000, max: 200000 },
    speed: { rate: 48, overallRate: 184 / 3.25, streamingRate: 92,
      first: 1.25, outputTokens: 156, elapsedSeconds: 3.25, totalTokens: 184, streamingSeconds: 2 },
    hasCompletedSample: true,
  });
  assert.equal(sessionMetrics([{ chatModel: { ...chatModel, streamingDuration: undefined } }], null, '4 Hydrogen').speed, null);
});

const measuredModel = {
  modelDisplayName: 'Gemini 4 Hydrogen', timeToFirstToken: '2.816600167s', streamingDuration: '0.653278667s',
  usage: { outputTokens: '328', thinkingOutputTokens: '107', responseOutputTokens: '221' },
};

test('composer derives three speeds from the same completed model request', () => {
  const model = measuredModel;
  for (const usage of [model.usage, { outputTokens: '328', thinkingOutputTokens: '107' },
    { responseOutputTokens: '221', thinkingOutputTokens: '107' }]) {
    const { speed } = sessionMetrics([{ chatModel: { ...model, usage } }], null, 'Gemini 4 Hydrogen High');
    assert.equal(speed.outputTokens, 221);
    assert.equal(speed.rate.toFixed(1), '63.7');
    assert.equal(speed.overallRate.toFixed(1), '94.5');
    assert.equal(speed.streamingRate.toFixed(1), '502.1');
    assert.equal(speed.elapsedSeconds.toFixed(9), '3.469878834');
  }
  const { speed } = sessionMetrics([
    { chatModel: model }, { chatModel: { ...model, usage: { responseOutputTokens: '221' } } },
  ], null, 'Gemini 4 Hydrogen High');
  assert.equal(speed.rate.toFixed(1), '63.7');
  assert.equal(speed.overallRate, null);
  assert.equal(speed.streamingRate, null);

  // Short replies (< 100 tokens) and steps without timeToFirstToken still compute speed,
  // while trailing unmeasurable steps fall back to the previous valid sample in the window.
  const shortReply = sessionMetrics([
    { chatModel: { ...model, usage: { outputTokens: 328, thinkingOutputTokens: 229, responseOutputTokens: 99 } } },
  ], null, 'Gemini 4 Hydrogen High');
  assert.equal(shortReply.speed.outputTokens, 99);
  assert.equal(shortReply.speed.rate.toFixed(1), '28.5');

  const noTtft = sessionMetrics([
    { chatModel: { ...model, timeToFirstToken: undefined } },
  ], null, 'Gemini 4 Hydrogen High');
  assert.equal(noTtft.speed.first, null);
  assert.equal(noTtft.speed.rate.toFixed(1), '338.3');

  const fallbackFromTooBriefStream = sessionMetrics([
    { chatModel: model },
    { chatModel: { ...model, streamingDuration: '0.039647417s' } },
  ], null, 'Gemini 4 Hydrogen High');
  assert.equal(fallbackFromTooBriefStream.speed.rate.toFixed(1), '63.7');
  assert.equal(fallbackFromTooBriefStream.hasCompletedSample, true);

  const fallbackFromToolOnlyStep = sessionMetrics([
    { chatModel: model },
    { chatModel: { ...model, usage: { outputTokens: '120', thinkingOutputTokens: '120', responseOutputTokens: '0' } } },
  ], null, 'Gemini 4 Hydrogen High');
  assert.equal(fallbackFromToolOnlyStep.speed.outputTokens, 221);
  assert.equal(fallbackFromToolOnlyStep.speed.rate.toFixed(1), '63.7');
});

test('the Antigravity capsule displays streaming speed by default and opens all three readings', async () => {
  const { capsule, details } = mountComposer([{ chatModel: measuredModel }]);
  await new Promise(resolve => setImmediate(resolve));
  const speeds = [63.7, 94.5, 502.1].map(rate => rate.toLocaleString() + ' tok/s');
  const metric = capsule.children.find(child => child.getAttribute('data-cockpit-metric-key') === 'speed');
  assert.equal(metric.children.at(-1).textContent, speeds[2]);
  assert.match(metric.title, /^Streaming speed\n328 Token \/ /);
  assert.equal(details.hidden, true);

  capsule.listeners.get('click')();
  assert.equal(details.hidden, false);
  const rows = details.children[1].children;
  const readings = Object.fromEntries(rows.flatMap((label, index) =>
    index % 2 === 0 ? [[label.textContent, rows[index + 1].textContent]] : []));
  assert.deepEqual([readings['Response speed'], readings['Speed incl. thinking'], readings['Streaming speed']], speeds);
});

test('the Antigravity capsule falls back to response speed when streaming speed is unavailable', async () => {
  const responseOnly = { ...measuredModel, usage: { responseOutputTokens: '221' } };
  const fallback = mountComposer([{ chatModel: responseOnly }]);
  await new Promise(resolve => setImmediate(resolve));
  const fallbackMetric = fallback.capsule.children.find(child => child.getAttribute('data-cockpit-metric-key') === 'speed');
  assert.equal(fallbackMetric.children.at(-1).textContent, (63.7).toLocaleString() + ' tok/s');
  assert.match(fallbackMetric.title, /^Response speed\n221 Token \/ /);

  const empty = mountComposer([]);
  await new Promise(resolve => setImmediate(resolve));
  const emptyMetric = empty.capsule.children.find(child => child.getAttribute('data-cockpit-metric-key') === 'speed');
  assert.equal(emptyMetric.children.at(-1).textContent, '— tok/s');
  assert.equal(emptyMetric.title, 'Streaming speed · No data');
});

test('the Antigravity composer exposes incremental quota snapshots when updated', async () => {
  const summary = {
    groups: [{
      modelIds: ['Gemini 4 Hydrogen'],
      buckets: [{ bucketId: 'gemini-5h', remainingFraction: 0.72, resetTime: '2026-12-01T10:00:00Z' }],
    }],
  };
  const { window, dispose } = mountComposer(null, summary);
  await new Promise(resolve => setImmediate(resolve));

  const first = window.__cockpitAntigravityComposer.quotaSnapshot(0);
  assert.ok(first);
  assert.ok(first.updatedAt > 0);
  assert.deepEqual(first.summary, summary);
  assert.equal(window.__cockpitAntigravityComposer.quotaSnapshot(first.updatedAt), null);

  dispose();
});
