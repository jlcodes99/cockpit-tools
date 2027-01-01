import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../../tests/helpers/reactHookHarness';
import { codexApiKeyInspectionCardId } from '../../../hooks/useCodexApiKeyInspection';

test('Key quick jump survives dropdown focus restoration on repeated offscreen selections', () => {
  const items = ['a', 'b', 'c', 'four:4'].map(id => ({ id, label: 'same name' }));
  const frames: Array<() => void> = [];
  let top = 0;
  let focused = '';
  const fourth = {
    isConnected: true,
    focus(options: FocusOptions) {
      assert.equal(options.preventScroll, true);
      focused = 'fourth';
    },
    scrollIntoView(options: ScrollIntoViewOptions) {
      assert.equal(options.block, 'start');
      top = 900;
    },
  };
  const h = loadHookModule(new URL('./ServiceActivity.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../../hooks/useCodexApiKeyInspection': { codexApiKeyInspectionCardId },
    '../../codex/CodexUsageTrend': {}, '../../SingleSelectDropdown': { SingleSelectDropdown: 'dropdown' },
    '../WorkspaceSearch': {}, '../workspaceNavigation': {},
  }, {
    document: { getElementById: (id: string) => id === codexApiKeyInspectionCardId(items[3].id) ? fourth : null },
    requestAnimationFrame: (callback: () => void) => frames.push(callback),
  });
  const menu = h.render(() => h.exports.KeyIndex({ items })).props.children.props;
  function selectFourth() {
    menu.onChange(menu.options[3].value);
    // SingleSelectDropdown closes and focuses its trigger synchronously after onChange.
    focused = 'trigger';
    top = 0;
    frames.splice(0).forEach(frame => frame());
  }
  for (let i = 0; i < 2; i++) {
    selectFourth();
    assert.equal(top, 900);
    assert.equal(focused, 'fourth');
  }
  fourth.isConnected = false;
  selectFourth();
  assert.equal(focused, 'trigger');
  assert.equal(top, 0);
  h.unmount();
});
