import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { CodexAutomaticSessionRepair } from '../../types/codex';

function elements(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return node?.props ? [node, ...elements(node.props.children)] : [];
}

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
});
