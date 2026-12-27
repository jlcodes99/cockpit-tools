import { createContext, type ReactNode } from 'react';

export const AccountToolbarActionLimit = createContext<number | null>(null);

export function AccountOverviewToolbar({ children, className = '' }: { children: ReactNode; className?: string }) {
  return (
    <AccountToolbarActionLimit.Provider value={0}>
      <div className={`toolbar account-overview-toolbar ${className}`.trim()}>
        {children}
      </div>
    </AccountToolbarActionLimit.Provider>
  );
}
