import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { Children, createElement, isValidElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import en from '../../locales/en.json';

const desktop = en.antigravityLaunch;
const visibilityKey = 'agtools.antigravity.common_settings_visible.v1';

type ViewProps = {
  children?: ReactNode;
  'aria-label'?: string;
  checked?: boolean;
  ariaLabel?: string;
  value?: string;
  title?: string;
  role?: string;
  message?: string;
  onClick?: () => void;
  onChange?: (event: { currentTarget: { checked: boolean } }) => void;
};

function findView(node: ReactNode, predicate: (props: ViewProps) => boolean): ViewProps | undefined {
  if (!isValidElement<ViewProps>(node)) return;
  if (predicate(node.props)) return node.props;
  for (const child of Children.toArray(node.props.children)) {
    const match = findView(child, predicate);
    if (match) return match;
  }
}

function setupVisibility({ value = null, loading, dropdown = false }: { value?: string | null; loading?: Promise<void>; dropdown?: boolean } = {}) {
  let saved = value;
  const writes: string[] = [];
  const preference = {
    get value() { return saved; },
    set value(next: string | null) { saved = next; },
    writeError: '',
  };
  const noop = () => {};
  const translate = (key: string, options?: { error?: string }) =>
    options?.error ? `${key}: ${options.error}` : key;
  const harness = loadHookModule(new URL('./AntigravityDesktopSettings.tsx', import.meta.url), {
    'react-dom': { createPortal: (node: ReactNode) => node },
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '@tauri-apps/api/core': { invoke: async () => ({}) },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: (key: string) => {
      assert.equal(key, visibilityKey);
      return saved;
    } },
    '../../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../../utils/durableUiSettings': {
      ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY: visibilityKey,
      areDurableUiSettingsHydrated: () => !loading,
      hydrateDurableUiSettings: () => loading,
      saveDurableUiSetting: async (key: string, next: string) => {
        assert.equal(key, visibilityKey);
        if (preference.writeError) throw new Error(preference.writeError);
        writes.push(next);
        saved = next;
      },
    },
    '../ModalErrorMessage': {
      ModalErrorMessage: () => null,
      useModalErrorState: () => {
        const [message, setMessage] = harness.hooks.useState(null);
        return { message, report: setMessage, clear: () => setMessage(null) };
      },
    },
    '../SingleSelectDropdown': { SingleSelectDropdown: (props: Record<string, unknown>) => dropdown ? createElement('select', props) : null },
  }, { document: { body: {} }, window: new EventTarget() });
  return { harness, preference, writes };
}

const labelClasses = {
  overview: 'antigravity-common-setting-label',
  general: 'row-label row-title',
  quick: 'qs-row-label',
};

for (const variant of ['overview', 'general', 'quick'] as const) {
  test(`${variant} shows the local language tooltip alongside the quota capsule tooltip`, () => {
    const harness = loadHookModule(new URL('./AntigravityDesktopSettings.tsx', import.meta.url), {
      'react-i18next': {
        useTranslation: () => ({
          t: (key: string) => desktop[key.replace('antigravityLaunch.', '') as keyof typeof desktop] ?? key,
        }),
      },
      '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    });
    const { AntigravityDesktopSettingsFields, readAntigravityDesktopSettings } = harness.exports;
    const markup = renderToStaticMarkup(harness.render(() => AntigravityDesktopSettingsFields({
      settings: readAntigravityDesktopSettings(),
      onChange: () => {},
      variant,
    })));

    assert.ok(markup.includes(
      `class="${labelClasses[variant]}" title="${desktop.desktopLanguage} · ${desktop.desktopLanguageTooltip}"`,
    ));
    assert.ok(markup.includes(
      `title="${desktop.desktopQuotaCapsule} · ${desktop.desktopQuotaCapsuleRecommended} · ${desktop.desktopQuotaCapsuleTooltip.replace(/'/g, '&#x27;')}"`,
    ));
  });
}

test('agy-only is opt-in and restoring desktop defaults leaves the quota policy alone', () => {
  const { harness } = setupVisibility({ dropdown: true });
  const { AntigravityDesktopSettingsFields, readAntigravityDesktopSettings } = harness.exports;
  assert.equal(readAntigravityDesktopSettings({}).antigravity_quota_agy_only, false);
  for (const variant of ['general', 'quick'] as const) {
    let updates: Record<string, unknown> = {};
    const view = harness.render(() => AntigravityDesktopSettingsFields({
      settings: readAntigravityDesktopSettings({ antigravity_quota_agy_only: true }),
      onChange: (patch: Record<string, unknown>) => { updates = patch; },
      variant,
    }));
    const select = findView(view, props => props.ariaLabel === 'antigravityLaunch.quotaSource');
    assert.equal(select?.value, 'agy');
    const change = select?.onChange as unknown as (value: string) => void;
    change('fallback');
    assert.equal(updates.antigravity_quota_agy_only, false);
    change('agy');
    assert.equal(updates.antigravity_quota_agy_only, true);
    const restore = findView(view, props => props.title === 'antigravityLaunch.restoreDesktopDefaults');
    assert.ok(restore?.onClick);
    restore.onClick();
    assert.equal('antigravity_quota_agy_only' in updates, false);
  }
});

test('both settings entries wire the desktop language field and the same quota polling hint', () => {
  const general = readFileSync(new URL('../../pages/SettingsGeneralPanel.tsx', import.meta.url), 'utf8');
  const quick = readFileSync(new URL('../QuickSettingsPopover.tsx', import.meta.url), 'utf8');
  assert.match(general, /<AntigravityDesktopSettingsFields\b[^>]*\bvariant="general"/);
  assert.match(quick, /<AntigravityDesktopSettingsFields\b[^>]*\bvariant="quick"/);
  assert.match(general, /<AntigravityCommonSettingsVisibility variant="general"/);
  assert.match(quick, /<AntigravityCommonSettingsVisibility variant="quick"/);
  assert.match(general, /className="row-desc">\{t\('settings\.general\.antigravityAutoRefreshDesc'\)\}/);
  assert.match(quick, /type === 'antigravity' && \(\s*<div className="qs-hint">\{t\('settings\.general\.antigravityAutoRefreshDesc'\)\}/);
});

test('overview confirmation explains recovery, supports cancel and preserves the panel on save failure', async (t) => {
  const { harness, preference, writes } = setupVisibility();
  t.after(harness.unmount);
  harness.render(() => harness.exports.AntigravityCommonSettings()?.type());

  const showConfirmation = () => {
    const close = findView(harness.flush(), props => props['aria-label'] === 'antigravityLaunch.hideCommonSettings');
    assert.ok(close?.onClick);
    close.onClick();
  };
  showConfirmation();
  const dialog = findView(harness.flush(), props => props.role === 'dialog');
  assert.ok(dialog);
  assert.ok(findView(harness.flush(), props => props.children === 'antigravityLaunch.hideCommonSettingsConfirm'));
  assert.deepEqual(writes, []);

  const cancel = findView(harness.flush(), props => props.children === 'common.cancel');
  assert.ok(cancel?.onClick);
  cancel.onClick();
  assert.equal(findView(harness.flush(), props => props.role === 'dialog'), undefined);
  assert.deepEqual(writes, []);

  showConfirmation();
  const confirm = () => {
    const button = findView(harness.flush(), props => props.children === 'common.close');
    assert.ok(button?.onClick);
    button.onClick();
  };
  preference.writeError = 'disk unavailable';
  confirm();
  await settlePromises();
  assert.ok(findView(harness.flush(), props => props.role === 'dialog'));
  assert.ok(findView(harness.flush(), props => props.message?.includes('disk unavailable') === true));
  assert.equal(preference.value, null);

  preference.writeError = '';
  confirm();
  await settlePromises();
  assert.equal(harness.flush(), undefined);
  assert.deepEqual(writes, ['0']);
});

test('a hidden overview stays hidden across hydration and can be restored from either settings entry', async (t) => {
  const ready = deferred<void>();
  const { harness, preference, writes } = setupVisibility({ loading: ready.promise });
  t.after(harness.unmount);
  const overview = () => harness.exports.AntigravityCommonSettings();
  assert.equal(harness.render(overview), null);
  preference.value = '0';
  ready.resolve();
  await settlePromises();
  assert.equal(harness.flush(), null);

  // A settings entry mounts independently from the overview, with the same preference key.
  for (const variant of ['general', 'quick'] as const) {
    const entry = setupVisibility({ value: '0' });
    t.after(entry.harness.unmount);
    const ui = entry.harness.render(() => entry.harness.exports.AntigravityCommonSettingsVisibility({ variant }));
    const toggle = findView(ui, props => props.role === 'switch');
    assert.equal(toggle?.checked, false);
    assert.ok(toggle?.onChange);
    toggle.onChange({ currentTarget: { checked: true } });
    await settlePromises();
    assert.deepEqual(entry.writes, ['1']);
    assert.equal(findView(entry.harness.flush(), props => props.role === 'switch')?.checked, true);
    preference.value = entry.preference.value;
    assert.ok(harness.flush());

    const enabled = findView(entry.harness.flush(), props => props.role === 'switch');
    assert.ok(enabled?.onChange);
    enabled.onChange({ currentTarget: { checked: false } });
    await settlePromises();
    assert.deepEqual(entry.writes, ['1', '0']);
    preference.value = entry.preference.value;
    assert.equal(harness.flush(), null);
  }
  assert.deepEqual(writes, []);
});

test('the wakeup switch references the visible network and account risk notice', () => {
  const page = readFileSync(new URL('../../pages/WakeupTasksPage.tsx', import.meta.url), 'utf8');
  assert.match(page, /<input\s+type="checkbox"\s+checked=\{wakeupEnabled\}[^>]*aria-describedby="wakeup-network-notice"/);
  assert.match(page, /<p className="wakeup-hint" id="wakeup-network-notice">\{t\('wakeup\.networkNotice'\)\}<\/p>/);
});
