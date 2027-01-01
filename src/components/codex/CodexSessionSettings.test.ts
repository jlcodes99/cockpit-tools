import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodexAutomaticSessionRepair } from '../../types/codex';

function elements(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return node?.props ? [node, ...elements(node.props.children)] : [];
}

test('only desktop adds the fifth target and saves the configured prompt for that instance', async () => {
  for (const { launchMode, isDefault } of [
    { launchMode: 'app', isDefault: false }, { launchMode: 'cli', isDefault: true },
    { launchMode: 'app', isDefault: true },
  ]) {
    const saved: any[] = [];
    const body = {};
    let locked = false;
    const h = loadHookModule(new URL('./CodexSessionResumeDialog.tsx', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      'react-dom': { createPortal: (children: unknown, target: unknown) => {
        assert.equal(target, body);
        return children;
      } },
      '../../hooks/useModalScrollLock': { useModalScrollLock: (open: boolean) => { locked = open; } },
      '../ui/Switch': { Switch: 'switch' },
      '../../hooks/useEscClose': { useEscCloseTopmost() {} },
      '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
      '../ModalErrorMessage': { ModalErrorMessage: 'error' },
      '../SingleSelectDropdown': { SingleSelectDropdown: 'select' },
      '../../services/codexInstanceService': {
        quotaResumeQueue: async () => [],
        getCodexSessionResumeSettings: async () => ({
          enabled: true, target: 'specific', prompt: 'continue', resumeAfterQuotaReset: false,
        }),
        saveCodexSessionResumeSettings: async (id: string, settings: object) => saved.push([id, { ...settings }]),
      },
    }, { document: { body }, window: { setTimeout, clearTimeout } });
    h.render(() => {
      const dialog = h.exports.CodexSessionResumeDialog({ instances: [{ id: 'test', launchMode, isDefault }] });
      const form = elements(dialog).find(item => item.type.name === 'ResumeForm');
      return form.type(form.props);
    });
    await settlePromises();
    assert.equal(locked, true);
    const formFields = () => elements(h.flush()).filter(item => item.props.ariaLabel !== 'instances.columns.instance');
    const selects = formFields().filter(item => item.type === 'select');
    const bodyNode = elements(h.flush()).find(item => item.props.className === 'modal-body');
    const footer = elements(h.flush()).find(item => item.props.className === 'modal-footer');
    assert.equal(elements(bodyNode).some(item => item.props.type === 'submit'), false);
    assert.equal(elements(footer).some(item => item.props.type === 'submit'), true);
    assert.equal(selects.length, launchMode === 'app' ? 2 : 1);
    const control = (type: string) => formFields().find(item => item.type === type).props;
    const toggles = () => formFields().filter(item => item.type === 'switch' && !item.props.id.endsWith('-pool'));
    const submit = async () => {
      control('form').onSubmit({ preventDefault() {} });
      await settlePromises();
    };
    const select = control('select');
    const original = ['recentActivity', 'lastCreated', 'previousDesktopSession', 'specific'];
    assert.deepEqual(Array.from(select.options, (v: any) => v.value),
      launchMode === 'cli' ? original : [...original, 'allRunning']);
    const supported = isDefault && launchMode === 'app';
    assert.equal(toggles().length, supported ? 2 : 1);
    if (supported) {
      assert.equal(toggles()[1].props.checked, false);
      await submit();
      assert.equal(saved.length, 0);
      assert.ok(formFields().some(item => item.props.role === 'alert' && item.props.children === 'codex.instances.sessionResume.invalidId'));
      const threadId = '734903c9-d134-4512-ab57-a31ea5d0000b';
      elements(h.flush()).find(item => item.type === 'input' && item.props.id?.endsWith('-thread'))
        .props.onChange({ target: { value: threadId } });
      assert.equal(formFields().some(item => item.props.role === 'alert'), false);
      toggles()[1].props.onChange({ target: { checked: true } });
      const handoff = () => formFields().find(item => item.type === 'switch' && item.props.id.endsWith('-handoff'))?.props;
      assert.equal(handoff().checked, false);
      handoff().onChange({ target: { checked: true } });
      assert.equal(handoff().checked, true);
      control('textarea').onChange({ target: { value: '   ' } });
      await submit();
      assert.equal(saved.length, 0);
      assert.ok(formFields().some(item => item.props.role === 'alert' && item.props.children === 'codex.instances.sessionResume.promptRequired'));
      control('textarea').onChange({ target: { value: 'continue' } });
      await submit();
      assert.deepEqual(saved, [['test', {
        enabled: true, target: 'specific', prompt: 'continue', threadId, resumeAfterQuotaReset: true, resumeAfterQuotaSwitch: true,
      }]]);
      control('select').onChange('allRunning');
      assert.equal(toggles().length, 1);
      await submit();
      assert.deepEqual(saved[1], ['test', {
        enabled: true, target: 'allRunning', prompt: 'continue', threadId, resumeAfterQuotaReset: false, resumeAfterQuotaSwitch: false,
      }]);
      control('select').onChange('specific');
      assert.equal(toggles()[1].props.checked, false);
      const pool = () => formFields().find(item => item.type === 'switch' && item.props.id.endsWith('-pool')).props;
      toggles()[1].props.onChange({ target: { checked: true } });
      assert.equal(handoff().checked, false);
      handoff().onChange({ target: { checked: true } });
      elements(h.flush()).find(item => item.type === 'input' && item.props.id?.endsWith('-thread'))
        .props.onChange({ target: { value: '734903c9-d134-4512-ab57-a31ea5d0000c' } });
      assert.equal(handoff().checked, false);
      assert.equal(pool().disabled, true);
      control('select').onChange('allRunning');
      assert.equal(pool().disabled, false);
      pool().onChange({ target: { checked: !pool().checked } });
      control('select').onChange('specific');
      assert.equal(toggles()[1].props.checked, false);
      assert.equal(toggles()[1].props.disabled, true);
      assert.equal(pool().disabled, false);
      pool().onChange({ target: { checked: !pool().checked } });
      assert.equal(toggles()[1].props.disabled, false);
    } else if (launchMode === 'app') {
      const wait = selects[1].props;
      assert.equal(wait.ariaLabel, 'codex.instances.sessionResume.waitSeconds');
      assert.equal(wait.value, '25');
      assert.deepEqual(Array.from(wait.options, (v: any) => v.value), ['25', '60', '120']);
      wait.onChange('120');
      const updated = formFields().filter(item => item.type === 'select');
      assert.equal(updated[1].props.value, '120');
      updated[0].props.onChange('allRunning');
      const view = elements(h.flush());
      assert.ok(view.some(item => item.props.children === 'codex.instances.sessionResume.allRunningHint'));
      view.find(item => item.type === 'form').props.onSubmit({ preventDefault() {} });
      await settlePromises();
      assert.deepEqual(saved, [['test', { enabled: true, target: 'allRunning', prompt: 'continue', threadId: null, waitSeconds: 120, resumeAfterQuotaReset: false, resumeAfterQuotaSwitch: false }]]);
    }
    h.unmount();
  }
});

test('subagent resume shows the parent conversation and keeps both IDs available', () => {
  const h = loadHookModule(new URL('./CodexRecoveryResults.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      t: (key: string, args?: { agent: string; parent: string }) =>
        key === 'codex.activeSwitch.subagentOf' ? [args?.agent, args?.parent].join(' / ') : key,
    }) },
  });
  const rows = [
    { threadId: 'child-id', name: 'Reviewer', parentThreadId: 'parent-id', status: 'observed' },
    { threadId: 'parent-id', name: 'Investigate', status: 'started' },
    { threadId: 'unknown-01234567', parentThreadId: 'missing-parent', status: 'uncertain' },
  ];
  const view = elements(h.render(() => h.exports.CodexRecoveryResults({ rows, completed: true })));
  const names = view.filter(node => node.type === 'strong').map(node => node.props);
  assert.equal(names[0].children, 'Reviewer / Investigate');
  assert.equal(names[0].title, 'Reviewer / Investigate\nchild-id\nparent-id');
  assert.equal(names[1].children, 'Investigate');
  assert.equal(names[2].children, '01234567 / missing-parent');
  assert.equal(view.some(node => node.type === 'button'), false);
  h.unmount();
});

test('only pending or retryable rows have actions, and cancelling one leaves the rest intact', async () => {
  const calls: string[] = [];
  const h = loadHookModule(new URL('./CodexRecoveryResults.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/api/core': { invoke: async (cmd: string, { actionId }: any) => {
      calls.push(cmd + '/' + actionId);
      return actionId === 'a';
    } },
  });
  const rows = [
    { threadId: '1', name: 'A', status: 'waiting', actionId: 'a' },
    { threadId: '2', name: null, status: 'waiting', actionId: 'b' },
    { threadId: '3', status: 'turnNotReady', actionId: 'c' },
    { threadId: '4', status: 'uncertain' },
    { threadId: '5', status: 'native' },
    { threadId: '6', status: 'approval' },
  ];
  const render = (completed: boolean) => elements(h.render(() => h.exports.CodexRecoveryResults({
    rows, completed, retrying: null, onRetry: (id: string) => calls.push('retry/' + id),
  }))).filter(item => item.type === 'button');
  const buttons = render(false);
  assert.equal(buttons.length, 3);
  assert.ok(buttons[2].props.disabled);
  buttons[0].props.onClick();
  buttons[1].props.onClick();
  await settlePromises();
  const remaining = render(false);
  assert.equal(remaining.length, 2);
  assert.equal(remaining[0].props['aria-label'], 'codex.desktopResume.cancel · 2');
  const retry = render(true).find(item => item.props.children === 'codex.desktopResume.retry').props;
  assert.ok(!retry.disabled);
  retry.onClick();
  assert.deepEqual(calls, ['codex_cancel_pending_resume/a', 'codex_cancel_pending_resume/b', 'retry/c']);
});

for (const variant of ['general', 'quick-settings']) {
  test(`${variant} shows the same three repair modes and only exposes CLI refresh on macOS`, () => {
    const h = loadHookModule(new URL('./CodexSessionSettings.tsx', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../SingleSelectDropdown': { SingleSelectDropdown: 'select-mode' },
    });
    let cliAutoRefresh: boolean | undefined;
    let sessionRepair: CodexAutomaticSessionRepair | undefined;
    const render = (isMacOS: boolean) => {
      const view = elements(h.render(() => h.exports.CodexSessionSettings({
        variant, isMacOS, cliAutoRefresh, sessionRepair,
        onCliAutoRefreshChange: (value: boolean) => { cliAutoRefresh = value; },
        onSessionRepairChange: (value: CodexAutomaticSessionRepair) => { sessionRepair = value; },
      })));
      return {
        cli: view.find((item) => item.type === 'input')?.props,
        repair: view.find((item) => item.type === 'select-mode').props,
      };
    };
    const initial = render(true);
    assert.equal(initial.cli.checked, false);
    assert.equal(initial.cli['aria-label'], 'codex.cliDaemon.autoRefresh');
    assert.equal(initial.repair.value, 'quick');
    assert.deepEqual(Array.from(initial.repair.options, (option: any) => option.value), ['off', 'index_only', 'quick']);
    initial.cli.onChange({ target: { checked: true } });
    initial.repair.onChange('index_only');
    assert.equal(render(true).cli.checked, true);
    const otherOS = render(false);
    assert.equal(otherOS.cli, undefined);
    assert.equal(otherOS.repair.value, 'index_only');
    otherOS.repair.onChange('off');
    assert.equal(render(false).repair.value, 'off');
    assert.equal(render(true).cli.checked, true);
  });
}

test('general and quick settings use the same config fields and save individual quick edits', () => {
  const quick = readFileSync(new URL('../QuickSettingsPopover.tsx', import.meta.url), 'utf8');
  const general = readFileSync(new URL('../../pages/SettingsCodexPlatformPanel.tsx', import.meta.url), 'utf8');
  assert.match(general, /<CodexSessionSettings\s+variant="general"/);
  assert.match(quick, /<CodexSessionSettings\s+variant="quick-settings"/);
  assert.match(quick, /cliAutoRefresh=\{config\.codex_cli_auto_refresh_on_switch\}/);
  assert.match(quick, /sessionRepair=\{config\.codex_automatic_session_repair\}/);
  assert.match(quick, /saveConfig\(\{ codex_cli_auto_refresh_on_switch: enabled \}\)/);
  assert.match(quick, /saveConfig\(\{ codex_automatic_session_repair: mode \}\)/);
  assert.match(quick, /\{t\('codex\.activeSwitch\.hint'\)\}/);
  assert.match(general, /\{t\('codex\.activeSwitch\.hint'\)\}/);
  assert.doesNotMatch(quick, /codex\.activeSwitch\.needsRestart/);
  assert.doesNotMatch(general, /codex\.activeSwitch\.needsRestart/);
});

test('switch progress modal distinguishes automatic closed-desktop skip from disabled launch', () => {
  const modal = readFileSync(new URL('../CodexSwitchProgressModal.tsx', import.meta.url), 'utf8');
  assert.match(modal, /details\.desktopWasClosed === true/);
  assert.match(modal, /codex\.switchProgress\.detail\.desktopWasClosed/);
  assert.match(modal, /codex\.switchProgress\.detail\.launchDisabled/);
});
