import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import type { ModelPricingDraft, ModelPricingDraftField } from '../../utils/codexModelPricingDraft';

const rates = [
  ['Input', 'codex.apiService.models.pricingInput'],
  ['CachedInput', 'codex.apiService.models.pricingCache'],
  ['Output', 'codex.apiService.models.pricingOutput'],
] as const;

export function CodexLongContextRateInputs({ draft, onChange, invalidField }: {
  invalidField?: ModelPricingDraftField;
  draft: ModelPricingDraft;
  onChange: (field: ModelPricingDraftField, value: string) => void;
}) {
  const { t } = useTranslation();
  const hintId = useId();
  const errorId = useId();
  const title = t('codex.apiService.models.pricingLongSpeed');
  const automatic = t('codex.contextOverride.automatic');
  return (
    <div className="codex-long-context-rates">
      <div id={hintId} className="codex-long-context-hint">
        <strong>{title}</strong>
        <span>{t('codex.apiService.models.pricingLongSpeedHint')}</span>
      </div>
      <div className="codex-long-context-groups">
        {(['fast', 'ultrafast'] as const).map((speed) => {
          const tier = t(`codex.speed.${speed}`);
          return (
            <fieldset key={speed} aria-describedby={hintId}>
              <legend>{tier}</legend>
              {rates.map(([rate, key]) => {
                const field = `${speed}Long${rate}` as const;
                const label = t(key);
                return (
                  <label key={field}>
                    <span title={label}>{label}</span>
                    <input
                      type="text"
                      inputMode="decimal"
                      aria-invalid={field === invalidField || undefined}
                      aria-describedby={field === invalidField ? errorId : undefined}
                      placeholder={automatic}
                      value={draft[field] ?? ''}
                      aria-label={`${tier} · ${label} · ${draft.modelId}`}
                      onChange={(event) => onChange(field, event.target.value)}
                    />
                  </label>
                );
              })}
              {invalidField?.startsWith(`${speed}Long`) && (
                <p id={errorId} role="alert" className="codex-rate-invalid">{t('codex.apiService.models.pricingInvalid')}</p>
              )}
            </fieldset>
          );
        })}
      </div>
    </div>
  );
}
