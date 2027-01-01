import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertCircle, BookOpen, PanelsTopLeft, Pin, PinOff, X } from 'lucide-react';
import {
  saveDurableUiSetting, WORKSPACE_ACCOUNT_SORT_KEY, WORKSPACE_PINS_KEY, WORKSPACE_COLLAPSE_KEY,
} from '../../utils/durableUiSettings';
import { useSideNavEntries } from '../layout/useSideNavEntries';
import { isAccountPlatform, type PlatformId } from '../../types/platform';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';
import { recordWorkspaceVisit, type VisitScope } from './workspaceVisits';
import { toggleWorkspacePin, type WorkspaceDestinationId } from './workspaceNavigation';
import type { WorkspaceFilter } from './workspaceAccountModel';

export type WorkspaceView = 'home' | 'accounts' | 'platforms' | 'tools';
type Preference = typeof WORKSPACE_ACCOUNT_SORT_KEY | typeof WORKSPACE_PINS_KEY | typeof WORKSPACE_COLLAPSE_KEY;
type LinkOwner = PlatformId | 'settings';
export type WorkspaceSearchRequest = { text: string } & Partial<Omit<WorkspaceSelection, 'query'>>;

export interface WorkspaceSelection {
  query: string;
  filter: WorkspaceFilter;
  reference: string | null;
  selectedKey: string | null;
}

interface WorkspaceState {
  pageLinks: RefObject<Map<LinkOwner, WorkspaceLink[]>>;
  requestedLink: RefObject<{ owner: LinkOwner; key: string } | null>;
  openPageLink: (owner: LinkOwner, key: string) => void;
  visit: (id: string) => void;
  scope: VisitScope;
  guideRequested: boolean;
  requestGuide: (open: boolean) => void;
  focusPlatform: WorkspaceDestinationId | '';
  setFocusPlatform: (platform: WorkspaceDestinationId | '') => void;
  view: WorkspaceView;
  platform: PlatformId | '';
  selection: RefObject<WorkspaceSelection | null>;
  showAccounts: (platform: PlatformId | '', text?: string, options?: Omit<WorkspaceSearchRequest, 'text'>) => void;
  searchRequest: WorkspaceSearchRequest | null;
  requestSearch: (request: WorkspaceSearchRequest | null) => void;
  setPlatform: (platform: PlatformId | '') => void;
  setView: (view: WorkspaceView) => void;
  save: (key: Preference, value: string) => void;
  failed: Preference | null;
  dismiss: () => void;
}

const WorkspaceContext = createContext<WorkspaceState | null>(null);

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const pageLinks = useRef(new Map<LinkOwner, WorkspaceLink[]>());
  const requestedLink = useRef<{ owner: LinkOwner; key: string } | null>(null);
  const [guideRequested, requestGuide] = useState(false);
  const [focusPlatform, setFocusPlatform] = useState<WorkspaceDestinationId | ''>('');
  const [view, setView] = useState<WorkspaceView>('home');
  const [platform, setPlatform] = useState<PlatformId | ''>('');
  const [searchRequest, requestSearch] = useState<WorkspaceSearchRequest | null>(null);
  const selection = useRef<WorkspaceSelection | null>(null);
  const remote = useRemoteEnvironmentStore(state => state.activeEnvironmentId !== LOCAL_ENVIRONMENT_ID);
  const scope: VisitScope = remote ? 'remote' : 'local';
  const visit = useCallback((id: string) => recordWorkspaceVisit(scope, id), [scope]);
  useEffect(() => {
    if (!remote) return;
    selection.current = null;
    requestedLink.current = null;
    requestSearch(null);
    requestGuide(false);
    setPlatform('');
    setFocusPlatform('');
    setView('home');
  }, [remote]);
  const showAccounts = useCallback((source: PlatformId | '', text = '', options?: Omit<WorkspaceSearchRequest, 'text'>) => {
    setPlatform(source);
    setView('accounts');
    requestSearch({ text, ...options });
  }, []);
  const openPageLink = useCallback((owner: LinkOwner, key: string) => {
    const links = pageLinks.current.get(owner);
    requestedLink.current = links ? null : { owner, key };
    links?.find(link => link.key === key)?.open();
  }, []);
  const [failed, setFailed] = useState<Preference | null>(null);
  const latest = useRef(new Map<Preference, number>());
  // The preference queue owns optimistic display and rollback. An earlier
  // rejection must not replace the outcome of a more recent toggle.
  const save = useCallback((key: Preference, value: string) => {
    const sequence = (latest.current.get(key) ?? 0) + 1;
    latest.current.set(key, sequence);
    setFailed(previous => previous === key ? null : previous);
    void saveDurableUiSetting(key, value, true).catch(error => {
      console.warn('[Workspace]', key, error);
      if (latest.current.get(key) === sequence) setFailed(key);
    });
  }, []);
  return (
    <WorkspaceContext.Provider value={{ pageLinks, requestedLink, openPageLink, visit, scope, guideRequested, requestGuide,
      focusPlatform, setFocusPlatform, view, setView, platform, setPlatform,
      selection, showAccounts, searchRequest, requestSearch, save, failed, dismiss: () => setFailed(null) }}>
      {children}
    </WorkspaceContext.Provider>
  );
}

export function useWorkspaceVisit() {
  return useContext(WorkspaceContext)?.visit;
}

export function useWorkspace() {
  const workspace = useContext(WorkspaceContext);
  if (!workspace) throw new Error('Missing WorkspaceProvider');
  return workspace;
}

export function WorkspacePreferenceNotice() {
  const { t } = useTranslation();
  const { failed, dismiss } = useWorkspace();
  const notice = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (failed) notice.current?.scrollIntoView({ block: 'nearest' });
  }, [failed]);
  if (!failed) return null;
  return (
    <div ref={notice} className="workspace-save-notice" role="alert">
      <AlertCircle size={16} />
      <span>{t('workspaceUi.saveFailed')}</span>
      <button type="button" className="btn btn-secondary icon-only" onClick={dismiss}
        aria-label={t('common.close')} title={t('common.close')}><X size={15} /></button>
    </div>
  );
}

export function WorkspaceGuideSetting() {
  const { t } = useTranslation();
  const { requestGuide } = useWorkspace();
  return (
    <button type="button" className="workspace-plain-btn workspace-guide-replay"
      title={t('workspaceUi.replay')} aria-label={t('workspaceUi.replay')}
      data-workspace-field="workspaceUi.replay" onClick={() => requestGuide(true)}>
      <BookOpen size={16} /><span className="workspace-truncate">{t('workspaceUi.replay')}</span>
    </button>
  );
}

export function useWorkspacePins(pins: string[]) {
  const { save } = useWorkspace();
  const pinKey = WORKSPACE_PINS_KEY;
  const togglePin = (id: PlatformId) => save(pinKey, JSON.stringify(toggleWorkspacePin(pins, id)));
  return { pinKey, togglePin } as const;
}

export interface WorkspaceLink {
  key: string;
  label: string;
  icon: ReactNode;
  active: boolean;
  searchOnly?: boolean;
  open: () => void;
}

// A mounted but hidden platform (e.g. Codex) must not supply commands to another page.
export function useWorkspacePageLinks(page: PlatformId | 'settings', links?: WorkspaceLink[]) {
  const { pageLinks, requestedLink } = useWorkspace();
  useLayoutEffect(() => {
    if (!links?.length) return;
    const owner = pageLinks.current;
    owner.set(page, links);
    return () => {
      if (owner.get(page) === links) owner.delete(page);
    };
  }, [pageLinks, links, page]);
  useEffect(() => {
    const target = requestedLink.current;
    if (!links?.length || target?.owner !== page) return;
    // Apply a cold jump after the page's initial route effect (e.g. Claude
    // desktop/CLI), using only the currently mounted registration.
    queueMicrotask(() => {
      if (requestedLink.current !== target || pageLinks.current.get(page) !== links) return;
      requestedLink.current = null;
      links.find(link => link.key === target.key)?.open();
    });
  }, [pageLinks, requestedLink, links, page]);
}

export function WorkspacePlatformTools({ platform, pages }: { platform: PlatformId; pages?: WorkspaceLink[] }) {
  const { t } = useTranslation();
  const { showAccounts } = useWorkspace();
  useWorkspacePageLinks(platform, pages);
  const { pins } = useSideNavEntries();
  const { togglePin } = useWorkspacePins(pins);
  const remote = useRemoteEnvironmentStore(state => state.activeEnvironmentId !== LOCAL_ENVIRONMENT_ID);
  if (remote) return null;
  const pinned = pins.includes(platform);
  const label = t(pinned ? 'workspaceUi.unpin' : 'workspaceUi.pin');
  const accounts = isAccountPlatform(platform);
  return (
    <>
      {accounts && (
        <button type="button" className="workspace-icon-btn" title={t('workspaceUi.inWorkspace')}
          aria-label={t('workspaceUi.inWorkspace')} onClick={() => {
            showAccounts(platform);
            window.dispatchEvent(new CustomEvent('app-request-navigate', { detail: 'dashboard' }));
          }}>
          <PanelsTopLeft size={16} />
        </button>
      )}
      <button type="button" className="workspace-icon-btn" title={label} aria-label={label}
        aria-pressed={pinned} onClick={() => togglePin(platform)}>
        {pinned ? <PinOff size={15} /> : <Pin size={15} />}
      </button>
    </>
  );
}
