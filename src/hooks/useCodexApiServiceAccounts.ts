import { useEffect, useMemo, useState } from "react";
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
  const fetchWorkbuddyAccounts = useWorkbuddyAccountStore((store) => store.fetchAccounts);
  const antigravityError = useAccountStore((store) => store.error);
  const workbuddyError = useWorkbuddyAccountStore((store) => store.error);
  const [antigravityChecked, setAntigravityChecked] = useState(false);
  const [workbuddyChecked, setWorkbuddyChecked] = useState(false);
  const planOverview = useChatGptPlanOverview(collection?.accountIds, collection?.officialAccountBindings);
  const { lookup, refresh } = useWorkbuddyCliCredits(workbuddyCli?.members, !!workbuddyCli);
  const cli = useMemo(() => workbuddyCliMembers(workbuddyCli, lookup), [workbuddyCli, lookup]);
  const refreshWorkbuddyCli = useMemo(() => {
    if (!cli) return undefined;
    return (id: string) => {
      const member = cli.get('workbuddy-oauth:' + id);
      // Only a genuinely unbound member can use its existing desktop refresh.
      if (!member) return !cli.size && workbuddyCli?.setupError ? Promise.resolve(false) : undefined;
      if (!member.inPool || !member.credits) return Promise.resolve(false);
      return refresh(member.memberId, member.credits).then(result =>
        !!result && !result.error && !result.stale && !result.refreshing && !result.queued
          && result.updatedAt != null && result.remaining != null);
    };
  }, [cli, refresh, workbuddyCli?.setupError]);
  const quotaPoolSummary = useMemo(() => serviceQuotaPools(collection, {
    sourceAccounts: codexAccounts, grants: planOverview.accounts, displaySourceIds: planOverview.displaySourceIds,
  }, antigravityAccounts, workbuddyAccounts, cli), [
    collection, codexAccounts, planOverview.accounts, planOverview.displaySourceIds,
    antigravityAccounts, workbuddyAccounts, cli,
  ]);

  const view = useMemo(
    () => buildCodexApiServiceAccountView(codexAccounts, collection, {
      antigravityAccounts, workbuddyAccounts, workbuddyCli: cli,
      antigravityChecked: antigravityChecked && !antigravityError,
      workbuddyChecked: workbuddyChecked && !workbuddyError,
    }),
    [antigravityAccounts, antigravityChecked, antigravityError, codexAccounts, collection,
      workbuddyAccounts, workbuddyChecked, workbuddyError, cli],
  );
  const shouldLoadSources = loadSources || view.hasAcpMembers;
  useEffect(() => {
    if (!shouldLoadSources) return;
    let active = true;
    void fetchAntigravityAccounts({ background: true }).then(() => {
      const { error, loading } = useAccountStore.getState();
      if (active && !loading && !error) setAntigravityChecked(true);
    });
    void fetchWorkbuddyAccounts().then(() => {
      const { error, loading } = useWorkbuddyAccountStore.getState();
      if (active && !loading && !error) setWorkbuddyChecked(true);
    });
    return () => { active = false; };
  }, [fetchAntigravityAccounts, fetchWorkbuddyAccounts, shouldLoadSources]);
  return { ...view, planOverview, quotaPoolSummary, refreshWorkbuddyCli };
}
