import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { actionKey, initialStep, methodKey, pageForAccount } from './model';
import { placeGuide } from './placement';
import { MENU_VISIBLE_PLATFORM_IDS } from '../../types/platform';

const accounts = [{ id: 'old' }, { id: 'new' }];

test('automatic tours start once regardless of account count and resume only a matching ID', () => {
  assert.equal(initialStep({ stage: 'new' }, [], true, false).step, 'add');
  assert.equal(initialStep({ stage: 'new' }, accounts, true, false).step, 'add');
  assert.equal(initialStep({ stage: 'new' }, accounts, false, false).step, 'idle');
  for (const stage of ['started', 'skipped', 'complete'] as const) {
    assert.equal(initialStep({ stage }, [], true, false).step, 'idle');
    assert.equal(initialStep({ stage }, accounts, true, false).step, 'idle');
    assert.equal(initialStep({ stage }, accounts, false, true).step, 'add');
  }
  const saved = { stage: 'switch' as const, id: 'new' };
  assert.deepEqual(initialStep(saved, accounts, true, false), { step: 'switch', id: 'new' });
  assert.equal(initialStep(saved, [{ id: 'old' }], true, false).step, 'idle');
  assert.equal(initialStep(saved, accounts, false, false).step, 'idle');
  assert.equal(initialStep(saved, accounts, false, true).step, 'switch');
  assert.equal(pageForAccount(accounts, 'new', 1), 2);
  assert.equal(pageForAccount(accounts, 'missing', 1), null);
});

test('the tooltip fits a 600px window and never covers the selected button, including long text', () => {
  for (const width of [320, 860, 1440]) {
    for (const top of [0, 80, 273, 410, 564]) {
      for (const left of [0, width / 2, width - 36]) {
        const rect = { left, width: 36, top, bottom: top + 36 };
        const cardWidth = Math.min(width - 24, 340);
        for (const height of [130, 330, 1100]) {
          const pos = placeGuide(rect, cardWidth, height, width, 600);
          const end = pos.top + Math.min(height, pos.maxHeight);
          assert.ok(pos.left >= 12 && pos.left + cardWidth <= width - 12);
          assert.ok(pos.top >= 12 && end <= 588 && pos.maxHeight > 0);
          assert.ok(pos.top > rect.bottom || end < rect.top);
        }
      }
    }
  }
});

test('the add guide prefers the empty area over the toolbar and keeps a short window usable', () => {
  const rect = { top: 221, bottom: 281, left: 820, width: 36 };
  const above = placeGuide(rect, 340, 164, 1280, 800, true);
  assert.ok(above.top >= 12 && above.top + 164 < rect.top);
  const below = placeGuide(rect, 340, 226, 900, 600, true);
  assert.ok(below.top > rect.bottom && below.top + 226 < 600);
});

function fixture(globals: Record<string, unknown> = {}) {
  const values = new Map<string, string>();
  const localStorage = {
    getItem: (key: string) => values.get(key),
    setItem: (key: string, value: string) => values.set(key, value),
  };
  const model = loadHookModule(new URL('./model.ts', import.meta.url), {}, { localStorage }).exports;
  const h = loadHookModule(new URL('./AccountGuide.tsx', import.meta.url), {
    './model': model,
    'react-dom': { createPortal: (children: unknown) => children },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, { document: { body: {} }, ...globals });
  const pages: number[] = [];
  const props = {
    platform: 'cursor', ready: false, active: true, open: false, busy: false, currentId: '',
    accounts: [] as { id: string }[], items: [] as { id: string }[],
    pagination: { pageSize: 1, currentPage: 1, setCurrentPage: (n: number) => pages.push(n) },
    close: () => { props.open = false; },
  };
  function session() {
    const component = h.exports.AccountGuide(props);
    return component.type(component.props);
  }
  h.render(session);
  function bubble() {
    return h.flush().props.children[1]?.props?.children[1]?.props;
  }
  function title() {
    return bubble()?.children[0].props.children[0].props.children;
  }
  function click(key: string) {
    const control = bubble()?.children[3].props.children.find((item: any) => item?.props?.children === key);
    assert.ok(control, key);
    control.props.onClick();
    h.flush();
  }
  return { h, model, props, pages, values, bubble, title, click };
}

test('real save, delayed list, modal close, pagination and matching switch drive the tour', () => {
  const { h, model, props, pages, title, values, click } = fixture();
  assert.equal(title(), undefined);
  props.ready = true;
  assert.equal(title(), 'accountGuide.add');
  h.replayEffects();
  props.open = true;
  assert.equal(title(), 'accountGuide.method');
  click('common.gotIt');
  assert.equal(title(), undefined);
  model.guideAdded('cursor', []);
  model.guideAdded('kiro', { id: 'other' });
  assert.equal(model.readProgress('cursor').stage, 'started');
  model.guideAdded('cursor', [{ id: 'new', token: 'private' }, { id: 'second' }]);
  assert.equal(title(), undefined);
  assert.equal(model.readProgress('cursor').id, 'new');
  assert.ok(![...values.values()].join('').includes('private'));
  props.open = false;
  props.accounts = accounts;
  assert.equal(title(), 'accountGuide.use');
  assert.deepEqual(pages, []);
  props.items = accounts;
  h.flush();
  h.flush();
  assert.deepEqual(pages, [2]);
  model.guideUsed('cursor', 'old');
  model.guideUsed('kiro', 'new');
  assert.equal(title(), 'accountGuide.use');
  model.guideUsed('cursor', 'new');
  assert.equal(title(), 'accountGuide.complete');
  assert.equal(model.readProgress('cursor').stage, 'complete');
  click('common.gotIt');
  props.active = false;
  h.flush();
  props.active = true;
  props.accounts = [];
  assert.equal(title(), undefined);
  h.unmount();
});

test('manual replay previews all steps with no dialog, add or switch, even with automatic tours disabled', () => {
  const { h, model, props, title, click } = fixture();
  model.setAutoEnabled(false);
  props.accounts = accounts;
  props.ready = true;
  assert.equal(title(), undefined);
  model.replayGuide('cursor');
  assert.equal(title(), 'accountGuide.add');
  click('accountGuide.method');
  assert.equal(title(), 'accountGuide.method');
  click('common.back');
  click('accountGuide.method');
  click('accountGuide.showAction');
  assert.equal(title(), 'accountGuide.use');
  assert.equal(props.open, false);
  click('accountGuide.finish');
  assert.equal(title(), undefined);
  assert.equal(model.autoEnabled(), false);
  assert.equal(model.readProgress('cursor').stage, 'complete');
  h.unmount();
});

test('non-closing import can return to the active account and a deferred guide resumes from the manual', () => {
  const { h, model, props, title, click } = fixture();
  props.ready = true;
  h.flush();
  props.open = true;
  h.flush();
  model.guideAdded('cursor', { id: 'new' }, true);
  assert.equal(title(), 'accountGuide.added');
  props.accounts = accounts;
  props.currentId = 'new';
  click('accountGuide.showAction');
  assert.equal(title(), 'accountGuide.current');
  click('accountGuide.later');
  assert.equal(model.readProgress('cursor').stage, 'switch');
  props.active = false;
  h.flush();
  model.setAutoEnabled(false);
  model.requestGuide('cursor');
  assert.equal(model.takeGuideRequest('codex'), false);
  props.active = true;
  assert.equal(title(), 'accountGuide.current');
  assert.equal(model.hasGuideRequest('cursor'), false);
  h.unmount();
});

test('manual lists all available account pages including Claude CLI and linked platforms', () => {
  const { model, h: session } = fixture();
  session.unmount();
  const h = loadHookModule(new URL('./GuideDirectory.tsx', import.meta.url), {
    './model': model, './AccountGuide': {},
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../utils/platformMeta': { getPlatformLabel: (id: string) => id, renderPlatformIcon: () => null },
  });
  const entries = h.exports.guideDirectory((key: string) => key) as { page: string; platform: string }[];
  const targets = entries.map(entry => entry.page);
  assert.equal(new Set(targets).size, targets.length);
  assert.equal(entries.length, MENU_VISIBLE_PLATFORM_IDS.length);
  for (const page of ['overview', 'claude', 'claude-cli', 't3code', 'orca', 'codex', 'workbuddy_ai', 'trae-solo-cn']) {
    assert.ok(targets.includes(page));
  }
  assert.ok(!targets.includes('codex-api-service'));
  const result = h.exports.GuideDirectory({ query: 'codex', onNavigate: (page: string) => assert.equal(page, 'codex') });
  const buttons = result.props.children[1].props.children;
  assert.equal(buttons.length, 1);
  buttons[0].props.onClick();
  assert.ok(model.hasGuideRequest('codex'));
});

test('each platform resolves method, action and status translations in every locale', () => {
  const folder = new URL('../../locales/', import.meta.url);
  for (const file of readdirSync(folder).filter(name => name.endsWith('.json'))) {
    const guide = JSON.parse(readFileSync(new URL(file, folder), 'utf8')).accountGuide;
    for (const platform of [...MENU_VISIBLE_PLATFORM_IDS, 'claude_cli', 'gemini_desktop'] as const) {
      assert.ok(guide.methods[methodKey(platform)], file + platform);
      assert.ok(guide.actions[actionKey(platform)], file + platform);
    }
    for (const key of ['new', 'started', 'skipped', 'complete']) assert.ok(guide.status[key], file);
    assert.ok(guide.actions.picker);
  }
});

test('skipping only affects the chosen platform and replay does not change the global preference', () => {
  const { h, model, props, title, click } = fixture();
  props.ready = true;
  assert.equal(title(), 'accountGuide.add');
  click('accountGuide.skip');
  assert.equal(title(), undefined);
  assert.equal(model.readProgress('cursor').stage, 'skipped');
  assert.equal(model.readProgress('codex').stage, 'new');
  props.active = false;
  h.flush();
  props.active = true;
  assert.equal(title(), undefined);
  model.replayGuide('cursor');
  assert.equal(title(), 'accountGuide.add');
  assert.equal(model.autoEnabled(), true);
  h.unmount();
});

test('Devin reports the returned account ID only after authorization succeeds, including a repeat login', async () => {
  const ids: string[] = [];
  const errors: string[] = [];
  let attempts = 0;
  const form = loadHookModule(new URL('../DevinAuthorizationCodeForm.tsx', import.meta.url), {
    '../services/windsurfService': {
      addWindsurfAccountWithDevinCode: async () => {
        if (++attempts === 1) throw 'devin_desktop_code_rejected';
        return 'existing-id';
      },
    },
    '../services/authorizationBrowserService': {},
    './authorization/ExternalAuthorizationAction': {},
    './AuthorizationLinkField': {},
    './ModalErrorMessage': { useModalErrorState: () => ({ clear() {}, report: (error: string) => errors.push(error) }) },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, { URL, URLSearchParams });
  form.render(() => form.exports.DevinAuthorizationCodeForm({ onAuthorized: (id: string) => ids.push(id) }));
  for (const code of ['rejected', 'accepted']) {
    const field = form.flush().props.children[3].props.children[1].props.children;
    field.props.onChange({ target: { value: code } });
    form.flush().props.onSubmit({ preventDefault() {} });
    await new Promise(resolve => setImmediate(resolve));
    form.flush();
    assert.deepEqual(ids, code === 'rejected' ? [] : ['existing-id']);
  }
  assert.deepEqual(errors, ['windsurf.devinAuth.codeRejected']);
  form.unmount();
});

test('the highlight follows the saved account and yields to a real confirmation dialog', () => {
  let frame: (() => void) | undefined;
  const events: Record<string, () => void> = {};
  let confirmation = false;
  const space = new Map<string, string>();
  const toolbar = {
    dataset: {},
    getBoundingClientRect: () => ({ top: 20, bottom: 82 }),
    style: {
      setProperty: (key: string, value: string) => space.set(key, value),
      removeProperty: (key: string) => space.delete(key),
    },
  };
  const element = (name: string, top: number) => ({
    name, style: {}, hidden: false, dataset: { guideUse: name },
    getClientRects: () => [1],
    closest: (selector: string) => name === 'add' && selector === '.toolbar' ? toolbar : null,
    matches: () => false,
    contains: () => false,
    getBoundingClientRect: () => ({ left: 450, top, bottom: top + 32, right: 482, width: 32, height: 32 }),
    scrollIntoView() {},
    scrollHeight: 155, offsetWidth: 300,
  });
  const add = element('add', 35);
  const old = element('old', 210);
  const added = element('new', 510);
  const dialog = element('dialog', 100);
  const help = element('help', 35);
  const card = element('card', 0);
  const ring = element('ring', 0);
  const target = {
    addEventListener(name: string, fn: () => void) { events[name] = fn; },
    removeEventListener(name: string) { delete events[name]; },
  };
  class Observer { observe() {} disconnect() {} unobserve() {} }
  const { h, model, props, title } = fixture({
    window: { ...target, innerWidth: 600, innerHeight: 600 },
    document: {
      ...target, body: {},
      querySelectorAll(selector: string) {
        if (selector.includes('modal-overlay')) return confirmation ? [dialog] : [];
        if (selector === '[data-guide-add]') return [add];
        if (selector === '[data-guide-use="new"]') return [added];
        return [old];
      },
    },
    requestAnimationFrame: (fn: () => void) => { frame = fn; return 1; },
    cancelAnimationFrame: () => { frame = undefined; },
    CSS: { escape: (id: string) => id }, MutationObserver: Observer, ResizeObserver: Observer,
  });
  props.ready = true;
  const controls = h.flush().props.children;
  controls[0].props.ref.current = help;
  const portal = controls[1].props.children;
  portal[0].props.ref.current = ring;
  portal[1].props.ref.current = card;
  h.replayEffects();
  assert.equal(Reflect.get(ring.style, 'top'), '31px');
  assert.equal(space.size, 0);
  assert.deepEqual(toolbar.dataset, {});
  assert.ok(Number.parseInt(Reflect.get(card.style, 'top'), 10) >= 82);
  props.open = true;
  h.flush();
  assert.equal(space.size, 0);
  assert.deepEqual(toolbar.dataset, {});
  model.guideAdded('cursor', { id: 'new' });
  props.open = false;
  props.accounts = accounts;
  assert.equal(title(), 'accountGuide.use');
  assert.equal(Reflect.get(ring.style, 'top'), '506px');
  confirmation = true;
  events.resize();
  frame?.();
  assert.equal(card.hidden, true);
  assert.equal(ring.hidden, true);
  confirmation = false;
  events.scroll();
  frame?.();
  assert.equal(card.hidden, false);
  assert.equal(ring.hidden, false);
  h.unmount();
  assert.deepEqual(events, {});
});

test('existing accounts get a first tour once and can continue manually after leaving', () => {
  const { h, model, props, title, click } = fixture();
  props.accounts = accounts;
  props.currentId = 'old';
  props.ready = true;
  assert.equal(title(), 'accountGuide.add');
  assert.equal(model.readProgress('cursor').stage, 'started');
  props.active = false;
  h.flush();
  props.active = true;
  assert.equal(title(), undefined);
  props.active = false;
  h.flush();
  model.requestGuide('cursor');
  props.active = true;
  assert.equal(title(), 'accountGuide.add');
  click('accountGuide.method');
  click('accountGuide.showAction');
  assert.equal(title(), 'accountGuide.use');
  assert.equal(props.open, false);
  h.unmount();
});
