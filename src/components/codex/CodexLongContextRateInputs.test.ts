import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

test('long-context groups keep all six rates independent, including zero and cleared prices', () => {
  const view = loadHookModule(new URL('./CodexLongContextRateInputs.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  });
  const draft = {
    modelId: 'vendor/model',
    fastLongInput: '0', fastLongCachedInput: '0.04', fastLongOutput: '12',
    ultrafastLongInput: '8', ultrafastLongCachedInput: undefined, ultrafastLongOutput: '24',
  };
  const changes: [string, string][] = [];
  const tree = view.render(() => view.exports.CodexLongContextRateInputs({
    draft, onChange: (field: string, value: string) => changes.push([field, value]),
  }));
  const groups = nodes(tree).filter(node => node.type === 'fieldset');
  assert.deepEqual(groups.map(group => nodes(group).find(node => node.type === 'legend').props.children),
    ['codex.speed.fast', 'codex.speed.ultrafast']);
  for (const [index, speed] of (['fast', 'ultrafast'] as const).entries()) {
    const inputs = nodes(groups[index]).filter(node => node.type === 'input');
    assert.equal(inputs.length, 3);
    for (const [column, rate] of (['Input', 'CachedInput', 'Output'] as const).entries()) {
      const field = `${speed}Long${rate}` as const;
      const { value, placeholder, onChange } = inputs[column].props;
      assert.equal(value, draft[field] ?? '');
      assert.equal(placeholder, 'codex.contextOverride.automatic');
      const next = column === 2 ? '' : '0.000001';
      onChange({ target: { value: next } });
      assert.deepEqual(changes.pop(), [field, next]);
    }
  }
});

test('a speed pricing error appears once in the affected tier and is associated with that specific input', t => {
  const view = loadHookModule(new URL('./CodexLongContextRateInputs.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  });
  t.after(view.unmount);
  for (const speed of ['fast', 'ultrafast']) {
    const tree = view.render(() => view.exports.CodexLongContextRateInputs({
      draft: { modelId: 'vendor/model' }, invalidField: speed + 'LongOutput',
    }));
    const alerts = nodes(tree).filter(n => n.props.role === 'alert');
    assert.equal(alerts.length, 1);
    const invalid = nodes(tree).filter(n => n.props['aria-invalid']);
    assert.equal(invalid.length, 1);
    assert.equal(invalid[0].props['aria-describedby'], alerts[0].props.id);
    const target = nodes(tree).find(n => n.type === 'fieldset' && nodes(n).includes(alerts[0]));
    assert.equal(nodes(target).find(n => n.type === 'legend').props.children, 'codex.speed.' + speed);
    assert.ok(nodes(target).includes(invalid[0]));
  }
});
