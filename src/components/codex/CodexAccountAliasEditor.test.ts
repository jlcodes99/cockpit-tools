import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness.ts';

test('instance alias picker masks account names, keeps the plan, and edits only the selected ID', () => {
  const saved: [string, string][] = [];
  const accounts = [{ id: 'A', email: 'long@example.org' }, { id: 'B', email: 'second@example.org' }];
  const Dropdown = () => null;
  const harness = loadHookModule(new URL('./CodexAccountAliasEditor.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../SingleSelectDropdown': { SingleSelectDropdown: Dropdown },
    '../../utils/codexAccountAlias': {
      getCodexAccountAlias: (account: { id: string }) => account.id,
      saveCodexAccountAlias: (id: string, value: string) => saved.push([id, value]),
    },
  });
  const toggle = harness.render(() => harness.exports.CodexAccountAliasEditor({
    accounts,
    mask: () => '***',
    renderBadge: (account: { id: string }) => account.id === 'A' ? 'TEAM' : 'PRO',
  }));
  toggle.props.onClick();
  const [picker, input] = harness.flush().props.children;
  assert.equal(picker.type, Dropdown);
  assert.equal(picker.props.options[0].label, '***');
  assert.equal(picker.props.options[0].badge, 'TEAM');
  assert.equal(picker.props.options[1].badge, 'PRO');
  input.props.onChange({ target: { value: 'discard' } });
  picker.props.onChange('B');
  const [, second] = harness.flush().props.children;
  assert.equal(second.props.value, 'B');
  second.props.onChange({ target: { value: 'new name' } });
  harness.flush().props.onSubmit({ preventDefault() {} });
  assert.deepEqual(saved, [['B', 'new name']]);
  harness.flush().props.onClick();
  const [, draft, buttons] = harness.flush().props.children;
  draft.props.onChange({ target: { value: 'cancelled' } });
  buttons.props.children[1].props.onClick();
  assert.equal(harness.flush().type, 'button');
  assert.equal(saved.length, 1);
});
