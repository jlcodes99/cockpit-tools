import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { isFingerprintBatch, type CodexPelicanBatch, type CodexPelicanItem } from '../../../types/codexPelican';
import { encodeGrayscalePng, wrapPromptLines } from './pelicanFingerprintImage';
import {
  fingerprintOutputCounts,
  extractFullCandidates,
  readTokenUsage,
  sumSampleReasoningTokens,
} from './PelicanFingerprintCard';

function collectElements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(collectElements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...collectElements(node.props.children)];
}

function collectText(node: unknown): string {
  if (node == null || typeof node === 'boolean') return '';
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(collectText).join('');
  if (isValidElement<Record<string, any>>(node)) return collectText(node.props.children);
  return '';
}

test('wrapPromptLines preserves closing punctuation and wraps CJK and Latin text', () => {
  const measure = (text: string) => [...text].length * 10;
  const lines = wrapPromptLines('生成随机整数，不要排序。Hello world test', 80, measure);
  assert.ok(lines.length >= 3);
  for (const line of lines) {
    assert.ok(!/^[,.;:!?)\]}、。，．；：！？]/.test(line), `unexpected leading punctuation: ${line}`);
  }
});

test('encodeGrayscalePng produces a valid 8-bit grayscale PNG with matching IHDR', async () => {
  const width = 16;
  const height = 8;
  const gray = new Uint8Array(width * height);
  gray.fill(240);
  gray[0] = 16;
  const png = await encodeGrayscalePng(width, height, gray);
  assert.deepEqual([...png.subarray(0, 8)], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  assert.equal(view.getUint32(8), 13); // IHDR length
  assert.equal(String.fromCharCode(...png.subarray(12, 16)), 'IHDR');
  assert.equal(view.getUint32(16), width);
  assert.equal(view.getUint32(20), height);
  assert.equal(png[24], 8); // bit depth
  assert.equal(png[25], 0); // grayscale color type
  assert.equal(String.fromCharCode(...png.subarray(png.length - 8, png.length - 4)), 'IEND');
});

test('useCodexPelicanStore editBatch restores mixed fingerprint targets without provider placeholder IDs', (t) => {
  const store = useCodexPelicanStore;
  t.after(() => store.setState(store.getInitialState(), true));

  const mixedBatch: CodexPelicanBatch = {
    id: 'batch-fp-1',
    revision: 4,
    createdAt: 1700000000000,
    finishedAt: 1700000010000,
    status: 'completed',
    mode: 'fingerprint',
    fingerprint: { image: true, tokenizer: true },
    prompt: '',
    model: 'gpt-6-astra',
    effort: 'low',
    concurrency: 4,
    transport: 'fingerprint-mixed',
    items: [
      {
        id: 'item-1',
        accountId: 'codex_acc_1',
        accountEmail: 'a@example.com',
        status: 'completed',
        hasHtml: false,
      },
      {
        id: 'item-2',
        accountId: 'provider-fake-uuid',
        accountEmail: 'Relay A',
        status: 'completed',
        hasHtml: false,
        provider: {
          providerId: 'prov-1',
          apiKeyId: 'key-1',
          model: 'claude-sonnet-4-6',
          providerName: 'Relay A',
          apiKeyName: 'Key 1',
          baseUrl: 'https://relay.example.com/v1',
          wireApi: 'anthropic',
        },
      },
    ],
  };

  assert.equal(isFingerprintBatch(mixedBatch), true);
  assert.equal(store.getState().fingerprintEffort, '');
  store.getState().editBatch(mixedBatch);
  const next = store.getState();
  assert.equal(next.testMode, 'fingerprint');
  assert.deepEqual(next.selectedAccountIds, ['codex_acc_1']);
  assert.deepEqual(next.providerTargets, [
    { providerId: 'prov-1', apiKeyId: 'key-1', model: 'claude-sonnet-4-6' },
  ]);
  assert.deepEqual(next.fingerprintOptions, { image: true, tokenizer: true });
  assert.equal(next.fingerprintEffort, 'low');
  assert.equal(next.draft.effort, 'medium');
  assert.equal(next.draft.model, 'gpt-6-astra');
  assert.equal(next.draft.concurrency, 4);
});

test('extractFullCandidates prefers artifact full ranking and falls back to summary top candidates', () => {
  const summaryCandidates = [
    { modelId: 'gpt-6-astra', name: 'GPT-6 Astra', family: 'gpt', score: 0.91, probability: 0.95 },
  ];
  const fromSummary = extractFullCandidates(null, {
    phase: 'finished',
    imageMode: false,
    tokenizerEnabled: false,
    claimedModel: 'gpt-6-astra',
    responseModels: [],
    samples: [],
    usedOutputs: 3,
    candidates: summaryCandidates,
    warnings: [],
  });
  assert.deepEqual(fromSummary, summaryCandidates);

  const fromArtifact = extractFullCandidates({
    rawReply: '',
    html: null,
    fingerprint: {
      schemaVersion: 1,
      upstreamRevision: '9db0f219',
      detectorSha256: 'abc',
      bankBuiltAt: '2026-12-18',
      modelCount: 84,
      sampleCount: 4069,
      transportProfile: 'official_oauth',
      claimedModel: 'gpt-6-astra',
      samples: [],
      analysis: {
        candidates: [
          { modelId: 'm1', name: 'Model 1', family: 'f1', score: 1.2, probability: 0.8 },
          { modelId: 'm2', name: 'Model 2', family: 'f2', score: 0.4, probability: 0.2 },
        ],
      },
    },
  });
  assert.equal(fromArtifact.length, 2);
  assert.equal(fromArtifact[1].modelId, 'm2');
});

test('useCodexPelicanStore isolates opposite targets on fresh open and openProviders launches', (t) => {
  const store = useCodexPelicanStore;
  const reset = () => store.setState(store.getInitialState(), true);
  reset();
  t.after(reset);

  store.getState().openProviders([{ providerId: 'prov-1', apiKeyId: 'key-1', model: 'gpt-6-astra' }]);
  assert.equal(store.getState().sourceMode, 'providers');
  assert.equal(store.getState().providerTargets.length, 1);
  assert.deepEqual(store.getState().selectedAccountIds, []);

  // Switching tabs inside the open setup preserves mixed selections
  store.getState().setTestMode('fingerprint');
  store.getState().setSourceMode('accounts');
  store.getState().setSelectedAccountIds(['codex_acc_1']);
  assert.equal(store.getState().providerTargets.length, 1);
  assert.deepEqual(store.getState().selectedAccountIds, ['codex_acc_1']);

  // Explicit fresh account launch clears previous provider targets
  store.getState().minimize();
  store.getState().open(['codex_acc_2']);
  assert.equal(store.getState().sourceMode, 'accounts');
  assert.deepEqual(store.getState().selectedAccountIds, ['codex_acc_2']);
  assert.deepEqual(store.getState().providerTargets, []);

  // Explicit fresh provider launch clears previous account selections
  store.getState().minimize();
  store.getState().openProviders([{ providerId: 'prov-2', apiKeyId: 'key-2', model: 'claude-sonnet-4-6' }]);
  assert.equal(store.getState().sourceMode, 'providers');
  assert.deepEqual(store.getState().selectedAccountIds, []);
  assert.equal(store.getState().providerTargets.length, 1);
});

test('readTokenUsage and sumSampleReasoningTokens extract optional reasoning tokens across shapes', () => {
  assert.deepEqual(
    readTokenUsage({
      input_tokens: 100,
      output_tokens: 240,
      total_tokens: 340,
      output_tokens_details: { reasoning_tokens: 180 },
    }),
    { input: 100, output: 240, total: 340, reasoning: 180 },
  );
  assert.deepEqual(
    readTokenUsage({
      prompt_tokens: 50,
      completion_tokens: 80,
      completion_tokens_details: { reasoning_tokens: 45 },
    }),
    { input: 50, output: 80, total: 130, reasoning: 45 },
  );
  assert.deepEqual(
    readTokenUsage({ input_tokens: 10, output_tokens: 20, total_tokens: 30 }),
    { input: 10, output: 20, total: 30 },
  );
  assert.deepEqual(
    readTokenUsage({ output_tokens_details: { reasoning_tokens: 120 } }),
    { input: 0, output: 0, reasoning: 120 },
  );
  assert.equal(readTokenUsage(null), null);

  assert.equal(sumSampleReasoningTokens(null), undefined);
  assert.equal(
    sumSampleReasoningTokens({
      rawReply: '',
      html: null,
      fingerprint: {
        schemaVersion: 1,
        upstreamRevision: 'rev',
        detectorSha256: 'abc',
        bankBuiltAt: '2026-12-18',
        modelCount: 10,
        sampleCount: 100,
        transportProfile: 'official-oauth',
        claimedModel: 'gpt-6-astra',
        samples: [
          {
            index: 0,
            lang: 'zh',
            prompt: 'p1',
            expectedCount: 300,
            imageMode: false,
            acceptedCount: 300,
            acceptedNumbers: [],
            rawReply: 'r1',
            usage: { output_tokens_details: { reasoning_tokens: 120 } },
          },
          {
            index: 1,
            lang: 'en',
            prompt: 'p2',
            expectedCount: 300,
            imageMode: false,
            acceptedCount: 300,
            acceptedNumbers: [],
            rawReply: 'r2',
            usage: { completion_tokens_details: { reasoning_tokens: 80 } },
          },
        ],
      },
    }),
    200,
  );
});

test('fingerprint totals require full reasoning coverage and exclude missing replies from output counts', () => {
  const sample = { index: 0, status: 'completed', acceptedCount: 265, expectedCount: 300, lang: 'zh', imageMode: false };
  const failed = { ...sample, index: 1, status: 'failed', acceptedCount: 0 };
  const cancelled = { ...failed, index: 2, status: 'cancelled' };
  assert.equal(fingerprintOutputCounts([failed, cancelled]), null);
  assert.deepEqual(fingerprintOutputCounts([sample, failed, cancelled]), { accepted: 265, expected: 300 });
  assert.equal(fingerprintOutputCounts([{ ...sample, acceptedCount: 300 }, failed]), null);
  assert.equal(sumSampleReasoningTokens(null, [{ ...sample, reasoningTokens: 10 }, failed]), undefined);
  assert.equal(sumSampleReasoningTokens(null, [{ ...sample, reasoningTokens: 0 }]), 0);
  assert.equal(sumSampleReasoningTokens(null, [
    { ...sample, reasoningTokens: 10 }, { ...sample, index: 1, reasoningTokens: 12 },
  ]), 22);
  assert.equal(readTokenUsage({ input_tokens: 3 })?.total, undefined);
});

function loadCardHarness(artifactResponse: unknown = null) {
  const t = (key: string, params?: Record<string, unknown>) =>
    params ? `${key}:${JSON.stringify(params)}` : key;
  const h = loadHookModule(
    new URL('./PelicanFingerprintCard.tsx', import.meta.url),
    {
      'react-dom': { createPortal: (children: unknown) => children },
      'react-i18next': { useTranslation: () => ({ t }) },
      '../../../services/codexPelicanService': {
        artifactPelican: async () => artifactResponse,
        fingerprintPrepareChallengesPelican: async () => [],
        fingerprintStopProbePelican: async () => { throw new Error('unused'); },
        retryPelican: async () => { throw new Error('unused'); },
      },
      '../../../stores/useCodexPelicanStore': { useCodexPelicanStore },
      '../../ModalErrorMessage': {
        ModalErrorMessage: 'modal-error',
        useModalErrorState: () => ({ message: undefined, scrollKey: 0, clear() {}, set() {} }),
      },
      './pelicanUtils': { pelicanError: String },
    },
    { window: { document: { body: {} } } },
  );
  return {
    h,
    restore() {
      h.unmount();
    },
  };
}

function makeFingerprintBatch(item: CodexPelicanItem): CodexPelicanBatch {
  return {
    id: 'batch-1',
    revision: 1,
    createdAt: 1700000000000,
    finishedAt: 1700000005000,
    status: 'completed',
    mode: 'fingerprint',
    fingerprint: { image: false, tokenizer: false },
    prompt: '',
    model: 'gpt-6-astra',
    effort: 'low',
    concurrency: 1,
    items: [item],
  };
}

async function openFingerprintSamples(
  h: ReturnType<typeof loadCardHarness>['h'],
  nodes: ReturnType<typeof collectElements>,
) {
  const inspect = nodes.find((n) => n.type === 'button' && collectText(n).includes('pelican.fingerprint.inspectDetails'));
  assert.ok(inspect);
  inspect.props.onClick();
  await settlePromises();
  const samples = collectElements(h.flush()).find(
    (n) => n.type === 'button' && collectText(n).includes('pelican.fingerprint.detailSamples'),
  );
  assert.ok(samples);
  samples.props.onClick();
  return collectElements(h.flush());
}

test('PelicanFingerprintCard separates primary evidence from auxiliary metrics and adds speed tooltip', async (ctx) => {
  const artifact = {
    rawReply: '',
    html: null,
    fingerprint: {
      schemaVersion: 1,
      upstreamRevision: 'rev',
      detectorSha256: 'abcdef1234567890',
      bankBuiltAt: '2026-12-18',
      modelCount: 84,
      sampleCount: 4069,
      transportProfile: 'official-oauth',
      claimedModel: 'gpt-6-astra',
      samples: [
        {
          index: 0,
          lang: 'zh',
          prompt: 'prompt 1',
          expectedCount: 300,
          imageMode: false,
          acceptedCount: 250,
          acceptedNumbers: [],
          rawReply: 'reply 1',
          ttftMs: 1200,
          tokensPerSecond: 50.4,
          speedEstimated: true,
          usage: {
            input_tokens: 100,
            output_tokens: 200,
            total_tokens: 300,
            output_tokens_details: { reasoning_tokens: 64 },
          },
        },
      ],
    },
  };
  const { h, restore } = loadCardHarness(artifact);
  ctx.after(restore);

  const item: CodexPelicanItem = {
    id: 'item-1',
    accountId: 'acc-1',
    accountEmail: 'user@example.invalid',
    status: 'completed',
    startedAt: 1700000000000,
    finishedAt: 1700000004200,
    hasHtml: false,
    usage: {
      input_tokens: 100,
      output_tokens: 200,
      total_tokens: 300,
    },
    fingerprint: {
      phase: 'finished',
      imageMode: false,
      tokenizerEnabled: false,
      claimedModel: 'gpt-6-astra',
      responseModels: ['gpt-6-astra'],
      usedOutputs: 3,
      decision: 'scored',
      matchVerdict: 'match',
      predictionId: 'gpt-6-astra',
      predictionName: 'GPT-6 Astra',
      familyPrediction: 'gpt',
      probability: 0.92,
      probabilityStatus: 'reference_calibrated',
      medianTtftMs: 1200,
      medianTokensPerSecond: 50.4,
      speedEstimated: true,
      candidates: [
        { modelId: 'gpt-6-astra', name: 'GPT-6 Astra', family: 'gpt', score: 1.5, probability: 0.92 },
      ],
      samples: [
        { index: 0, status: 'completed', expectedCount: 300, acceptedCount: 250, reasoningTokens: 64, lang: 'zh', imageMode: false },
      ],
      warnings: [],
    },
  };

  const tree = h.render(() =>
    h.exports.PelicanFingerprintCard({
      batch: makeFingerprintBatch(item),
      item,
      label: 'user@example.invalid',
      mask: (v: string) => v,
    }),
  );
  const nodes = collectElements(tree);

  const primary = nodes.find((n) => n.props['data-evidence'] === 'primary');
  const auxiliary = nodes.find((n) => n.props['data-evidence'] === 'auxiliary');
  assert.ok(primary, 'expected primary evidence region');
  assert.ok(auxiliary, 'expected auxiliary observations region');

  const primaryText = collectText(primary);
  assert.match(primaryText, /pelican\.fingerprint\.primaryEvidence/);
  assert.match(primaryText, /GPT-6 Astra/);
  assert.match(primaryText, /92\.0%/);
  assert.match(primaryText, /pelican\.fingerprint\.verdict\.match/);
  assert.doesNotMatch(primaryText, /tok\/s/);

  const auxNodes = collectElements(auxiliary);
  const auxText = collectText(auxiliary);
  assert.match(auxText, /pelican\.fingerprint\.auxiliaryObservations/);
  assert.match(auxText, /TTFT 1\.2s/);
  assert.match(auxText, /~50 tok\/s/);
  assert.match(auxText, /pelican\.fingerprint\.reasoningTokens:\{"tokens":"64"\}/);
  assert.match(auxText, /pelican\.fingerprint\.outputSamplesSummary:\{"accepted":250,"expected":300\}/);

  const speedNode = auxNodes.find((n) => n.props.className === 'pelican-fp-metric-speed');
  assert.ok(speedNode, 'expected speed metric element');
  assert.equal(speedNode.props.role, 'note');
  assert.equal(speedNode.props.tabIndex, 0);
  assert.equal(speedNode.props.title, 'pelican.fingerprint.speedTooltip');
  assert.match(String(speedNode.props['aria-label']), /~50 tok\/s.*pelican\.fingerprint\.speedTooltip/);

  const sampleTabNodes = await openFingerprintSamples(h, nodes);
  const sampleSpeedNode = sampleTabNodes.find(
    (n) => n.props.className === 'pelican-fp-metric-speed' && n.props.tabIndex === undefined,
  );
  assert.ok(sampleSpeedNode, 'expected per-sample speed tooltip span');
  assert.equal(sampleSpeedNode.props.title, 'pelican.fingerprint.speedTooltip');
  assert.match(String(sampleSpeedNode.props['aria-label']), /~50 tok\/s.*pelican\.fingerprint\.speedTooltip/);
  assert.match(
    collectText(sampleTabNodes.find((n) => n.props.className === 'pelican-fp-detail-section')),
    /pelican\.fingerprint\.reasoningTokens:\{"tokens":"64"\}/,
  );
});

test('PelicanFingerprintCard handles not_model verdict, missing speed, and complete output cleanly', (ctx) => {
  const { h, restore } = loadCardHarness();
  ctx.after(restore);

  const item: CodexPelicanItem = {
    id: 'item-2',
    accountId: 'acc-2',
    accountEmail: 'other@example.invalid',
    status: 'completed',
    hasHtml: false,
    fingerprint: {
      phase: 'finished',
      imageMode: false,
      tokenizerEnabled: false,
      claimedModel: 'gpt-6-astra',
      responseModels: [],
      usedOutputs: 0,
      decision: 'not_model',
      matchVerdict: 'not_model',
      candidates: [],
      samples: [
        { index: 0, status: 'completed', expectedCount: 300, acceptedCount: 300, lang: 'en', imageMode: false },
      ],
      warnings: ['sequence_rejected'],
    },
  };

  const nodes = collectElements(
    h.render(() =>
      h.exports.PelicanFingerprintCard({
        batch: makeFingerprintBatch(item),
        item,
        label: 'other@example.invalid',
        mask: (v: string) => v,
      }),
    ),
  );
  const primary = nodes.find((n) => n.props['data-evidence'] === 'primary');
  assert.ok(primary);
  assert.match(collectText(primary), /pelican\.fingerprint\.verdict\.not_model/);
  assert.equal(nodes.find((n) => n.props['data-evidence'] === 'auxiliary'), undefined);
  assert.equal(nodes.find((n) => n.props.className === 'pelican-fp-metric-speed'), undefined);
});

test('PelicanFingerprintCard omits fabricated zero total tokens for reasoning-only usage payloads', async (ctx) => {
  const reasoningOnlyUsage = { output_tokens_details: { reasoning_tokens: 120 } };
  const artifact = {
    rawReply: '',
    html: null,
    fingerprint: {
      schemaVersion: 1,
      upstreamRevision: 'rev',
      detectorSha256: 'abcdef1234567890',
      bankBuiltAt: '2026-12-18',
      modelCount: 84,
      sampleCount: 4069,
      transportProfile: 'official-oauth',
      claimedModel: 'gpt-6-astra',
      samples: [
        {
          index: 0,
          lang: 'en',
          prompt: 'prompt 1',
          expectedCount: 300,
          imageMode: false,
          acceptedCount: 300,
          acceptedNumbers: [],
          rawReply: 'reply 1',
          usage: reasoningOnlyUsage,
        },
      ],
    },
  };
  const { h, restore } = loadCardHarness(artifact);
  ctx.after(restore);

  const item: CodexPelicanItem = {
    id: 'item-3',
    accountId: 'acc-3',
    accountEmail: 'reasoning@example.invalid',
    status: 'completed',
    hasHtml: false,
    usage: reasoningOnlyUsage,
    fingerprint: {
      phase: 'finished',
      imageMode: false,
      tokenizerEnabled: false,
      claimedModel: 'gpt-6-astra',
      responseModels: ['gpt-6-astra'],
      usedOutputs: 3,
      decision: 'scored',
      matchVerdict: 'match',
      predictionId: 'gpt-6-astra',
      predictionName: 'GPT-6 Astra',
      probability: 0.9,
      probabilityStatus: 'reference_calibrated',
      candidates: [],
      samples: [
        { index: 0, status: 'completed', expectedCount: 300, acceptedCount: 300, lang: 'en', imageMode: false },
      ],
      warnings: [],
    },
  };

  const nodes = collectElements(
    h.render(() =>
      h.exports.PelicanFingerprintCard({
        batch: makeFingerprintBatch(item),
        item,
        label: 'reasoning@example.invalid',
        mask: (v: string) => v,
      }),
    ),
  );
  const auxiliary = nodes.find((n) => n.props['data-evidence'] === 'auxiliary');
  assert.ok(auxiliary, 'expected auxiliary region for reasoning-only usage');
  const auxText = collectText(auxiliary);
  assert.match(auxText, /pelican\.fingerprint\.reasoningTokens:\{"tokens":"120"\}/);
  assert.doesNotMatch(auxText, /pelican\.usageTokens/);

  const sampleTabNodes = await openFingerprintSamples(h, nodes);
  const sampleSectionText = collectText(
    sampleTabNodes.find((n) => n.props.className === 'pelican-fp-detail-section'),
  );
  assert.match(sampleSectionText, /pelican\.fingerprint\.reasoningTokens:\{"tokens":"120"\}/);
  assert.doesNotMatch(sampleSectionText, /pelican\.usageTokens/);
});
