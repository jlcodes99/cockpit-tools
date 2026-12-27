import { useEffect, useRef, useState } from 'react';
import { ChevronDown, ChevronUp, Search, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { PlatformId } from '../types/platform';
import { getPlatformLabel } from '../utils/platformLabel';
import './PlatformSettingsFind.css';

// Search visible setting names and help text, never input values, account rows,
// or the other platform panels retained for unsaved edits.
const labels = [
  '.row-title', '.row-desc', '.qs-section-header', '.qs-row-label', '.qs-hint',
  '.platform-launch-path > label', '.codex-proxy-direct-hosts > label', '.platform-proxy-hint', '.platform-proxy-field > span', '.codex-api-setting-title',
  '.codex-request-diagnostics-hint', '.codex-refresh-scope-description', 'h3', 'h4', 'strong', '[data-settings-label]',
].join(',');
const rows = '.settings-row, .qs-row, .platform-launch-path, .codex-api-setting, .codex-proxy-direct-hosts, .codex-repair-row, .qs-refresh-row';

function matchesIn(body: HTMLElement, term: string) {
  const hits = new Set<HTMLElement>();
  for (const label of body.querySelectorAll<HTMLElement>(labels)) {
    if (!label.textContent?.toLocaleLowerCase().includes(term) || !label.getClientRects().length) continue;
    if (label.closest('.refresh-settings-list, .settings-account-scope-list, [hidden]')) continue;
    const preceding = label.previousElementSibling;
    if (label.matches('.qs-hint') && preceding instanceof HTMLElement && preceding.matches('.qs-row')) {
      hits.add(preceding);
    } else {
      hits.add(label.closest<HTMLElement>(rows) ?? label);
    }
  }
  return [...hits];
}

export function PlatformSettingsFind({ platform }: { platform: PlatformId }) {
  const { t } = useTranslation();
  const field = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const term = query.trim().toLocaleLowerCase();
  const [result, setResult] = useState({ current: 0, count: 0 });
  const advance = useRef<(delta: number) => void>(() => {});
  const prompt = t('settings.findInPlatform', { platform: getPlatformLabel(platform, t) });

  useEffect(() => {
    const modal = field.current?.closest<HTMLElement>('.qs-modal');
    if (!modal) return;
    const focusFind = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey ||
        !(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 'f') return;
      if (event.target instanceof Element && event.target.closest('[aria-modal="true"]') !== modal) return;
      event.preventDefault();
      field.current?.focus();
      field.current?.select();
    };
    modal.addEventListener('keydown', focusFind);
    return () => modal.removeEventListener('keydown', focusFind);
  }, []);

  useEffect(() => {
    const root = field.current?.closest('.qs-modal, .settings-content');
    if (!term || !root) return;
    let selected: HTMLElement | undefined;
    function find(delta = 0) {
      const body = root?.querySelector<HTMLElement>('.qs-body, .settings-platform-sections');
      const hits = body ? matchesIn(body, term) : [];
      const last = selected ? hits.indexOf(selected) : -1;
      const index = last < 0 || !hits.length ? 0 : (last + delta + hits.length) % hits.length;
      if (selected !== hits[index]) {
        selected?.removeAttribute('data-settings-match');
        selected = hits[index];
        selected?.setAttribute('data-settings-match', '');
        selected?.scrollIntoView({ block: 'center', inline: 'nearest' });
      }
      setResult({ current: index + 1, count: hits.length });
    }
    find();
    advance.current = find;
    // Wait for sections that load independently, including the first config read.
    const observer = new MutationObserver(records => {
      if (records.some(event => !(event.target instanceof Element ? event.target : event.target.parentElement)
        ?.closest('.settings-field-find'))) find();
    });
    observer.observe(root, { childList: true, subtree: true, characterData: true });
    return () => {
      observer.disconnect();
      selected?.removeAttribute('data-settings-match');
    };
  }, [term, platform]);

  function clear() {
    setQuery('');
    field.current?.focus();
  }

  return (
    <div className="settings-field-find" role="search" aria-label={prompt}>
      <Search size={15} aria-hidden />
      <input type="search" ref={field} placeholder={prompt} aria-label={prompt} title={prompt} autoComplete="off"
        value={query} onChange={e => setQuery(e.target.value)}
        onKeyDown={e => {
          if (e.key !== 'Enter' || !term || e.nativeEvent.isComposing) return;
          e.preventDefault();
          advance.current(e.shiftKey ? -1 : 1);
        }} />
      {term && (
        <>
          <output aria-live="polite" dir="ltr" aria-label={result.count ? undefined : t('workspaceUi.noMatches')}
            title={result.count ? undefined : t('workspaceUi.noMatches')}>
            {result.count ? `${result.current}/${result.count}` : '0/0'}
          </output>
          <button type="button" className="workspace-icon-btn" title={t('settings.previousMatch')}
            aria-label={t('settings.previousMatch')} disabled={result.count < 2} onClick={() => advance.current(-1)}>
            <ChevronUp size={15} />
          </button>
          <button type="button" className="workspace-icon-btn" title={t('settings.nextMatch')}
            aria-label={t('settings.nextMatch')} disabled={result.count < 2} onClick={() => advance.current(1)}>
            <ChevronDown size={15} />
          </button>
        </>
      )}
      {query && <button type="button" className="workspace-icon-btn" title={t('common.clear')}
        aria-label={t('common.clear')} onClick={clear}><X size={14} /></button>}
    </div>
  );
}
