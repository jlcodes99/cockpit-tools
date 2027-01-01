import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Activity, ArrowRight, ChevronDown, Image, ArrowUpRight, Check } from 'lucide-react';
import type { CodexApiServiceViewProps } from '../../../pages/CodexApiServiceView';
import { codexApiKeyInspectionCardId } from '../../../hooks/useCodexApiKeyInspection';
import { CodexUsageTrend, type UsageTrendMetric } from '../../codex/CodexUsageTrend';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';
import { WorkspaceSearch } from '../WorkspaceSearch';
import { workspaceQuery } from '../workspaceNavigation';
import './service.css';

type Report = Pick<CodexApiServiceViewProps, 'selectedStatsWindow' | 'openRequestOutcome' | 'selectedStatsRangeTitle'
  | 'summaryCards' | 'statsRangeError' | 'setStatsLogTab' | 'setActiveTab' | 'formatRequestResultDetail'>;

const metricKeys = { requests: 'requestCount', tokens: 'totalTokens', cost: 'estimatedCostUsd' } as const;

function OutcomeLinks({ page }: { page: Report }) {
  const { t, i18n } = useTranslation();
  const totals = page.selectedStatsWindow?.totals;
  if (!totals) return null;
  const format = new Intl.NumberFormat(i18n.resolvedLanguage || i18n.language);
  const rate = totals.requestCount ? new Intl.NumberFormat(i18n.resolvedLanguage || i18n.language, {
    style: 'percent', maximumFractionDigits: 1,
  }).format(totals.successCount / totals.requestCount) : '—';
  return (
    <div className="workspace-outcomes">
      <strong>{t('codex.localAccess.stats.successRateLabel')} {rate}</strong>
      <button type="button" className="workspace-plain-btn" onClick={() => page.openRequestOutcome('success')}>
        {t('codex.localAccess.requestLogSuccess')} {format.format(totals.successCount)} <ArrowUpRight size={13} />
      </button>
      <button type="button" className="workspace-plain-btn" data-alert={totals.failureCount > 0}
        title={page.formatRequestResultDetail(totals)} onClick={() => page.openRequestOutcome('failed')}>
        {t('workspaceUi.unsuccessful')} {format.format(totals.failureCount)} <ArrowUpRight size={13} />
      </button>
    </div>
  );
}

export function ServiceBrief({ page }: { page: Report }) {
  const { t } = useTranslation();
  const requests = page.summaryCards.find(item => item.key === 'requests');
  return (
    <section className="workspace-service-brief">
      <button type="button" className="workspace-plain-btn" onClick={() => {
        page.setStatsLogTab('usage');
        page.setActiveTab('logs');
      }}>
        <Activity size={17} /><span>{page.selectedStatsRangeTitle}</span>
        <strong>{requests?.label} {page.selectedStatsWindow ? requests?.value : '—'}</strong>
        <ArrowRight size={15} />
      </button>
      {page.selectedStatsWindow ? <OutcomeLinks page={page} /> :
        <span role="status">{page.statsRangeError ? t('common.unknown') : t('common.loading')}</span>}
    </section>
  );
}

export function ServiceUsage({ page }: { page: Report }) {
  const { t } = useTranslation();
  const [key, setKey] = useState<keyof typeof metricKeys>('tokens');
  const { selectedStatsWindow: data, summaryCards } = page;
  if (!data) return page.statsRangeError ? null : <div className="workspace-api-empty" role="status">{t('common.loading')}</div>;
  const focused = summaryCards.find(item => item.key === key);
  const metric: UsageTrendMetric = metricKeys[key];
  return (
    <section className="workspace-service-usage">
      <div className="workspace-service-metrics" role="group" aria-label={t('codex.apiService.usage.title')}>
        {(['requests', 'tokens', 'cost'] as const).map(item => {
          const card = summaryCards.find(value => value.key === item);
          return card && <button type="button" className="workspace-plain-btn" key={item}
            aria-pressed={key === item} onClick={() => setKey(item)} title={card.detail}>
            <span>{card.label}</span><strong>{card.value}</strong>
          </button>;
        })}
        {summaryCards.filter(card => card.key === 'latency').map(card =>
          <div key={card.key}><span>{card.label}</span><strong>{data.totals.successCount ? card.value : '—'}</strong></div>)}
      </div>
      <div className="workspace-service-result">
        <OutcomeLinks page={page} />
        <button type="button" className="workspace-plain-btn" onClick={() => page.openRequestOutcome('all')}>
          {t('codex.localAccess.requestLogTitle')} <ArrowRight size={14} />
        </button>
      </div>
      <CodexUsageTrend key={key} statsWindow={data} selectedMetric={metric} title={focused?.label} />
      <div className="workspace-service-footnotes">
        <span>{page.formatRequestResultDetail(data.totals)}</span>
        {summaryCards.filter(card => card.key === 'tokens' || card.key === 'cost').map(card => <span key={card.key}>{card.detail}</span>)}
      </div>
      <details className="workspace-service-extra">
        <summary><ChevronDown size={15} />{t('codex.localAccess.stats.images')} · {t('codex.apiService.logs.inputTextCharacters')}</summary>
        {summaryCards.filter(card => card.key === 'images' || card.key === 'inputText').map(card =>
          <div key={card.key}><span>{card.label}</span><strong>{card.value}</strong><span>{card.detail}</span></div>)}
      </details>
    </section>
  );
}

export function ModelList({ ids, selected, select }: { ids: string[]; selected: string; select: (id: string) => void }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState('');
  const matches = workspaceQuery(query);
  const visible = ids.filter(id => matches([id]));
  return <>
    <div className="workspace-model-selector">
      <WorkspaceSearch label={t('codex.apiService.logs.modelPlaceholder')} value={query} onChange={setQuery} />
      {selected && <span className="workspace-truncate" title={selected}>{selected}</span>}
    </div>
    <div className="codex-api-service-model-list">
      {visible.map(id => <button key={id} type="button" aria-pressed={selected === id}
        className={selected === id ? 'active' : ''} title={id} onClick={() => select(id)}>
        <span className="workspace-truncate">{id}</span>
        {id === 'gpt-image-2' && <Image size={14} />}{selected === id && <Check size={14} />}
      </button>)}
      {!visible.length && <span className="workspace-api-empty">{t('workspaceUi.noMatches')}</span>}
    </div>
  </>;
}

// Keep policy editors mounted so validation, inspection links and unsaved drafts retain their target.
export function KeyIndex({ items }: { items: { id: string; label: string }[] }) {
  const { t } = useTranslation();
  if (items.length < 2) return null;
  const label = t('codex.localAccess.apiKeyLabel');
  return <div className="workspace-key-index">
    <SingleSelectDropdown value="" options={items.map((item, i) => ({
      value: item.id, label: item.label || t('codex.localAccess.apiKeyDefaultLabel', { index: i + 1 }),
    }))} placeholder={t('workspaceUi.jump') + ' · ' + label} ariaLabel={label}
      search={{ label, emptyLabel: t('workspaceUi.noMatches') }} onChange={id => {
        const card = document.getElementById(codexApiKeyInspectionCardId(id));
        if (!card) return;
        // The dropdown restores focus to its trigger after onChange, which can scroll back up.
        requestAnimationFrame(() => {
          if (!card.isConnected) return;
          card.focus({ preventScroll: true });
          card.scrollIntoView({ block: 'start', inline: 'nearest' });
        });
      }} />
  </div>;
}
