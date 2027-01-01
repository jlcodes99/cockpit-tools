import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

test('a hidden invalid model clears only a conflicting search, opens the correct tier and preserves draft identities', t => {
  const frames = new Map<number, () => void>();
  let next = 0;
  function Search() {}
  function LongRates() {}
  const view = loadHookModule(new URL('./CodexModelPriceEditor.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../workspace/WorkspaceSearch': { WorkspaceSearch: Search },
    './CodexLongContextRateInputs': { CodexLongContextRateInputs: LongRates },
  }, {
    requestAnimationFrame: (fn: () => void) => { frames.set(++next, fn); return next; },
    cancelAnimationFrame: (id: number) => frames.delete(id),
  });
  t.after(view.unmount);
  const changes: string[][] = [];
  const props = {
    drafts: ['studio/main', 'lab/alt'].map(modelId => ({ modelId, inputUsdPerMillion: '0' })),
    issue: null as null | { modelId: string; field: string },
    onUpdate: (...args: string[]) => changes.push(args),
    onReset: (id: string) => changes.push(['reset', id]),
  };
  const render = () => nodes(view.render(() => view.exports.CodexModelPriceEditor(props)));
  const search = () => render().find(n => n.type === Search).props;
  search().onChange('  ALT ');
  const rows = () => render().filter(n => n.type === 'section');
  assert.equal(rows().length, 1);
  nodes(rows()[0]).find(n => n.type === 'input').props.onChange({ target: { value: '0.1' } });
  assert.deepEqual(changes.pop(), ['lab/alt', 'inputUsdPerMillion', '0.1']);
  props.issue = { modelId: 'studio/main', field: 'priorityOutputUsdPerMillion' };
  assert.equal(search().value, '');
  assert.deepEqual(rows().map(row => row.props['data-open']), [true, false]);
  const error = () => render().filter(n => n.props.role === 'alert');
  assert.equal(error().length, 1);
  const invalid = render().filter(n => n.props['aria-invalid']);
  assert.equal(invalid.length, 1);
  assert.equal(invalid[0].props['aria-describedby'], error()[0].props.id);
  invalid[0].props.onChange({ target: { value: '0' } });
  assert.deepEqual(changes.pop(), ['studio/main', 'priorityOutputUsdPerMillion', '0']);
  search().onChange('LAB');
  props.issue = { modelId: 'lab/alt', field: 'longContextThresholdTokens' };
  assert.equal(search().value, 'LAB');
  assert.equal(rows().length, 1);
  assert.equal(error().length, 1);
  assert.equal(render().find(n => n.type === LongRates).props.draft.modelId, 'lab/alt');
  render().find(n => n.props.className?.includes('codex-rate-reset')).props.onClick();
  assert.deepEqual(changes.pop(), ['reset', 'lab/alt']);
  props.issue = null;
  assert.equal(error().length, 0);
  assert.equal(frames.size, 0);
});
