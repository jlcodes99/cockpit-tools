import { useTranslation } from 'react-i18next';
import { ChevronUp, ChevronDown, Plus, X } from 'lucide-react';
import { getCodexPlanDisplayName } from '../../types/codex';

const rules = ['plan', 'expiry', 'remaining', 'reset_credit'] as const;
type Criterion = typeof rules[number];
export type CodexResetCreditPreference = 'with_credit_first' | 'without_credit_first';
export type CodexSwitchOrder = {
  rules: Criterion[];
  plans: string[];
  reset_credit_preference?: CodexResetCreditPreference;
};
export const defaultOrder: CodexSwitchOrder = { rules: [], plans: [] };
const plans = ['pro', 'plus', 'team', 'business', 'enterprise', 'edu', 'go', 'free'];
const key = 'codex.switchOrder.';

export function updateCodexSwitchRules(value: CodexSwitchOrder, next: Criterion[]): CodexSwitchOrder {
  const nextOrder: CodexSwitchOrder = {
    rules: next,
    plans: next.includes('plan') ? [...new Set([...value.plans, ...plans])] : value.plans,
  };
  if (next.includes('reset_credit')) {
    nextOrder.reset_credit_preference = value.reset_credit_preference ?? 'with_credit_first';
  }
  return nextOrder;
}

export function setCodexResetCreditPreference(
  value: CodexSwitchOrder,
  preference: CodexResetCreditPreference,
): CodexSwitchOrder {
  return { ...value, reset_credit_preference: preference };
}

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
  const preference = value.reset_credit_preference ?? 'with_credit_first';
  const label = (rule: Criterion) => {
    if (rule === 'remaining') return t('common.remainingQuota');
    if (rule === 'reset_credit') {
      return t(key + (preference === 'with_credit_first' ? 'resetCreditWithFirst' : 'resetCreditWithoutFirst'));
    }
    return t(key + rule);
  };
  const orderedPlans = [...new Set([...value.plans, ...plans])];
  const changeRules = (next: Criterion[]) => onChange(updateCodexSwitchRules(value, next));
  return <details className="codex-switch-rules">
    <summary>{t(key + 'title')} · {value.rules.length ? value.rules.map(label).join(' → ') : t(key + 'default')}</summary>
    <p>{t(key + 'hint')}</p>
    <OrderedRows values={value.rules} label={label} onChange={changeRules} removable />
    {value.rules.includes('reset_credit') && <div className="codex-switch-reset-credit">
      <span>{t(key + 'resetCredit')}</span>
      <div className="codex-switch-preference" role="group" aria-label={t(key + 'resetCredit')}>
        {(['with_credit_first', 'without_credit_first'] as const).map(option =>
          <button type="button" className="btn btn-secondary btn-sm" key={option}
            aria-pressed={preference === option}
            onClick={() => onChange(setCodexResetCreditPreference(value, option))}>
            {t(key + (option === 'with_credit_first' ? 'resetCreditWithFirst' : 'resetCreditWithoutFirst'))}
          </button>)}
      </div>
      <p>{t(key + 'resetCreditHint')}</p>
    </div>}
    <div className="codex-switch-buttons">
      {rules.filter(rule => !value.rules.includes(rule)).map(rule =>
        <button type="button" className="btn btn-secondary btn-sm" key={rule}
          onClick={() => changeRules([...value.rules, rule])}>
          <Plus size={13}/>{rule === 'reset_credit' ? t(key + 'resetCredit') : label(rule)}
        </button>)}
      {value.rules.length > 0 && <button type="button" className="btn btn-secondary btn-sm"
        onClick={() => onChange(defaultOrder)}>{t('codex.modelInstructions.useDefault')}</button>}
    </div>
    {value.rules.includes('plan') && <details className="codex-switch-plans">
      <summary>{t(key + 'plan')} · {orderedPlans.slice(0, 3).map(getCodexPlanDisplayName).join(' → ')} …</summary>
      <OrderedRows values={orderedPlans} label={getCodexPlanDisplayName} onChange={next => onChange({ ...value, plans: next })}/>
    </details>}
  </details>;
}
