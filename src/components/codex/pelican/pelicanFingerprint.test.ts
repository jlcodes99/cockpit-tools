import assert from 'node:assert/strict';
import test from 'node:test';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { isFingerprintBatch, type CodexPelicanBatch } from '../../../types/codexPelican';
import { encodeGrayscalePng, wrapPromptLines } from './pelicanFingerprintImage';
import { extractFullCandidates } from './PelicanFingerprintCard';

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
