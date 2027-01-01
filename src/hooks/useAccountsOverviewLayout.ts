import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { saveDurableUiSetting } from '../utils/durableUiSettings';
import { useDurableUiSetting } from './useDurableUiSetting';

type Layout = 'grid' | 'list' | 'compact';
type SaveError = { tone: 'error'; text: string };

export function useAccountsOverviewLayout(
  platform: 'codex' | 'antigravity',
  message: { text: string } | null,
  setMessage: (value: SaveError | null) => void,
) {
  const { t } = useTranslation();
  const key = `agtools.${platform}.accounts_overview_filters.v2_view_mode` as const;
  const stored = useDurableUiSetting(key);
  const saved = stored === '"list"' ? 'list' : stored === '"compact"' ? 'compact' : 'grid';
  const [selected, setSelected] = useState<{ key: string; layout: Layout } | null>(null);
  const activeKey = useRef(key);
  activeKey.current = key;
  const edit = useRef(0);
  const lastError = useRef<SaveError | null>(null);

  function select(layout: Layout) {
    const id = ++edit.current;
    if (message && message === lastError.current) setMessage(null);
    // Keep the selected view usable while saving, even if disk persistence fails.
    setSelected({ key, layout });
    void saveDurableUiSetting(key, JSON.stringify(layout)).then(() => {
      if (edit.current === id) setSelected(null);
    }).catch(error => {
      console.warn('[Account overview layout]', error);
      if (edit.current !== id || activeKey.current !== key) return;
      lastError.current = { text: t('accounts.view.saveFailed'), tone: 'error' };
      setMessage(lastError.current);
    });
  }

  return [selected?.key === key ? selected.layout : saved, select] as const;
}
