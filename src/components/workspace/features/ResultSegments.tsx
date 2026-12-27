import type { ReactNode } from 'react';

export interface ResultSegment<K extends string> {
  value: K;
  label: string;
  count?: number;
}

export function ResultSegments<K extends string>({ items, value, onChange, name, children }: {
  items: ResultSegment<K>[];
  value: K;
  onChange: (value: K) => void;
  name: string;
  children?: ReactNode;
}) {
  return (
    <div className="workspace-result-bar">
      <div role="group" aria-label={name} className="workspace-result-choices">
        {items.map(item => (
          <button key={item.value} type="button" aria-pressed={value === item.value}
            onClick={() => onChange(item.value)} title={item.label}>
            <span className="workspace-truncate">{item.label}</span>
            {item.count != null && <b>{item.count}</b>}
          </button>
        ))}
      </div>
      {children}
    </div>
  );
}
