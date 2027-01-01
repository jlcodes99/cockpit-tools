import { createContext, type ReactNode } from 'react';

export const InAccountOverviewToolbar = createContext(false);

export function AccountOverviewToolbar({ children, className = '' }: { children: ReactNode; className?: string }) {
  return (
    <InAccountOverviewToolbar.Provider value>
      <div className={`toolbar account-overview-toolbar ${className}`.trim()}>
        {children}
      </div>
    </InAccountOverviewToolbar.Provider>
  );
}
