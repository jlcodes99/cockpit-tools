import { useEffect, useMemo, useState } from "react";
import { useCodebuddyCliLoginStore } from "../stores/useCodebuddyCliLoginStore";
import { useAccountStore } from "../stores/useAccountStore";
import { useWorkbuddyAccountStore } from "../stores/useWorkbuddyAccountStore";
import type { CodexAccount } from "../types/codex";
import type { CodexLocalAccessCollection, CodexLocalAccessState } from "../types/codexLocalAccess";
import { useWorkbuddyCliCredits } from "./useWorkbuddyCliCredits";
import { workbuddyCliMembers } from "../utils/workbuddyCliQuota";
import { buildCodexApiServiceAccountView } from "../utils/codexApiServiceAccountView";
import { serviceQuotaPools } from "../presentation/codexAcpQuotaPool";
import { useChatGptPlanOverview } from "./useChatGptPlanOverview";

export function useCodexApiServiceAccounts(
  codexAccounts: CodexAccount[],
  collection: CodexLocalAccessCollection | null,
  loadSources = true,
  workbuddyCli?: CodexLocalAccessState['workbuddyCli'],
) {
  const antigravityAccounts = useAccountStore((store) => store.accounts);
  const fetchAntigravityAccounts = useAccountStore((store) => store.fetchAccounts);
  const workbuddyAccounts = useWorkbuddyAccountStore((store) => store.accounts);
  const cliLogins = useCodebuddyCliLoginStore((store) => store.accounts);
  const loadCliLogins = useCodebuddyCliLoginStore((store) => store.load);
  const antigravityError = useAccountStore((store) => store.error);
  const workbuddyChecked = useCodebuddyCliLoginStore((store) => store.loaded && !store.loading && !store.readError);
  const [antigravityChecked, setAntigravityChecked] = useState(false);
  const planOverview = useChatGptPlanOverview(collection?.accountIds, collection?.officialAccountBindings);
  const { lookup, refresh } = useWorkbuddyCliCredits(workbuddyCli?.members, loadSources || !!collection);
  const cli = useMemo(() => {
    const result = new Map(workbuddyCliMembers(workbuddyCli, lookup));
    for (const account of cliLogins) {
      const id = 'workbuddy-oauth:' + account.id;
      const prior = result.get(id);
      result.set(id, {
        memberId: id, inPool: !!collection?.accountIds.includes(id) && !collection.pausedAccountIds?.includes(id),
        credits: lookup(id, prior?.credits ?? account.credits),
        setupError: account.needsLogin ? 'auth_required' : prior?.setupError ?? null,
      });
    }
    return result;
  }, [workbuddyCli, lookup, cliLogins, collection]);
  const refreshWorkbuddyCli = useMemo(() => async (id: string) => {
    const member = cli.get('workbuddy-oauth:' + id);
    if (!member?.inPool || !member.credits) return false;
    const result = await refresh(member.memberId, member.credits);
    return !!result && !result.error && !result.stale && !result.refreshing && !result.queued
        && result.updatedAt != null && result.remaining != null;
  }, [cli, refresh]);
  const quotaPoolSummary = useMemo(() => serviceQuotaPools(collection, {
    sourceAccounts: codexAccounts, grants: planOverview.accounts, displaySourceIds: planOverview.displaySourceIds,
  }, antigravityAccounts, cli), [
    collection, codexAccounts, planOverview.accounts, planOverview.displaySourceIds,
    antigravityAccounts, cli,
  ]);

  const view = useMemo(
    () => buildCodexApiServiceAccountView(codexAccounts, collection, {
      antigravityAccounts, workbuddyAccounts, workbuddyCli: cli,
      cliLogins,
      antigravityChecked: antigravityChecked && !antigravityError,
      workbuddyChecked,
    }),
    [antigravityAccounts, antigravityChecked, antigravityError, codexAccounts, collection,
      workbuddyAccounts, workbuddyChecked, cli, cliLogins],
  );
  const shouldLoadSources = loadSources || view.hasAcpMembers;
  useEffect(() => {
    if (!shouldLoadSources) return;
    let active = true;
    void fetchAntigravityAccounts({ background: true }).then(() => {
      const { error, loading } = useAccountStore.getState();
      if (active && !loading && !error) setAntigravityChecked(true);
    });
    void loadCliLogins();
    return () => { active = false; };
  }, [fetchAntigravityAccounts, loadCliLogins, shouldLoadSources]);
  return { ...view, planOverview, quotaPoolSummary, refreshWorkbuddyCli };
}
