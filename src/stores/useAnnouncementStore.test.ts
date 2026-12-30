import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { AnnouncementState } from '../types/announcement';
import { useAnnouncementStore as store } from './useAnnouncementStore';

function feed(...ids: string[]): AnnouncementState {
  const announcements = ids.map(id => ({
    id, type: 'info', priority: 1, title: id, summary: '', content: id,
    createdAt: '2026-01-01', popup: true, targetVersions: '*',
  }));
  return { announcements, unreadIds: ids, popupAnnouncement: announcements[0] ?? null };
}

test.beforeEach(() => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  store.setState({ ...store.getInitialState(), state: feed('first', 'second') });
});
test.afterEach(() => {
  clearMocks();
  Reflect.deleteProperty(globalThis, 'window');
});

function mountHost() {
  store.setState({ state: feed() });
  let now = 0;
  const window = Object.assign(new EventTarget(), { setInterval() {}, clearInterval() {} });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible', querySelector: () => null });
  const view = loadHookModule(new URL('../components/AnnouncementCenter.tsx', import.meta.url), {
    '../stores/useAnnouncementStore': {
      useAnnouncementStore: (select: (state: ReturnType<typeof store.getState>) => unknown) => select(store.getState()),
    },
    '../hooks/useApiKeyFunCampaign': { useApiKeyFunCampaign: () => false },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    'react-dom': { createPortal: (node: unknown) => node },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, { window, document, Date: class extends Date { static now() { return now; } } });
  const host = view.exports.AnnouncementHost({ onNavigate() {} });
  view.render(() => host.type(host.props));
  return {
    change(language: string) {
      window.dispatchEvent(new CustomEvent('general-language-updated', { detail: { language } }));
    },
    focusAfterInterval() {
      now += 15 * 60_000;
      window.dispatchEvent(new Event('focus'));
    },
    popup: () => renderToStaticMarkup(view.flush()),
    unmount: view.unmount,
  };
}

test('a language change supersedes a pending startup announcement before it can pop up', async t => {
  const startup = deferred<AnnouncementState>();
  let language = 'en';
  mockIPC(command => {
    assert.equal(command, 'announcement_get_state');
    return language === 'en' ? startup.promise : feed('更新说明');
  });
  const host = mountHost();
  t.after(host.unmount);
  language = 'zh-cn';
  host.change(language);
  await settlePromises();
  const pendingPopup = host.popup();
  startup.resolve(feed('Release notes'));
  await settlePromises();
  assert.equal(store.getState().state.announcements[0]?.title, '更新说明');
  assert.match(pendingPopup, /aria-label="更新说明"/);
  assert.match(host.popup(), /aria-label="更新说明"/);
});

test('changing language during a background refresh still requests fresh announcements', async t => {
  const refresh = deferred<AnnouncementState>();
  let language = 'en';
  mockIPC(command => {
    if (command === 'announcement_get_state') return feed();
    assert.equal(command, 'announcement_force_refresh');
    return language === 'en' ? refresh.promise : feed('新公告');
  });
  const host = mountHost();
  t.after(host.unmount);
  await settlePromises();
  host.focusAfterInterval();
  language = 'zh-cn';
  host.change(language);
  refresh.resolve(feed('New announcement'));
  await settlePromises();
  assert.equal(store.getState().state.popupAnnouncement?.title, '新公告');
});

test('announcements follow language changes after startup and stop refreshing on unmount', async () => {
  let language = 'en';
  mockIPC(() => feed(language));
  const host = mountHost();
  await settlePromises();
  assert.deepEqual(store.getState().state.unreadIds, ['en']);
  language = 'fr';
  host.change(language);
  await settlePromises();
  assert.deepEqual(store.getState().state.unreadIds, ['fr']);
  host.unmount();
  language = 'ja';
  host.change(language);
  await settlePromises();
  assert.deepEqual(store.getState().state.unreadIds, ['fr']);
});

test('an older fetch cannot bring back a just-read popup or discard newly delivered announcements', async () => {
  const read = deferred<AnnouncementState>();
  const write = deferred<void>();
  let writes = 0;
  mockIPC(command => {
    if (command === 'announcement_get_state') return read.promise;
    if (command === 'announcement_mark_as_read') { writes++; return write.promise; }
    throw new Error(command);
  });
  const reading = store.getState().fetchState();
  const marking = store.getState().markAsRead('first');
  assert.equal(store.getState().markAsRead('first'), marking);
  assert.deepEqual(store.getState().state.unreadIds, ['first', 'second']);
  write.resolve();
  await marking;
  assert.equal(writes, 1);
  assert.equal(store.getState().state.popupAnnouncement?.id, 'second');
  const snapshot = Object.freeze(feed('first', 'second', 'third'));
  read.resolve(snapshot);
  await reading;
  assert.deepEqual(store.getState().state.unreadIds, ['second', 'third']);
  assert.equal(store.getState().state.popupAnnouncement?.id, 'second');
});

test('mark and refresh errors keep saved content and unread ids and allow retry', async () => {
  mockIPC(() => { throw new Error('offline'); });
  await store.getState().markAllAsRead();
  assert.equal(store.getState().markingAll, false);
  assert.equal(store.getState().error, 'offline');
  assert.deepEqual(store.getState().state.unreadIds, ['first', 'second']);
  const result = await store.getState().fetchState(true);
  assert.equal(result.announcements.length, 2);
  assert.equal(store.getState().loading, false);
  mockIPC(() => null);
  await store.getState().markAllAsRead();
  assert.deepEqual(store.getState().state.unreadIds, []);
  assert.equal(store.getState().state.popupAnnouncement, null);
  assert.equal(store.getState().error, null);
});

test('a slow mark-all cannot acknowledge an unseen item and an older refresh cannot replace a newer one', async () => {
  const write = deferred<void>();
  const stale = deferred<AnnouncementState>();
  let submitted: unknown;
  mockIPC((command, params) => {
    if (command === 'announcement_mark_all_as_read') {
      submitted = params;
      return write.promise;
    }
    if (command === 'announcement_get_state') return stale.promise;
    if (command === 'announcement_force_refresh') return feed('first', 'second', 'third');
    throw new Error(command);
  });
  const marking = store.getState().markAllAsRead();
  const old = store.getState().fetchState();
  await store.getState().fetchState(true);
  stale.reject(new Error('old'));
  await old;
  write.resolve();
  await marking;
  assert.deepEqual(submitted, { ids: ['first', 'second'] });
  assert.deepEqual(store.getState().state.unreadIds, ['third']);
  assert.equal(store.getState().state.announcements.length, 3);
  assert.equal(store.getState().error, null);
});
