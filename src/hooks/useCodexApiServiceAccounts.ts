import { useEffect, useMemo, useState } from "react";
import { useAccountStore } from "../stores/useAccountStore";
import { useWorkbuddyAccountStore } from "../stores/useWorkbuddyAccountStore";
import type { CodexAccount } from "../types/codex";
import type { CodexLocalAccessCollection } from "../types/codexLocalAccess";
import { buildCodexApiServiceAccountView } from "../utils/codexApiServiceAccountView";
import { serviceQuotaPools } from "../presentation/codexAcpQuotaPool";
import { useChatGptPlanOverview } from "./useChatGptPlanOverview";

export function useCodexApiServiceAccounts(
  codexAccounts: CodexAccount[],
  collection: CodexLocalAccessCollection | null,
  loadSources = true,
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
  const quotaPoolSummary = useMemo(() => serviceQuotaPools(collection, {
    sourceAccounts: codexAccounts, grants: planOverview.accounts, displaySourceIds: planOverview.displaySourceIds,
  }, antigravityAccounts, workbuddyAccounts), [
    collection, codexAccounts, planOverview.accounts, planOverview.displaySourceIds,
    antigravityAccounts, workbuddyAccounts,
  ]);

  const view = useMemo(
    () => buildCodexApiServiceAccountView(codexAccounts, collection, {
      antigravityAccounts, workbuddyAccounts,
      antigravityChecked: antigravityChecked && !antigravityError,
      workbuddyChecked: workbuddyChecked && !workbuddyError,
    }),
    [antigravityAccounts, antigravityChecked, antigravityError, codexAccounts, collection,
      workbuddyAccounts, workbuddyChecked, workbuddyError],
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
  return { ...view, planOverview, quotaPoolSummary };
}
