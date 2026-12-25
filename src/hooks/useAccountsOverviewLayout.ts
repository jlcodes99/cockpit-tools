import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { saveDurableUiSetting } from '../utils/durableUiSettings';
import { useDurableUiSetting } from './useDurableUiSetting';

type Layout = 'grid' | 'list' | 'compact';
type SaveError = { tone: 'error'; text: string };

// Keep both existing on-disk formats. Antigravity's original filter field is JSON.
const keys = {
  antigravity: 'agtools.antigravity.accounts_overview_filters.view_mode',
  codex: 'agtools.codex.accounts.overview_layout_mode',
} as const;

export function useAccountsOverviewLayout(
  platform: keyof typeof keys,
  message: { text: string } | null,
  setMessage: (value: SaveError | null) => void,
) {
  const { t } = useTranslation();
  const stored = useDurableUiSetting(keys[platform]);
  const encode = (layout: Layout) => platform === 'antigravity' ? JSON.stringify(layout) : layout;
  const saved = stored === encode('list') ? 'list' : stored === encode('compact') ? 'compact' : 'grid';
  const [selected, setSelected] = useState<Layout | null>(null);
  const edit = useRef(0);
  const lastError = useRef<SaveError | null>(null);

  function select(layout: Layout) {
    const id = ++edit.current;
    if (message && message === lastError.current) setMessage(null);
    // Keep the selected view usable while saving, even if disk persistence fails.
    setSelected(layout);
    void saveDurableUiSetting(keys[platform], encode(layout)).then(() => {
      if (edit.current === id) setSelected(null);
    }).catch(error => {
      console.warn('[Account overview layout]', error);
      if (edit.current !== id) return;
      lastError.current = { text: t('accounts.view.saveFailed'), tone: 'error' };
      setMessage(lastError.current);
    });
  }

  return [selected ?? saved, select] as const;
}
