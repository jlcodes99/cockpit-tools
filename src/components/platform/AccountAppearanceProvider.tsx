import { useLayoutEffect, type ReactNode } from 'react';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { ACCOUNT_STYLE_KEY } from '../../utils/durableUiSettings';
import { AccountAppearance } from './AccountAppearance';

export function AccountAppearanceProvider({ children }: { children: ReactNode }) {
  const modern = useDurableUiSetting(ACCOUNT_STYLE_KEY) !== '0';
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.accountStyle = modern ? 'modern' : 'classic';
    return () => { delete root.dataset.accountStyle; };
  }, [modern]);
  return <AccountAppearance.Provider value={modern}>{children}</AccountAppearance.Provider>;
}
