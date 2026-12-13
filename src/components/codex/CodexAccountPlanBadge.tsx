import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../types/codex';
import { getCodexAccountPlanPresentation } from '../../presentation/platformPlanBadge';
import { CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT, getCodexPlanBadgeStyle } from '../../utils/codexPreferences';

export function CodexAccountPlanBadge({ account }: { account: CodexAccount }) {
  const { t } = useTranslation();
  const [style, setStyle] = useState(getCodexPlanBadgeStyle);
  useEffect(() => {
    const update = () => setStyle(getCodexPlanBadgeStyle());
    window.addEventListener(CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT, update);
    return () => window.removeEventListener(CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT, update);
  }, []);
  const badge = getCodexAccountPlanPresentation(account, t, style);
  return <span className={`tier-badge codex-account-plan-badge ${badge.className}`} title={badge.label}>{badge.label}</span>;
}
