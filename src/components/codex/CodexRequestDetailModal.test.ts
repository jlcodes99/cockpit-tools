import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodexLocalAccessRequestAttempt } from '../../types/codexLocalAccess';

async function mountRequest(
  attempts: CodexLocalAccessRequestAttempt[], tiers: Record<string, unknown> = {},
  clear?: (request: string, sequence: number) => Promise<void>,
) {
  const t = (key: string) => key;
  const modal = loadHookModule(new URL('./CodexRequestDetailModal.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t }) },
    '../../services/codexLocalAccessService': {
      getCodexLocalAccessRequestDetail: async (requestId: string) => ({ requestId, attempts, payloads: [] }),
      clearCodexLocalAccessRequestAffinity: clear,
    },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../DiagnosticDialog': { DiagnosticStatus: () => null, DiagnosticText: () => null },
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    './CodexOutputSpeed': { CodexOutputSpeed: () => null },
    './CodexRequestTimeoutHint': { CodexRequestTimeoutHint: () => null },
    './CodexCapabilityFallbackTrace': { CodexCapabilityFallbackTrace: () => null },
    './CodexAuthorizationFallbackTrace': { CodexAuthorizationFallbackTrace: () => null },
    './CodexRequestIdentityHeaders': { CodexRequestIdentityHeaders: () => null },
  }, { document: { body: {} } });
  modal.render(() => modal.exports.CodexRequestDetailModal({
    event: { requestId: 'example', success: true, ...tiers },
    maskAccountText: (name: string) => name,
    onClose() {},
  }));
  await settlePromises();
  return modal;
}

async function renderRequest(attempts: CodexLocalAccessRequestAttempt[], tiers: Record<string, unknown> = {}) {
  const modal = await mountRequest(attempts, tiers);
  const html = renderToStaticMarkup(modal.flush());
  modal.unmount();
  return html;
}

function attempt(sequence: number, bytes?: number): CodexLocalAccessRequestAttempt {
  return {
    sequence, accountId: 'example', modelId: 'example', transport: 'http',
    startedAtMs: 0, latencyMs: 1, success: true, upstreamRequestBytes: bytes,
  };
}

test('keeps the upstream failure separate from a subsequent local rejection', async () => {
  const failed = { ...attempt(1), status: 504, success: false, errorCategory: 'upstream_connect_timeout' };
  const result = await renderRequest([{
    ...failed,
    clientOutcome: { status: 429, code: 'usage_limit_reached', localRejection: true },
  }], { success: false });
  assert.match(result, /requestDiagnostics\.localOutcome HTTP 429.*usage_limit_reached/);
  assert.match(result, /<li>.*HTTP 504.*<\/li>/);
  assert.doesNotMatch(await renderRequest([failed]), /requestDiagnostics\.(localOutcome|clientOutcome)/);
});

test('shows recorded upstream sizes on their own attempts without a client size breakdown', async () => {
  const html = await renderRequest([attempt(1, 512), attempt(2, 2048), attempt(3), attempt(4, 0)]);
  const rows = [...html.matchAll(/<li>([\s\S]*?)<\/li>/g)].map(match => match[1]);
  assert.deepEqual(rows.map(row => row.match(/\b[\d.]+ (?:B|KB)\b/g) ?? []), [
    ['512 B'], ['2.00 KB'], [], ['0 B'],
  ]);
});

test('only the attempt with a recorded quota shows the observation time', async () => {
  const note = '5h 72% · recorded 12-13 13:00';
  const html = await renderRequest([attempt(1), { ...attempt(2), accountQuotaNote: note }]);
  const rows = [...html.matchAll(/<li>([\s\S]*?)<\/li>/g)].map(match => match[1]);
  assert.deepEqual(rows.map(row => row.includes(note)), [false, true]);
});

test('keeps the client request size separate from the upstream attempt size', async () => {
  const first = attempt(1, 512);
  first.requestSize = { totalBytes: 640, inputBytes: 400, toolsBytes: 32, instructionsBytes: 80 };
  const html = await renderRequest([first]);
  assert.match(html, /codex\.requestDiagnostics\.requestBytes<\/span><strong>640 B<\/strong>/);
  assert.equal(html.split('512 B').length - 1, 1);
});

test('acceleration is uncertain only for an accelerated send and a default response', async () => {
  const hint = 'codex.apiService.logs.accelerationUnconfirmed';
  for (const [requestedServiceTier, responseServiceTier, shown] of [
    ['priority', 'default', true],
    ['ultrafast', 'default', true],
    ['default', 'default', false],
    ['priority', 'priority', false],
    ['ultrafast', '', false],
  ] as const) {
    assert.equal((await renderRequest([], { requestedServiceTier, responseServiceTier })).includes(hint), shown);
  }
  const adapted = (sentTier: string, reason: string) => renderRequest([], {
    requestedServiceTier: 'priority', responseServiceTier: 'default',
    serviceTierAdaptation: { requestedTier: 'priority', sentTier, reason },
  });
  assert.ok(!(await adapted('default', 'official_default_only')).includes(hint));
  assert.ok((await adapted('ultrafast', 'member_speed')).includes(hint));
});

test('separates client mode, configuration updates and actual sends without recording bodies', async () => {
  const first = attempt(1);
  first.clientReasoning = { mode: 'persistent', source: 'persistent', configurationEffort: 'high' };
  first.upstreamReasoning = { mode: 'disabled', source: 'effort' };
  const second = attempt(2);
  second.clientReasoning = first.clientReasoning;
  second.upstreamReasoning = { mode: 'unspecified' };
  const html = await renderRequest([first, second, { ...attempt(3), upstreamReasoning: { mode: 'unknown' } }]);
  assert.equal(html.split('codex.requestDiagnostics.reasoning.client').length - 1, 1);
  assert.match(html, /Persistent.*reasoning\.experimental\.persistent.*high.*configuration_update\.reasoning\.effort/);
  assert.match(html, /codex\.requestDiagnostics\.reasoning\.disabledHint/);
  const rows = [...html.matchAll(/<li>([\s\S]*?)<\/li>/g)].map(match => match[1]);
  assert.match(rows[0], /reasoning\.upstream.*disabled.*reasoning\.effort/);
  assert.doesNotMatch(rows[0], /Persistent/);
  assert.match(rows[1], /reasoning\.unspecified/);
  assert.match(rows[2], /reasoning\.unknown/);
  assert.match(html, /codex\.requestDiagnostics\.noPayloads/);
  const messages = await renderRequest([{ ...attempt(1), upstreamReasoning: { source: 'thinking', mode: 'disabled' } }]);
  assert.match(messages, /thinking\.type/);
  assert.doesNotMatch(messages, /reasoning\.disabledHint/);
  const old = await renderRequest([attempt(1)]);
  assert.doesNotMatch(old, /requestDiagnostics\.(reasoning|affinity)|Persistent/);
});

function releaseButton(node: any): any {
  if (Array.isArray(node)) return node.map(releaseButton).find(Boolean);
  if (node?.type === 'button' && node.props['aria-describedby'] === 'codex-request-affinity-hint') return node.props;
  return node?.props?.children && releaseButton(node.props.children);
}

test('only the last routed attempt can release a binding, once, without sending a request', async () => {
  const pending = deferred<void>();
  const sent: unknown[][] = [];
  const modal = await mountRequest([
    { ...attempt(1), sessionAffinity: { source: 'assigned', active: true } },
    { ...attempt(2), sessionAffinity: { source: 'reused', active: true } },
    { ...attempt(3), transport: 'preflight' },
  ], { success: false, httpStatus: 400 }, async (...args) => { sent.push(args); await pending.promise; });
  const view = modal.flush();
  const html = renderToStaticMarkup(view);
  assert.match(html, /affinity\.assigned.*affinity\.reused/);
  assert.equal(html.split('affinity.clear').length - 1, 1);
  const release = releaseButton(view);
  release.onClick();
  release.onClick();
  assert.equal(releaseButton(modal.flush()).disabled, true);
  assert.deepEqual(sent, [['example', 2]]);
  pending.resolve();
  await settlePromises();
  const after = modal.flush();
  assert.match(renderToStaticMarkup(after), /affinity\.cleared/);
  assert.ok(!releaseButton(after));
  assert.equal(sent.length, 1);
  modal.unmount();
});

test('shows amber top_p drift warning only when client omitted top_p and upstream drifted', async () => {
  const drifted = await renderRequest(
    [{ ...attempt(1), clientSentTopP: false, observedTopP: 0.98, topPDriftWarning: true }],
    { clientSentTopP: false, observedTopP: 0.98, topPDriftWarning: true },
  );
  assert.match(drifted, /codex-request-top-p-warning/);
  assert.match(drifted, /codex\.requestDiagnostics\.topPDrift\.title/);
  assert.match(drifted, /top_p = 0\.98/);
  assert.match(drifted, /codex\.requestDiagnostics\.topPDrift\.attemptHint/);

  const clientSent = await renderRequest(
    [{ ...attempt(1), clientSentTopP: true, observedTopP: 0.98, topPDriftWarning: false }],
    { clientSentTopP: true, observedTopP: 0.98, topPDriftWarning: false },
  );
  assert.doesNotMatch(clientSent, /codex-request-top-p-warning/);
  assert.match(clientSent, /codex\.requestDiagnostics\.topPDrift\.observed/);
  assert.match(clientSent, /codex\.requestDiagnostics\.topPDrift\.clientSent/);

  const normal = await renderRequest(
    [{ ...attempt(1), clientSentTopP: false, observedTopP: 1.0, topPDriftWarning: false }],
    { clientSentTopP: false, observedTopP: 1.0, topPDriftWarning: false },
  );
  assert.doesNotMatch(normal, /codex-request-top-p-warning/);
  assert.match(normal, /codex\.requestDiagnostics\.topPDrift\.observed/);

  const legacy = await renderRequest([attempt(1)]);
  assert.doesNotMatch(legacy, /topPDrift/);
});

test('inactive and unconfirmed bindings preserve evidence without offering a stale action', async () => {
  for (const [active, message] of [[false, 'affinity.inactive'], [undefined, 'requestDetail.affinityBusy']] as const) {
    const html = await renderRequest([{ ...attempt(2), sessionAffinity: { source: 'parent', active } }]);
    assert.match(html, /affinity\.parent/);
    assert.ok(html.includes(message));
    assert.doesNotMatch(html, /affinity\.clear/);
  }
});

test('reports stale binding errors inside the modal without claiming a release', async () => {
  const modal = await mountRequest([{ ...attempt(7), sessionAffinity: { source: 'pinned', active: true } }],
    {}, async () => { throw new Error('codex.localAccess.requestDetail.affinityChanged'); });
  releaseButton(modal.flush()).onClick();
  await settlePromises();
  const html = renderToStaticMarkup(modal.flush());
  assert.match(html, /role="alert".*requestDetail\.affinityChanged/);
  assert.doesNotMatch(html, /affinity\.cleared/);
  modal.unmount();
});
