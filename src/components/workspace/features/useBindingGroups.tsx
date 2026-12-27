import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ResultSegments } from './ResultSegments';

type Group = { spec: { driver: string; label: string }; rows: readonly unknown[] };

// The two hosts own their own binding and ordering rules. Scope the rendered groups only.
export function useBindingGroups<T extends Group>(groups: T[]) {
  const { t } = useTranslation();
  const [driver, setDriver] = useState('');
  const current = groups.some(group => group.spec.driver === driver) ? driver : '';
  const items = groups.map(group => ({ value: group.spec.driver, label: group.spec.label, count: group.rows.length }));
  return {
    visibleGroups: current ? groups.filter(group => group.spec.driver === current) : groups,
    clearDriver: () => setDriver(''),
    groupNavigation: items.length > 1 ? (
      <ResultSegments name={t('workspaceUi.platforms')} value={current} onChange={setDriver} items={[
        { value: '', label: t('workspaceUi.allPlatforms'), count: items.reduce((sum, item) => sum + item.count, 0) },
        ...items,
      ]} />
    ) : null,
  };
}
