import { useEffect, useId, useRef, useState } from 'react';
import { ChevronRight, RotateCcw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { ModelPricingDraft, ModelPricingDraftField } from '../../utils/codexModelPricingDraft';
import { WorkspaceSearch } from '../workspace/WorkspaceSearch';
import { CodexLongContextRateInputs } from './CodexLongContextRateInputs';
import './CodexModelPriceEditor.css';

const base = ['inputUsdPerMillion', 'cachedInputUsdPerMillion', 'outputUsdPerMillion'] as const;
const labels = ['pricingInput', 'pricingCache', 'pricingOutput'] as const;
const tiers = [
  ['pricingPriority', ['priorityInputUsdPerMillion', 'priorityCachedInputUsdPerMillion', 'priorityOutputUsdPerMillion']],
  ['pricingStandardLong', ['standardLongInputUsdPerMillion', 'standardLongCachedInputUsdPerMillion', 'standardLongOutputUsdPerMillion']],
] as const;
type Issue = { modelId: string; field: ModelPricingDraftField };
type Props = {
  drafts: ModelPricingDraft[];
  issue: Issue | null;
  onUpdate: (modelId: string, field: ModelPricingDraftField, value: string) => void;
  onReset: (modelId: string) => void;
};

export function CodexModelPriceEditor({ drafts, issue, onUpdate, onReset }: Props) {
  const { t } = useTranslation();
  const uid = useId();
  const list = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState('');
  const [expanded, setExpanded] = useState<string | null>(null);
  const models = drafts.filter(d => d.modelId.toLowerCase().includes(query.trim().toLowerCase()));
  const headings = labels.map(label => t(`codex.apiService.models.${label}`));
  const standard = t('codex.apiService.models.pricingStandard');
  const reset = t('codex.apiService.models.pricingReset');

  // Saving validates every draft, including models outside the current search.
  useEffect(() => {
    if (!issue) return;
    setQuery(current => issue.modelId.toLowerCase().includes(current.trim().toLowerCase()) ? current : '');
    if (!base.some(key => key === issue.field)) setExpanded(issue.modelId);
    const frame = requestAnimationFrame(() => {
      const field = list.current?.querySelector<HTMLInputElement>('input[aria-invalid="true"]');
      field?.focus({ preventScroll: true });
      field?.scrollIntoView({ block: 'center', behavior: 'instant' });
    });
    return () => cancelAnimationFrame(frame);
  }, [issue]);

  return (
    <div className="codex-rates">
      <div className="codex-rates-search">
        <WorkspaceSearch label={t('workspaceUi.searchModels')} value={query} onChange={setQuery} />
        <span>{t('codex.apiService.models.pricingModel')} · {models.length} / {drafts.length}</span>
      </div>
      <div className="codex-rates-list" ref={list}>
        <div className="codex-rates-heading" aria-hidden>
          <span>{t('codex.apiService.models.pricingModel')}</span>
          {headings.map((heading, i) => <span key={labels[i]} title={heading}>{heading}</span>)}
          <span>{reset}</span>
        </div>
        {!models.length && <p className="codex-rates-empty" role="status">{t('workspaceUi.noMatches')}</p>}
        {models.map((draft, index) => {
          const { modelId } = draft;
          const open = expanded === modelId;
          const detailsId = uid + '-' + index;
          const invalid = issue?.modelId === modelId ? issue.field : undefined;
          const errorId = detailsId + '-error';
          const error = <p id={errorId} role="alert" className="codex-rate-invalid">{t('codex.apiService.models.pricingInvalid')}</p>;
          const update = (field: ModelPricingDraftField, value: string) => onUpdate(modelId, field, value);
          const source = draft.custom ? 'pricingCustom' : draft.hasPreset ? 'pricingPreset' : 'pricingUnset';
          const priceInputs = (fields: readonly ModelPricingDraftField[], tier: string) => fields.map((field, i) => (
            <label key={field}>
              <span title={headings[i]}>{headings[i]}</span>
              <input type="text" inputMode="decimal" autoComplete="off"
                placeholder={t('codex.apiService.models.pricingOfficialMissing')} value={draft[field] ?? ''}
                aria-label={[tier, headings[i], modelId].join(' · ')} aria-invalid={invalid === field || undefined}
                aria-describedby={invalid === field ? errorId : undefined}
                onChange={event => update(field, event.target.value)} />
            </label>
          ));
          return (
            <section className="codex-rate-model" key={modelId} data-open={open}>
              <div className="codex-rates-row">
                <button type="button" className="workspace-plain-btn codex-rate-disclosure"
                  aria-expanded={open} aria-controls={open ? detailsId : undefined}
                  title={modelId + ' · ' + t(open ? 'common.collapse' : 'common.expand')}
                  onClick={() => setExpanded(open ? null : modelId)}>
                  <ChevronRight size={15} aria-hidden />
                  <span>
                    <strong title={modelId}>{modelId}</strong>
                    <small>{t(`codex.apiService.models.${source}`)}</small>
                  </span>
                </button>
                {priceInputs(base, standard)}
                <button type="button" className="workspace-icon-btn codex-rate-reset"
                  title={reset + ' · ' + modelId} aria-label={reset + ' · ' + modelId} onClick={() => onReset(modelId)}>
                  <RotateCcw size={15} aria-hidden />
                </button>
              </div>
              {invalid && (!open || base.some(field => invalid === field)) && error}
              {open && (
                <div id={detailsId} className="codex-rate-detail">
                  <label className="codex-rate-threshold">
                    <span>{t('codex.apiService.models.pricingLongThreshold')}</span>
                    <input type="text" inputMode="numeric" autoComplete="off" value={draft.longContextThresholdTokens}
                      aria-invalid={invalid === 'longContextThresholdTokens' || undefined}
                      aria-describedby={invalid === 'longContextThresholdTokens' ? errorId : undefined}
                      onChange={event => update('longContextThresholdTokens', event.target.value)} />
                  </label>
                  {invalid === 'longContextThresholdTokens' && error}
                  <div className="codex-rate-tiers">
                    {tiers.map(([name, fields]) => {
                      const tier = t(`codex.apiService.models.${name}`);
                      return (
                        <fieldset key={name}>
                          <legend>{tier}</legend>
                          {priceInputs(fields, tier)}
                          {fields.some(field => invalid === field) && error}
                        </fieldset>
                      );
                    })}
                  </div>
                  <CodexLongContextRateInputs draft={draft} invalidField={invalid} onChange={update} />
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
