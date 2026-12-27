import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

const base = {
  supported: true, installed: true, onPath: true, hostReady: true, canAddToPath: true, bundled: true,
  updateAvailable: false, shadowedBy: null, installPath: '/demo/bin/cockpit-cli',
  verificationCommand: 'cockpit-cli doctor --json', skillCommand: '/demo/bin/cockpit-cli skill',
};

function children(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(children);
  return tree?.props ? [tree, ...children(tree.props.children)] : [];
}

function fixture(invoke: (name: string, opts?: any) => Promise<unknown>) {
  const clipboard: string[] = [];
  const h = loadHookModule(new URL('./SettingsDesktopCliSection.tsx', import.meta.url), {
    '@tauri-apps/api/core': { invoke },
    '@tauri-apps/plugin-clipboard-manager': { writeText: (text: string) => clipboard.push(text) },
    'react-i18next': { useTranslation: () => ({ t: (key: string, params?: { error: string }) => params?.error ?? key }) },
  });
  h.render(() => h.exports.SettingsDesktopCliSection());
  const elements = () => children(h.flush());
  const action = (key: string) => elements().find(el =>
    el.type === 'button' && [el.props.children].flat().includes(key));
  async function expand(index: number) {
    elements().filter(el => el.type === 'button' && el.props['aria-controls'])[index].props.onClick();
    await settlePromises();
  }
  return { elements, action, expand, clipboard, unmount: h.unmount };
}

test('About keeps paths hidden until expanded and separates verification, AI handoff and MCP formats', async () => {
  const cli = fixture(async (command, args) => {
    if (command === 'desktop_cli_status') return base;
    assert.equal(command, 'desktop_cli_mcp_config');
    return args.format + '-example';
  });
  await settlePromises();
  assert.equal(cli.elements().filter(el => el.props['aria-expanded'] === false).length, 4);
  assert.equal(cli.elements().some(el => el.type === 'code'), false);
  await cli.expand(0);
  assert.ok(cli.elements().some(el => el.props.children === base.installPath));
  cli.action('common.copy').props.onClick();
  await settlePromises();
  assert.deepEqual(cli.clipboard, [base.verificationCommand]);
  await cli.expand(1);
  assert.ok(!cli.elements().some(el => el.props.children === base.installPath));
  cli.action('settings.commandLine.copySetupPrompt').props.onClick();
  await settlePromises();
  assert.ok(cli.clipboard[1].includes(base.skillCommand));
  assert.ok(cli.clipboard[1].endsWith('json-example'));
  await cli.expand(2);
  cli.action('settings.commandLine.copyCodexMcp').props.onClick();
  await settlePromises();
  assert.equal(cli.clipboard[2], 'codex-example');
  cli.action('settings.commandLine.copyJsonMcp').props.onClick();
  await settlePromises();
  assert.equal(cli.clipboard[3], 'json-example');
  cli.unmount();
});

test('skill export remains available without an installed CLI and update failures are retryable', async () => {
  const calls: string[] = [];
  const cli = fixture(async name => {
    calls.push(name);
    if (name === 'desktop_cli_status') return { ...base, installed: false, skillCommand: null };
    if (name === 'desktop_cli_export_skill') return true;
    assert.equal(name, 'desktop_cli_install');
    if (calls.filter(c => c === name).length === 1) throw 'fixture install failed';
    return base;
  });
  await settlePromises();
  await cli.expand(3);
  assert.equal(cli.action('settings.commandLine.copySkillPrompt'), undefined);
  cli.action('settings.commandLine.exportSkill').props.onClick();
  await settlePromises();
  assert.ok(cli.action('settings.commandLine.skillExported'));
  cli.action('settings.commandLine.install').props.onClick();
  await settlePromises();
  assert.equal(cli.elements().find(el => el.props.role === 'alert').props.children, 'fixture install failed');
  cli.action('settings.commandLine.install').props.onClick();
  await settlePromises();
  assert.ok(cli.action('settings.commandLine.copySkillPrompt'));
  assert.ok(!cli.elements().some(el => el.props.role === 'alert'));
  assert.deepEqual(calls, ['desktop_cli_status', 'desktop_cli_export_skill', 'desktop_cli_install', 'desktop_cli_install']);
  cli.unmount();
});
