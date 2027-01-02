import type { CodexGroupAssignment } from '../services/codexAccountGroupService';

export type AssignmentMode = CodexGroupAssignment | 'source';

export function CodexGroupAssignmentMode({ mode, change, disabled, fromGroup, additionsOnly, t }: {
  mode: AssignmentMode;
  change: (next: AssignmentMode) => void;
  disabled: boolean;
  fromGroup?: boolean;
  additionsOnly?: boolean;
  t: (key: string) => string;
}) {
  const modes: AssignmentMode[] = fromGroup ? ['source', 'join', 'exclusive'] : ['join', 'exclusive'];
  const labels = {
    join: t('accounts.groups.joinAlso'),
    exclusive: t('accounts.groups.moveOnly'),
    source: t('accounts.groups.moveFromHere'),
  };
  return <div className="codex-group-assignment" role="group"
    aria-label={t('accounts.groups.assignment')}>
    {additionsOnly && <span>{t('accounts.groups.newMembersOnly')}</span>}
    {modes.map(value => <button key={value} type="button" disabled={disabled}
      className={'btn btn-sm ' + (mode === value ? 'btn-primary' : 'btn-secondary')}
      aria-pressed={mode === value} onClick={() => change(value)}>{labels[value]}</button>)}
  </div>;
}
