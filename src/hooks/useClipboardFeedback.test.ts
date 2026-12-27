import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { useClipboardFeedback } from './useClipboardFeedback';

test('copy feedback follows the last click, reports denial, and clears after a successful retry', async () => {
  const writes: ReturnType<typeof deferred<void>>[] = [];
  let clear: (() => void) | undefined;
  const hook = loadHookModule(new URL('./useClipboardFeedback.ts', import.meta.url), {}, {
    navigator: { clipboard: { writeText: () => {
      const write = deferred<void>();
      writes.push(write);
      return write.promise;
    } } },
    window: {
      setTimeout: (fn: () => void) => { clear = fn; },
      clearTimeout: () => { clear = undefined; },
    },
  });
  const useFeedback: typeof useClipboardFeedback = hook.exports.useClipboardFeedback;
  const view: ReturnType<typeof useClipboardFeedback> = hook.render(useFeedback);
  const first = view.copy('address', 'https://example.invalid');
  const second = view.copy('key', 'sample');
  writes[1].reject(Error('denied'));
  assert.equal(await second, false);
  writes[0].resolve();
  assert.equal(await first, undefined);
  assert.equal(hook.flush().failed, true);
  assert.equal(hook.flush().copied, null);
  const retry = view.copy('key', 'sample');
  assert.equal(hook.flush().failed, false);
  writes[2].resolve();
  assert.equal(await retry, true);
  assert.equal(hook.flush().copied, 'key');
  clear?.();
  assert.equal(hook.flush().copied, null);
  const late = view.copy('errors', 'example');
  hook.unmount();
  writes[3].resolve();
  assert.equal(await late, undefined);
});
