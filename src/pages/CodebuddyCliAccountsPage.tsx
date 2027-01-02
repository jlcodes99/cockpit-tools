import { useCallback, useState } from 'react';
import { AlertCircle, Check, Eye, EyeOff, KeyRound, LayoutGrid, List, LoaderCircle, Play, Plus, RefreshCw, RotateCw, Search, Tag, TerminalSquare, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { AccountTagFilterDropdown } from '../components/AccountTagFilterDropdown';
import { AccountOverviewToolbar } from '../components/AccountOverviewToolbar';
import { AccountSelectionToolbar } from '../components/AccountSelectionToolbar';
import { CodebuddyCliCredits } from '../components/codebuddy/CodebuddyCliCredits';
import { CodebuddyCliLauncher } from '../components/codebuddy/CodebuddyCliLauncher';
import { AccountRecycleBinButton, AccountRecycleBinModal } from '../components/AccountRecycleBinModal';
import { QuickSettingsPopover } from '../components/QuickSettingsPopover';
import { TagEditModal } from '../components/TagEditModal';
import { CliAccountNotice, CliConfirm, CliCreditDetails, CliIdentity } from '../components/codebuddy/CodebuddyCliManagement';
import { CodebuddyCliInstances } from '../components/codebuddy/CodebuddyCliInstances';
import { CodebuddyCliSessions } from '../components/codebuddy/CodebuddyCliSessions';
import { usePlatformAccountGroups } from '../hooks/usePlatformAccountGroups';
import { AccountCard, AccountCardMeta } from '../components/platform/AccountAppearance';
import { PlatformOverviewTabsHeader } from '../components/platform/PlatformOverviewTabsHeader';
import { QuickActions } from '../components/quick-actions/QuickActions';
import { CardCommands } from '../components/workspace/features/CardCommands';
import { useAccountsOverviewFilterState } from '../hooks/useAccountsOverviewFilterState';
import { useCodebuddyCliOverview } from '../hooks/useCodebuddyCliAccounts';
import { getPlatformPlanBadge } from '../presentation/platformPlanBadge';
import { cliLoginError, useCodebuddyCliLoginStore, type CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import { readAccountsOverviewFilterField, readAccountsOverviewFilterPersistenceEnabled } from '../utils/accountsOverviewFilterPersistence';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue, persistPrivacyModeEnabled } from '../utils/privacy';
import './CodebuddyCliAccountsPage.css';

export function CodebuddyCliAccountsPage({ onOpenT3 }: { onOpenT3: (id: string) => void }) {
  const { t, i18n } = useTranslation();
  const { loaded, loading, pending, error: authError, readError, success, load, reload, signIn, cancel, recycle, updateAccountTags } = useCodebuddyCliLoginStore();
  const { accounts, refreshCredits, refreshMany, batch } = useCodebuddyCliOverview();
  const [active, setActive] = useState<'overview' | 'sessions' | 'instances'>('overview');
  const [bin, setBin] = useState(false);
  const [labels, setLabels] = useState<string>();
  const [usage, setUsage] = useState<string>();
  const [remove, setRemove] = useState<CodebuddyCliLogin[]>();
  const [privacy, setPrivacy] = useState(isPrivacyModeEnabledByDefault);
  const [view, setView] = useAccountsOverviewFilterState<'grid' | 'list'>('codebuddy_cli', 'v2_view_mode', () =>
    readAccountsOverviewFilterPersistenceEnabled('codebuddy_cli')
      && readAccountsOverviewFilterField<string>('codebuddy_cli', 'v2_view_mode', 'grid') === 'list' ? 'list' : 'grid');
  const [query, setQuery] = useState('');
  const [tags, setTags] = useState<string[]>([]);
  const [selected, setSelected] = useState(new Set<string>());
  const [launch, setLaunch] = useState<string>();
  const table = view === 'list';
  const mask = useCallback((text: string) => maskSensitiveValue(text, privacy), [privacy]);
  const privacyLabel = t(privacy ? 'privacy.showSensitive' : 'privacy.hideSensitive');
  const error = readError ?? authError;
  const target = accounts.find(row => row.id === launch);
  const editing = accounts.find(row => row.id === labels);
  const details = accounts.find(row => row.id === usage);
  const grouping = usePlatformAccountGroups('codebuddy_cli', () => setSelected(new Set()));
  const keyword = query.trim().toLocaleLowerCase();
  const availableTags = Array.from(new Set(accounts.flatMap(row => row.tags ?? [])));
  const selectedTags = tags.filter(tag => availableTags.includes(tag));
  const visible = grouping.filterAccountsByGroup(accounts).filter(row =>
    (!selectedTags.length || row.tags?.some(tag => selectedTags.includes(tag))) &&
    [row.name, row.notes, ...(row.tags ?? [])].some(text => text?.toLocaleLowerCase().includes(keyword)));
  const mutationError = (cause: unknown) => new Error(t(cliLoginError(cause, 'common.shared.oauth.accountSaveFailed')));
  const binButton = <AccountRecycleBinButton onOpen={() => setBin(true)} />;
  const checked = accounts.filter(row => selected.has(row.id));
  const all = visible.length > 0 && visible.every(row => selected.has(row.id));
  const locale = i18n.resolvedLanguage || i18n.language;
  const time = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });

  const toggle = (rows: CodebuddyCliLogin[], remove: boolean) => setSelected(previous => {
    const next = new Set(previous);
    for (const { id } of rows) {
      if (remove) next.delete(id);
      else next.add(id);
    }
    return next;
  });

  function renderAccount(account: CodebuddyCliLogin) {
    const { id, credits, needsLogin, signedInAt } = account;
    const name = mask(account.name);
    const plan = getPlatformPlanBadge('codebuddy_cli', account, t);
    const badge = <span className={'tier-badge ' + plan.className} title={plan.title ?? plan.label}>{plan.label}</span>;
    const check = <input type="checkbox" aria-label={name} checked={selected.has(id)}
      onChange={() => toggle([account], selected.has(id))} />;
    const lastLogin = signedInAt ? t('codebuddyCliLogin.signedInAt', { time: time.format(signedInAt) }) : '';
    const lastRefresh = credits.updatedAt ? t('common.shared.quota.lastSuccessfulQuery', { time: time.format(credits.updatedAt) }) : '';
    const busy = credits.refreshing || credits.queued;
    const info = needsLogin ? (
      <span className="cb-cli-alert">{t('common.shared.oauth.reauthorizationRequired')}</span>
    ) : success === id ? (
      <span className="cb-cli-ok" role="status"><Check size={13} />{t('common.shared.loginSuccess')}</span>
    ) : lastLogin ? <span className="cb-cli-time" title={lastLogin}>{lastLogin}</span> : null;
    const meta = (account.tags?.length || account.notes) ? (
      <AccountCardMeta tags={account.tags ?? []} mask={mask}>
        {account.notes && <span className="cb-cli-time" title={mask(account.notes)}>{mask(account.notes)}</span>}
      </AccountCardMeta>
    ) : null;
    const quota = <CodebuddyCliCredits credits={credits} table={table}
      onUsage={needsLogin && credits.remaining == null ? undefined : () => setUsage(id)} />;
    const button = table ? 'action-btn' : 'card-action-btn';
    const commands = (
      <CardCommands platform="codebuddy_cli" card={!table} className={table ? 'action-buttons' : 'card-actions'}
        label={t('instances.actions.start')}>
        <button type="button" data-guide-use={id} className={button + ' success'}
          title={t('instances.actions.start')} aria-label={t('instances.actions.start')}
          aria-haspopup="dialog" onClick={() => setLaunch(id)}>
          <Play size={14} />
        </button>
        <button type="button" data-quick="refresh" className={button} disabled={busy}
          title={t('codex.apiService.workbuddyCli.creditRefresh')} aria-label={t('codex.apiService.workbuddyCli.creditRefresh')}
          onClick={() => void refreshCredits(account)}>
          <RotateCw size={14} className={busy ? 'loading-spinner' : ''} />
        </button>
        <button type="button" data-quick="reauthorize" className={button} disabled={!!pending}
          title={t('common.reauthorize')} aria-label={t('common.reauthorize')} onClick={() => void signIn(id)}>
          <KeyRound size={14} />
        </button>
        <button type="button" data-quick="tags" className={button} title={t('accounts.editTags')}
          aria-label={t('accounts.editTags')} onClick={() => setLabels(id)}><Tag size={14} /></button>
        <button type="button" data-quick="delete" data-quick-menu className={button + ' danger'}
          title={t('common.recycleBin.move')} aria-label={t('common.recycleBin.move')}
          onClick={() => setRemove([account])}><Trash2 size={14} /></button>
      </CardCommands>
    );
    if (table) {
      return (
        <tr key={id} className={selected.has(id) ? 'selected-row' : ''}>
          <td>{check}</td>
          <td>
            <div className="table-email-cell"><span className="table-email" title={name} dir="auto">{name}</span></div>
            {meta}
            {info}
          </td>
          <td>{badge}</td>
          <td><div className="codebuddy-table-usage">{quota}</div></td>
          <td className="sticky-action-cell table-action-cell">{commands}</td>
        </tr>
      );
    }
    return (
      <AccountCard key={id} className={'ghcp-account-card' + (selected.has(id) ? ' selected' : '')}>
        <div className="card-top">
          <div className="card-select">{check}</div>
          <span className="account-email" title={name} dir="auto">{name}</span>
          {badge}
        </div>
        {meta}
        {info}
        <div className="ghcp-quota-section">{quota}</div>
        <div className="card-footer">
          {lastRefresh && <span className="account-last-used cb-cli-time" title={lastRefresh}>{lastRefresh}</span>}
          {commands}
        </div>
      </AccountCard>
    );
  }

  return (
    <div className="ghcp-accounts-page codebuddy-accounts-page cb-cli-page">
      <PlatformOverviewTabsHeader platform="codebuddy_cli" active={active} onTabChange={setActive} />
      {active !== 'overview' && readError && <div className="cb-cli-status cb-cli-failed" role="alert">
        <span>{t(readError)}</span>
        <button type="button" className="btn btn-secondary btn-sm" onClick={() => void load()}>{t('common.retry')}</button>
      </div>}
      {active === 'instances' ? (
        <CodebuddyCliInstances accounts={accounts} mask={mask} onOpenT3={onOpenT3} onAccounts={() => setActive('overview')} />
      ) : active === 'sessions' ? (
        <CodebuddyCliSessions accounts={accounts} mask={mask} loading={!loaded && !readError}
          onAccounts={() => setActive('overview')} />
      ) : <>
      <CliAccountNotice />
      <AccountOverviewToolbar>
        <div className="toolbar-left">
          <div className="search-box">
            <Search size={16} className="search-icon" />
            <input type="text" placeholder={t('common.shared.search')} aria-label={t('common.shared.search')}
              value={query} onChange={event => setQuery(event.target.value)} />
          </div>
          {!!availableTags.length && <AccountTagFilterDropdown availableTags={availableTags}
            selectedTags={selectedTags} formatTag={mask} onClear={() => setTags([])}
            onToggleTag={tag => setTags(selectedTags.includes(tag)
              ? selectedTags.filter(item => item !== tag) : [...selectedTags, tag])} />}
          <div className="view-switcher">
            {(['list', 'grid'] as const).map(mode => (
              <button key={mode} type="button" className={'view-btn' + (view === mode ? ' active' : '')}
                onClick={() => setView(mode)} title={t('common.shared.view.' + mode)}
                aria-label={t('common.shared.view.' + mode)} aria-pressed={view === mode}>
                {mode === 'list' ? <List size={16} /> : <LayoutGrid size={16} />}
              </button>
            ))}
          </div>
        </div>
        <div className="toolbar-right">
          <button type="button" className="btn btn-primary icon-only" disabled={!!pending}
            title={t('common.shared.addAccount')} aria-label={t('common.shared.addAccount')} onClick={() => void signIn()}>
            <Plus size={14} />
          </button>
          <QuickActions variant="toolbar" scope="codebuddy_cli.toolbar">
            <button type="button" data-quick="refresh" className="btn btn-secondary icon-only"
              title={t('common.shared.refreshAll')} aria-label={t('common.shared.refreshAll')}
              disabled={batch || !accounts.length} onClick={() => void refreshMany(accounts)}>
              <RefreshCw size={14} className={batch ? 'loading-spinner' : ''} />
            </button>
            <button type="button" data-quick="privacy" className="btn btn-secondary icon-only"
              aria-label={privacyLabel} title={privacyLabel} onClick={() => {
                persistPrivacyModeEnabled(!privacy);
                setPrivacy(!privacy);
              }}>
              {privacy ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
            <QuickSettingsPopover type="codebuddy_cli" data-quick="settings" data-quick-label={t('nav.settings')} />
          </QuickActions>
        </div>
      </AccountOverviewToolbar>
      {(accounts.length > 0 || grouping.groups.length > 0) ? (
        <AccountSelectionToolbar selectedCount={checked.length} allSelected={all}
          hasSelectedInScope={visible.some(account => selected.has(account.id))}
          disabled={!visible.length} onToggleSelectAll={() => toggle(visible, all)}
          onClearSelection={() => setSelected(new Set())}
          grouping={grouping} accounts={accounts} selectedIds={checked.map(row => row.id)} alwaysActions={binButton}
          actions={<>
            <button type="button" className="btn btn-secondary icon-only" disabled={batch}
              title={t('common.shared.refreshQuota')} aria-label={t('common.shared.refreshQuota')}
              onClick={() => void refreshMany(checked)}><RotateCw size={14} /></button>
            <button type="button" className="btn btn-danger icon-only" title={t('common.recycleBin.move')}
              aria-label={t('common.recycleBin.move')} onClick={() => setRemove(checked)}><Trash2 size={14} /></button>
          </>} />
      ) : <div className="cb-cli-empty-actions">{binButton}</div>}
      {pending && (
        <div className="cb-cli-status" role="status">
          <LoaderCircle className="loading-spinner" size={15} aria-hidden="true" />
          <span>{t('codebuddyCliLogin.waiting')}</span>
          <button type="button" className="btn btn-sm btn-secondary" onClick={() => void cancel()}
            disabled={pending.cancelling}>{t(pending.cancelling ? 'common.cancelling' : 'common.cancel')}</button>
        </div>
      )}
      {error && (
        <div className="cb-cli-status cb-cli-failed" role="alert">
          <AlertCircle size={15} aria-hidden="true" /><span>{t(error)}</span>
          {readError && <button type="button" className="btn btn-secondary btn-sm" disabled={loading}
            onClick={() => void load()}><RefreshCw size={14} />{t('common.retry')}</button>}
        </div>
      )}
      {!loaded && !error && <div className="loading-container" role="status">{t('common.loading')}</div>}
      {loaded && !accounts.length && !error && (
        <div className="empty-state">
          <TerminalSquare size={44} aria-hidden="true" />
          <h3>{t('common.shared.empty.title')}</h3>
          <p>{t('codebuddyCliLogin.description')}</p>
          <p>{t('codebuddyCliLogin.firstUse')}</p>
          <button type="button" className="btn btn-primary" disabled={!!pending}
            onClick={() => void signIn()}><Plus size={16} />{t('common.shared.addAccount')}</button>
        </div>
      )}
      {accounts.length > 0 && (!visible.length ? (
        <div className="empty-state">
          <h3>{t('common.shared.noMatch.title')}</h3><p>{t('common.shared.noMatch.desc')}</p>
        </div>
      ) : table ? (
        <div className="account-table-container">
          <table className="account-table">
            <thead>
              <tr>
                <th><input type="checkbox" aria-label={t('common.selectPage')} checked={all}
                  onChange={() => toggle(visible, all)} /></th>
                <th>{t('common.shared.columns.account')}</th>
                <th>{t('common.shared.columns.plan')}</th>
                <th>{t('common.shared.columns.credits')}</th>
                <th className="sticky-action-header table-action-header">{t('common.shared.columns.actions')}</th>
              </tr>
            </thead>
            <tbody>{visible.map(renderAccount)}</tbody>
          </table>
        </div>
      ) : (
        <div className="grid-view-container">
          <div className="ghcp-accounts-grid">{visible.map(renderAccount)}</div>
        </div>
      ))}
      {target && <CodebuddyCliLauncher key={target.id} account={target} mask={mask}
        onOpenT3={onOpenT3} onClose={() => setLaunch(undefined)} />}
      {editing && <TagEditModal isOpen resetKey={editing.id} initialTags={editing.tags ?? []}
        availableTags={availableTags} initialNotes={editing.notes ?? ''}
        onClose={() => setLabels(undefined)} onSave={async (tags, notes) => {
          try { await updateAccountTags(editing.id, tags, notes); } catch (e) { throw mutationError(e); }
        }} />}
      {details && <CliCreditDetails key={details.id} account={details} mask={mask} onClose={() => setUsage(undefined)} />}
      {remove && <CliConfirm title={t('common.recycleBin.move')} confirm={t('common.recycleBin.move')}
        onClose={() => setRemove(undefined)} onSubmit={async () => {
          try {
            await recycle(remove.map(row => row.id));
            toggle(remove, true);
          } catch (e) { throw mutationError(e); }
        }}>
        <p className="cb-cli-muted">{t('codebuddyCliLogin.recycleHelp')}</p>
        {remove.map(row => <CliIdentity key={row.id} account={row} mask={mask} />)}
      </CliConfirm>}
      {bin && <AccountRecycleBinModal platform="codebuddy_cli" maskAccountText={mask} onClose={() => setBin(false)}
        onRestored={async () => {
          await reload();
          if (useCodebuddyCliLoginStore.getState().readError) throw new Error('readFailed');
        }} />}
      </>}
    </div>
  );
}
