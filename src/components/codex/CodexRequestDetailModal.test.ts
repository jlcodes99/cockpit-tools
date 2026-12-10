import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodexLocalAccessRequestAttempt } from '../../types/codexLocalAccess';

async function renderRequest(attempts: CodexLocalAccessRequestAttempt[]) {
  const t = (key: string) => key;
  const modal = loadHookModule(new URL('./CodexRequestDetailModal.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t }) },
    '../../services/codexLocalAccessService': {
      getCodexLocalAccessRequestDetail: async () => ({ attempts, payloads: [] }),
    },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../DiagnosticDialog': { DiagnosticStatus: () => null },
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    './CodexOutputSpeed': { CodexOutputSpeed: () => null },
    './CodexRequestTimeoutHint': { CodexRequestTimeoutHint: () => null },
    './CodexCapabilityFallbackTrace': { CodexCapabilityFallbackTrace: () => null },
    './CodexAuthorizationFallbackTrace': { CodexAuthorizationFallbackTrace: () => null },
    './CodexRequestIdentityHeaders': { CodexRequestIdentityHeaders: () => null },
  }, { document: { body: {} } });
  modal.render(() => modal.exports.CodexRequestDetailModal({
    event: { requestId: 'example', success: true },
    maskAccountText: (name: string) => name,
    onClose() {},
  }));
  await settlePromises();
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

test('shows recorded upstream sizes on their own attempts without a client size breakdown', async () => {
  const html = await renderRequest([attempt(1, 512), attempt(2, 2048), attempt(3), attempt(4, 0)]);
  const rows = [...html.matchAll(/<li>([\s\S]*?)<\/li>/g)].map(match => match[1]);
  assert.deepEqual(rows.map(row => row.match(/\b[\d.]+ (?:B|KB)\b/g) ?? []), [
    ['512 B'], ['2.00 KB'], [], ['0 B'],
  ]);
});

test('keeps the client request size separate from the upstream attempt size', async () => {
  const first = attempt(1, 512);
  first.requestSize = { totalBytes: 640, inputBytes: 400, toolsBytes: 32, instructionsBytes: 80 };
  const html = await renderRequest([first]);
  assert.match(html, /codex\.requestDiagnostics\.requestBytes<\/span><strong>640 B<\/strong>/);
  assert.equal(html.split('512 B').length - 1, 1);
});
