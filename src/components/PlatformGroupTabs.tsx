import { useTranslation } from 'react-i18next';
import { Plus } from 'lucide-react';
import type { AccountGroup } from '../services/platformGroupService';

export interface PlatformGroupTabsProps {
  groups: AccountGroup[];
  activeGroupId: string | null;
  onSelectGroup: (groupId: string | null) => void;
  onOpenManage: () => void;
  /** 账号列表，用于计算各分组实际账号匹配数量 */
  accounts?: Array<{ id: string }>;
  totalCount?: number;
}

export function PlatformGroupTabs({
  groups,
  activeGroupId,
  onSelectGroup,
  onOpenManage,
  accounts,
  totalCount,
}: PlatformGroupTabsProps) {
  const { t } = useTranslation();
  const allCount = totalCount !== undefined ? totalCount : (accounts ? accounts.length : 0);

  const allLabel = t('accounts.filters.all', '全部');
  const groupOptions = groups.map((group) => ({
    value: group.id,
    label: group.name,
    count: accounts
      ? accounts.filter((account) => group.accountIds.includes(account.id)).length
      : group.accountIds.length,
  }));

  return (
    <div className="account-group-tabs-container">
      <div className="account-group-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={activeGroupId === null}
          className={`account-group-tab ${activeGroupId === null ? 'active' : ''}`}
          onClick={() => onSelectGroup(null)}
        >
          <span className="account-group-tab-name">{allLabel}</span>
          <span className="account-group-tab-badge">{allCount}</span>
        </button>

        {groupOptions.map(({ value, label, count }) => {
          const isActive = activeGroupId === value;
          return (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={isActive}
              className={`account-group-tab ${isActive ? 'active' : ''}`}
              onClick={() => onSelectGroup(value)}
              title={label}
            >
              <span className="account-group-tab-name">{label}</span>
              <span className="account-group-tab-badge">{count}</span>
            </button>
          );
        })}
      </div>
      <button
        type="button"
        className="account-group-tab-manage-btn"
        onClick={onOpenManage}
        title={t('accounts.groups.manageTitle', '分组管理')}
        aria-label={t('accounts.groups.manageTitle', '分组管理')}
      >
        <Plus size={14} />
      </button>
    </div>
  );
}
