import { useTranslation } from 'react-i18next';
import type { ModelPricingDraft, ModelPricingDraftField } from '../../utils/codexModelPricingDraft';

const rates = [
  ['Input', 'codex.apiService.models.pricingInput'],
  ['CachedInput', 'codex.apiService.models.pricingCache'],
  ['Output', 'codex.apiService.models.pricingOutput'],
] as const;

export function CodexLongContextRateInputs({ draft, onChange }: {
  draft: ModelPricingDraft;
  onChange: (field: ModelPricingDraftField, value: string) => void;
}) {
  const { t } = useTranslation();
  return <details className="codex-long-context-rates">
    <summary>{t('codex.apiService.models.pricingLongSpeed')}</summary>
    <p>{t('codex.apiService.models.pricingLongSpeedHint')}</p>
    {(['fast', 'ultrafast'] as const).map((speed) => {
      const tier = t(`codex.speed.${speed}`);
      return <fieldset key={speed}>
        <legend>{tier}</legend>
        {rates.map(([rate, key]) => {
          const field = `${speed}Long${rate}` as const;
          return <label key={field}>
            <span>{t(key)}</span>
            <input type="text" inputMode="decimal" value={draft[field] ?? ''}
              aria-label={`${tier} · ${t(key)}`} onChange={(event) => onChange(field, event.target.value)} />
          </label>;
        })}
      </fieldset>;
    })}
  </details>;
}
