import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { CodexBatchDeleteJobStatus } from '../types/codex';

test('a batch move starts once and keeps its progress when returning to the overview', async () => {
  const start = deferred<CodexBatchDeleteJobStatus>();
  let starts = 0;
  const h = loadHookModule(new URL('./useAntigravityRecycleJob.ts', import.meta.url), {
    react: {
      useState(initial: unknown) {
        return [typeof initial === 'function' ? initial() : initial, () => {}];
      },
      useRef(current: unknown) { return { current }; },
      useEffect() {},
    },
    '@tauri-apps/api/core': {
      invoke(command: string) {
        assert.equal(command, 'start_antigravity_batch_delete');
        starts += 1;
        return start.promise;
      },
    },
    '../services/codexService': {},
    '../stores/useAccountStore': { async refreshAfterAntigravityDeletion() {} },
  });
  const render = () => h.exports.useAntigravityRecycleJob(async () => {}, assert.fail);
  const overview = render();
  const accepted = overview.start(['first', 'second']);
  assert.equal(await overview.start(['first', 'second']), false);
  assert.equal(starts, 1);
  start.resolve({ jobId: 'job', status: 'running', total: 2, completed: 1, failed: 0, errors: [] });
  assert.equal(await accepted, true);

  // The React state is newly initialized while the module stays loaded.
  const returned = render();
  assert.equal(returned.job.jobId, 'job');
  assert.equal(returned.job.completed, 1);
});
