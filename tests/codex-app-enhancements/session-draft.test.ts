import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('../../src-tauri/src/modules/codex_app_enhancements/session_draft.js', import.meta.url), 'utf8');

function desktop() {
  const listeners = new Map<string, (event: unknown) => void>();
  const input = { textContent: '', isConnected: true, closest: () => input, querySelector: () => false };
  const root = { attachment: false, querySelector: () => root.attachment, querySelectorAll: () => [input] };
  const document = {
    readyState: 'complete', visibilityState: 'hidden',
    querySelectorAll: () => [root],
    addEventListener(name: string, listener: (event: unknown) => void) {
      assert.ok(!listeners.has(name));
      listeners.set(name, listener);
    },
  };
  const probe = runInNewContext(script, { document, location: new URL('app://-/index.html') });
  return { probe, document, root, input, event: (type: string, target: unknown) => listeners.get(type)!({ target }) };
}

test('an unsent first message, a late draft and an attachment protect a background window until cleared', () => {
  const { probe, document, root, input } = desktop();
  input.textContent = 'unsent first message';
  assert.equal(probe(), 'draft');
  input.textContent = '';
  assert.equal(probe(), 'clear');
  root.attachment = true;
  assert.equal(probe(), 'draft');
  root.attachment = false;
  assert.equal(probe(), 'clear');
  input.textContent = 'last second';
  assert.equal(probe(), 'draft');
  document.readyState = 'loading';
  assert.equal(probe(), 'unavailable');
});

test('empty background composer decorations do not mask real text or inline content', () => {
  const { probe, input } = desktop();
  let text = '';
  let inline = false;
  const hint = 'span.ProseMirror-widget[data-cumberbatch][inert][aria-hidden="true"][contenteditable="false"]';
  const separator = 'img.ProseMirror-separator';
  Object.assign(input, {
    textContent: 'inert hint',
    matches: (selector: string) => selector === '.ProseMirror',
    querySelector: () => true,
    cloneNode(deep: boolean) {
      assert.equal(deep, true);
      const decorations = new Set([hint, separator]);
      return {
        querySelectorAll(selector: string) {
          return selector.split(', ').map(key => ({ remove: () => decorations.delete(key) }));
        },
        get textContent() { return decorations.has(hint) ? input.textContent : text; },
        querySelector: () => decorations.size > 0 || inline,
      };
    },
  });
  assert.equal(probe(), 'clear');
  assert.equal(input.textContent, 'inert hint');
  text = 'unsent';
  assert.equal(probe(), 'draft');
  text = '';
  inline = true;
  assert.equal(probe(), 'draft');
});

test('IME protection starts before any text is committed and stays scoped to the composer', () => {
  const { probe, input, event } = desktop();
  probe(true);
  event('compositionstart', { closest: () => ({ closest: () => null }) });
  assert.equal(probe(), 'clear');
  event('compositionstart', input);
  assert.equal(probe(), 'draft');
  event('compositionend', input);
  assert.equal(probe(), 'clear');
  event('compositionupdate', input);
  event('compositionend', { closest: () => null });
  assert.equal(probe(), 'draft');
  event('compositionend', input);
  assert.equal(probe(), 'clear');
  event('compositionstart', input);
  input.isConnected = false;
  assert.equal(probe(), 'clear');
});
