import { createContext, useContext, type ComponentPropsWithRef } from 'react';

// Standalone cards, including previews, use the same default as a fresh install.
export const AccountAppearance = createContext(true);

export function useModernAccounts() {
  return useContext(AccountAppearance);
}

// Preserve the actual grid child, its ref and drag attributes across style changes.
// Each platform supplies its identity, metrics and actions as children.
export function AccountCard({ children, ...props }: ComponentPropsWithRef<'div'>) {
  const modern = useModernAccounts();
  return <div {...props} data-account-card={modern ? 'modern' : undefined}>{children}</div>;
}
