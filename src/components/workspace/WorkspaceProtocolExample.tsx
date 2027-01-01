import type { ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';

interface ProtocolProps {
  name: string;
  endpoint: string;
  copy: ReactNode;
  children: ReactNode;
}

export function WorkspaceProtocolExample({ name, endpoint, copy, children }: ProtocolProps) {
  return (
    <div className="workspace-protocol">
      <details>
        <summary title={name + ' · ' + endpoint}>
          <ChevronRight size={14} aria-hidden />
          <strong className="workspace-truncate">{name}</strong>
          <span className="workspace-truncate" title={endpoint}>{endpoint}</span>
        </summary>
        <div className="workspace-protocol-example">{children}</div>
      </details>
      {copy}
    </div>
  );
}
