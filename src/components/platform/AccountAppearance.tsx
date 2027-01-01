import type { ComponentPropsWithRef } from 'react';

export function AccountCard({ children, ...props }: ComponentPropsWithRef<'div'>) {
  return <div {...props} data-account-card="modern">{children}</div>;
}

type TagProps = {
  tags: readonly string[];
  mask: (value: string) => string;
};

export function AccountTags({ tags, mask }: TagProps) {
  const labels = tags.map(tag => tag.trim()).filter(Boolean).map(tag => mask(tag));
  if (!labels.length) return null;
  return (
    <div className="card-tags" title={labels.join(' · ')}>
      {labels.slice(0, 2).map((label, index) =>
        <span className="tag-pill" key={index} title={label}>{label}</span>)}
      {labels.length > 2 && <span className="tag-pill more" title={labels.slice(2).join(' · ')}>+{labels.length - 2}</span>}
    </div>
  );
}

/** Keep optional tags on the note/proxy line, before any quota readings. */
export function AccountCardMeta({ tags, mask, children }: TagProps & { children?: React.ReactNode }) {
  return (
    <div className="workspace-card-meta">
      {children}
      <AccountTags tags={tags} mask={mask} />
    </div>
  );
}
