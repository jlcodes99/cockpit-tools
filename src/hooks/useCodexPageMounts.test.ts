import assert from 'node:assert/strict';
import { test } from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { CODEX_SUITE_ENSURE_MOUNTED_EVENT } from '../utils/codexAddAccountRequest';

function mountSequence() {
  const window = new EventTarget();
  const ui = loadHookModule(new URL('./useCodexPageMounts.ts', import.meta.url), {}, { window });
  const visit = (page: string) => ({ ...ui.render(() => ui.exports.useCodexPageMounts(page)) });
  return { ui, visit, openAccountDialog: () => window.dispatchEvent(new Event(CODEX_SUITE_ENSURE_MOUNTED_EVENT)) };
}

test('a first visit mounts one Codex controller and preserves its drafts on navigation', () => {
  const { visit, ui } = mountSequence();
  assert.deepEqual(visit('dashboard'), { accounts: false, service: false });
  assert.deepEqual(visit('codex'), { accounts: true, service: false });
  assert.deepEqual(visit('settings'), { accounts: true, service: false });
  assert.deepEqual(visit('codex-api-service'), { accounts: true, service: true });
  ui.unmount();
});

test('opening API service or a shared add dialog does not start the other page', () => {
  const api = mountSequence();
  assert.deepEqual(api.visit('codex-api-service'), { accounts: false, service: true });
  api.openAccountDialog();
  assert.deepEqual({ ...api.ui.flush() }, { accounts: true, service: true });
  api.ui.unmount();

  const relay = mountSequence();
  relay.visit('relay');
  relay.ui.replayEffects();
  relay.openAccountDialog();
  assert.deepEqual({ ...relay.ui.flush() }, { accounts: true, service: false });
  relay.ui.unmount();
});
