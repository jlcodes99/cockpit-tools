import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Columns2, LayoutDashboard } from 'lucide-react';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { hydrateDurableUiSettings, readDurableUiSetting, saveDurableUiSetting } from '../../utils/durableUiSettings';
import { initialInterfaceLayout, INTERFACE_LAYOUT_KEY, isInterfaceLayout, type InterfaceLayout } from '../../utils/interfaceLayout';

type InterfaceState = {
  classic: boolean;
  resolved: boolean;
  showChoice: boolean;
  saving: boolean;
  failed: boolean;
  initialize: (previous?: string) => void;
  choose: (layout: InterfaceLayout) => void;
  dismiss: () => void;
};

const Context = createContext<InterfaceState>({
  classic: false, resolved: true, showChoice: false, saving: false, failed: false,
  initialize() {}, choose() {}, dismiss() {},
});

export function useInterfaceLayout() {
  return useContext(Context);
}

export function InterfaceLayoutProvider({ children }: { children: ReactNode }) {
  const stored = useDurableUiSetting(INTERFACE_LAYOUT_KEY);
  const [showChoice, setShowChoice] = useState(false);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  const revision = useRef(0);
  const choose = useCallback((layout: InterfaceLayout) => {
    const request = ++revision.current;
    setSaving(true);
    setFailed(false);
    void saveDurableUiSetting(INTERFACE_LAYOUT_KEY, layout, true).then(() => {
      if (request === revision.current) setShowChoice(false);
    }).catch(error => {
      console.warn('[Layout] Could not save selection', error);
      if (request === revision.current) setFailed(true);
    }).finally(() => {
      if (request === revision.current) setSaving(false);
    });
  }, []);

  const initialize = useCallback((previous?: string) => {
    if (previous === undefined || revision.current) return;
    // The existing updater read runs before check_version_jump records this version.
    // Wait for the authoritative preference, never for the page to become usable.
    let migration = 0;
    void hydrateDurableUiSettings().then(async () => {
      if (revision.current || isInterfaceLayout(readDurableUiSetting(INTERFACE_LAYOUT_KEY))) return;
      migration = ++revision.current;
      // Show the choice on upgrades only. Dismissal keeps this default.
      setShowChoice(Boolean(previous));
      await saveDurableUiSetting(INTERFACE_LAYOUT_KEY, initialInterfaceLayout(previous), true);
    }).catch(error => {
      console.warn('[Layout] Could not initialize selection', error);
      if (revision.current === migration) setFailed(true);
    });
  }, []);

  return <Context.Provider value={{ classic: stored === 'classic', resolved: isInterfaceLayout(stored) || failed,
    showChoice, saving, failed, choose, initialize,
    dismiss: () => setShowChoice(false) }}>
    {children}
  </Context.Provider>;
}

export function InterfaceLayoutSetting() {
  const { t } = useTranslation();
  const { classic, choose, showChoice, failed } = useInterfaceLayout();
  const title = t('interfaceLayout.title');
  return <div className="settings-row interface-layout-setting">
    <div className="row-label">
      <div className="row-title" data-workspace-field="interfaceLayout.title">{title}</div>
      <div className="row-desc">{t('interfaceLayout.shared')}</div>
      {failed && !showChoice && <div role="alert" className="interface-layout-error">{t('workspaceUi.saveFailed')}</div>}
    </div>
    <div className="row-control">
      <div className="interface-layout-options" role="group" aria-label={title}>
        {(['classic', 'modern'] as const).map(mode => {
          const selected = classic === (mode === 'classic');
          const Icon = mode === 'classic' ? Columns2 : LayoutDashboard;
          const label = t(mode === 'classic' ? 'interfaceLayout.classic' : 'interfaceLayout.modern');
          return <button key={mode} type="button" className="btn btn-sm btn-secondary"
            title={label} aria-pressed={selected} onClick={() => (!selected || failed) && choose(mode)}>
            <Icon size={15} aria-hidden /><span className="workspace-truncate">{label}</span>
          </button>;
        })}
      </div>
    </div>
  </div>;
}
