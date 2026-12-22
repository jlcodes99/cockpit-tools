import { useTranslation } from 'react-i18next';
import { ChevronUp, ChevronDown, Plus, X } from 'lucide-react';
import { getCodexPlanDisplayName } from '../../types/codex';

const rules = ['plan', 'expiry', 'remaining'] as const;
type Criterion = typeof rules[number];
export type CodexSwitchOrder = { rules: Criterion[]; plans: string[] };
export const defaultOrder: CodexSwitchOrder = { rules: [], plans: [] };
const plans = ['pro', 'plus', 'team', 'business', 'enterprise', 'edu', 'go', 'free'];
const key = 'codex.switchOrder.';

function OrderedRows<T extends string>({ values, label, onChange, removable }: {
  values: T[];
  label: (value: T) => string;
  onChange: (values: T[]) => void;
  removable?: boolean;
}) {
  const { t } = useTranslation();
  return <ol className="codex-switch-list">{values.map((value, index) => {
    const name = label(value);
    const move = (delta: number) => {
      const next = [...values];
      next.splice(index, 1);
      next.splice(index + delta, 0, value);
      onChange(next);
    };
    return <li key={value}>
      <span title={name}>{index + 1}. {name}</span>
      <button type="button" className="btn btn-secondary icon-only" disabled={index === 0}
        aria-label={t('common.shared.sort.moveUp') + ' ' + name} onClick={() => move(-1)}><ChevronUp size={14}/></button>
      <button type="button" className="btn btn-secondary icon-only" disabled={index === values.length - 1}
        aria-label={t('common.shared.sort.moveDown') + ' ' + name} onClick={() => move(1)}><ChevronDown size={14}/></button>
      {removable && <button type="button" className="btn btn-secondary icon-only"
        aria-label={t('common.delete') + ' ' + name} onClick={() => onChange(values.filter(v => v !== value))}><X size={14}/></button>}
    </li>;
  })}</ol>;
}

export function CodexSwitchRules({ value = defaultOrder, onChange }: {
  value?: CodexSwitchOrder;
  onChange: (next: CodexSwitchOrder) => void;
}) {
  const { t } = useTranslation();
  const label = (rule: Criterion) => rule === 'remaining' ? t('common.remainingQuota') : t(key + rule);
  const orderedPlans = [...new Set([...value.plans, ...plans])];
  const changeRules = (next: Criterion[]) => onChange({
    rules: next, plans: next.includes('plan') ? orderedPlans : value.plans,
  });
  return <details className="codex-switch-rules">
    <summary>{t(key + 'title')} · {value.rules.length ? value.rules.map(label).join(' → ') : t(key + 'default')}</summary>
    <p>{t(key + 'hint')}</p>
    <OrderedRows values={value.rules} label={label} onChange={changeRules} removable />
    <div className="codex-switch-buttons">
      {rules.filter(rule => !value.rules.includes(rule)).map(rule =>
        <button type="button" className="btn btn-secondary btn-sm" key={rule}
          onClick={() => changeRules([...value.rules, rule])}><Plus size={13}/>{label(rule)}</button>)}
      {value.rules.length > 0 && <button type="button" className="btn btn-secondary btn-sm"
        onClick={() => onChange(defaultOrder)}>{t('codex.modelInstructions.useDefault')}</button>}
    </div>
    {value.rules.includes('plan') && <details className="codex-switch-plans">
      <summary>{t(key + 'plan')} · {orderedPlans.slice(0, 3).map(getCodexPlanDisplayName).join(' → ')} …</summary>
      <OrderedRows values={orderedPlans} label={getCodexPlanDisplayName} onChange={next => onChange({ ...value, plans: next })}/>
    </details>}
  </details>;
}
