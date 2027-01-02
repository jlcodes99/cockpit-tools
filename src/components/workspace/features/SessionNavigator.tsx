import { useMemo, type RefObject, type Dispatch, type SetStateAction } from 'react';
import { useTranslation } from 'react-i18next';
import { Folder, ChevronsDownUp } from 'lucide-react';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';

type Group = { cwd: string; projectName?: string | null; sessions: readonly unknown[] };
type Props = {
  mask?: (text: string) => string;
  groups: Group[];
  expanded: string[];
  setExpanded: Dispatch<SetStateAction<string[]>>;
  headings: RefObject<Map<string, HTMLButtonElement>>;
  resolveLabel: (cwd: string, projectName?: string | null) => string;
};

// This index is built from the visible groups only. Jumping must not select sessions
// or request usage for other projects.
export function SessionNavigator({ groups, expanded, setExpanded, headings, resolveLabel, mask }: Props) {
  const { t } = useTranslation();
  const options = useMemo(() => groups.map(group => {
    const name = resolveLabel(group.cwd, group.projectName);
    const label = mask && mask(group.cwd) !== group.cwd ? mask(name)
      : group.cwd && name !== group.cwd ? name + ' · ' + group.cwd : name;
    return {
      value: 'dir:' + group.cwd, label, title: label,
      badge: <span className="workspace-folder-count">{group.sessions.length}</span>,
      leadingIcon: <Folder size={14} />,
    };
  }), [groups, resolveLabel, mask]);
  if (!groups.length) return null;

  function reveal(value: string) {
    const cwd = value.slice(4);
    const button = headings.current.get(cwd);
    if (!button) return;
    setExpanded(previous => previous.includes(cwd) ? previous : [...previous, cwd]);
    requestAnimationFrame(() => {
      if (!button.isConnected) return;
      button.focus({ preventScroll: true });
      button.scrollIntoView({ block: 'start', inline: 'nearest' });
    });
  }
  return <div className="workspace-session-index">
    <span className="workspace-session-total">{t('workspaceUi.sessionSummary', {
      folders: groups.length, total: groups.reduce((sum, group) => sum + group.sessions.length, 0),
    })}</span>
    <SingleSelectDropdown value="" options={options} onChange={reveal} menuWidth={360}
      ariaLabel={t('workspaceUi.jumpFolder')} placeholder={t('workspaceUi.jumpFolder')}
      search={{ label: t('common.search'), emptyLabel: t('workspaceUi.noMatches') }} />
    <button className="btn btn-secondary" type="button" disabled={!expanded.length}
      onClick={() => setExpanded([])} title={t('common.collapseAll')}>
      <ChevronsDownUp size={15} />{t('common.collapseAll')}
    </button>
  </div>;
}
