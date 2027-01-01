import { guideAdded, guideUsed } from '../../components/account-guide/model';
import { createElement, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useTranslation } from 'react-i18next';
import { useDurableUiBooleanSetting } from '../../hooks/useDurableUiSetting';
import * as service from '../../services/orcaService';
import { useAccountStore } from '../../stores/useAccountStore';
import { useClaudeAccountStore } from '../../stores/useClaudeAccountStore';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import type {
  OrcaCodexSwitchConsent,
  OrcaDriverKind,
  OrcaEnvVar,
  OrcaProviderBindingView,
  OrcaWorkspaceView,
} from '../../types/orca';
import type { T3CodeQuotaWindowView } from '../../types/t3code';
import { emitAccountsChanged } from '../../utils/accountSyncEvents';
import { normalizeCodexSwitchError } from '../../utils/codexSwitchAuthFailure';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  persistPrivacyModeEnabled,
} from '../../utils/privacy';
import { formatAccountLabel, T3codeAccountPlanBadge } from '../t3code/t3codePresentation';
import type { OrcaCodexConfirmation, OrcaCodexOperation } from './OrcaCodexSwitchConfirmation';

export const orcaCodexSwitchCancelled = Symbol('orcaCodexSwitchCancelled');
const CODEX_CONSENT_REQUIRED = 'ORCA_CODEX_DEFAULT_SWITCH_REQUIRED:';
const ORCA_FLOW_NOTICE_COLLAPSED_KEY = 'agtools.orca.flow_notice_collapsed';

export interface OrcaBannerMessage {
  tone: 'success' | 'error';
  text: string;
}

export function useOrcaWorkspaceController() {
  const { t } = useTranslation();
  const [workspace, setWorkspace] = useState<OrcaWorkspaceView | null>(null);
  const [apiServiceQuota, setApiServiceQuota] = useState<T3CodeQuotaWindowView[]>([]);
  const apiServiceQuotaPending = useRef(false);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState('');
  const [message, setMessage] = useState<OrcaBannerMessage | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const [codexConfirmation, setCodexConfirmation] = useState<OrcaCodexConfirmation | null>(null);
  const cancelPendingConfirmation = useRef<(() => void) | null>(null);
  useEffect(() => () => cancelPendingConfirmation.current?.(), []);
  const [importingLocal, setImportingLocal] = useState(false);
  const [needsRestartNotice, setNeedsRestartNotice] = useState(false);

  const [isFlowNoticeCollapsed, setIsFlowNoticeCollapsed] = useDurableUiBooleanSetting(
    ORCA_FLOW_NOTICE_COLLAPSED_KEY,
    Boolean(workspace?.bindings.length),
  );
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault(),
  );
  const togglePrivacyMode = useCallback(() => {
    setPrivacyModeEnabled((prev) => {
      const next = !prev;
      persistPrivacyModeEnabled(next);
      return next;
    });
  }, []);
  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );

  const sequence = useRef(0);
  const antigravityAccounts = useAccountStore((state) => state.accounts);
  const codexAccounts = useCodexAccountStore((state) => state.accounts);
  const claudeAccounts = useClaudeAccountStore((state) => state.accounts);

  const antigravityById = useMemo(
    () => new Map(antigravityAccounts.map((account) => [account.id, account])),
    [antigravityAccounts],
  );
  const codexById = useMemo(
    () => new Map(codexAccounts.map((account) => [account.id, account])),
    [codexAccounts],
  );
  const claudeById = useMemo(
    () => new Map(claudeAccounts.map((account) => [account.id, account])),
    [claudeAccounts],
  );

  const loadApiServiceQuota = useCallback(async () => {
    if (apiServiceQuotaPending.current) return;
    apiServiceQuotaPending.current = true;
    try {
      const windows = await service.getOrcaApiServiceQuota();
      if (windows !== null) setApiServiceQuota(windows);
    } catch {
      // Ignore optional gateway quota error
    } finally {
      apiServiceQuotaPending.current = false;
    }
  }, []);

  const loadWorkspace = useCallback(
    async (silent = false) => {
      const request = ++sequence.current;
      void loadApiServiceQuota();
      if (!silent) {
        setLoading(true);
        setLoadError('');
      }
      try {
        const next = await service.getOrcaWorkspace();
        if (request === sequence.current) {
          setWorkspace(next);
          setLoadError('');
        }
      } catch (error) {
        if (request === sequence.current && !silent) {
          setLoadError(String(error));
        }
      } finally {
        if (request === sequence.current) {
          setLoading(false);
        }
      }
    },
    [loadApiServiceQuota],
  );

  useEffect(() => {
    const ag = useAccountStore.getState();
    if (ag.accounts.length === 0) void ag.fetchAccounts().catch(() => {});
    const codex = useCodexAccountStore.getState();
    if (codex.accounts.length === 0) void codex.fetchAccounts().catch(() => {});
    const claude = useClaudeAccountStore.getState();
    if (claude.accounts.length === 0) void claude.fetchAccounts().catch(() => {});
    return () => {
      sequence.current += 1;
    };
  }, []);

  useEffect(() => {
    void loadWorkspace();
    const reload = () => {
      void loadWorkspace(true);
    };
    window.addEventListener('focus', reload);
    return () => window.removeEventListener('focus', reload);
  }, [loadWorkspace]);

  useEffect(() => {
    let active = true;
    const stop = listen<string>('orca-provider-binding-changed', () => {
      if (active) void loadWorkspace(true);
    }).catch(() => undefined);
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten?.());
    };
  }, [loadWorkspace]);

  const gatewayName = t('codex.apiService.title');
  const activeWorkspace = useMemo(() => {
    if (!workspace) return null;
    if (apiServiceQuota.length === 0) return workspace;
    return {
      ...workspace,
      codexAccounts: workspace.codexAccounts.map((account) =>
        account.isApiService ? { ...account, windows: apiServiceQuota } : account,
      ),
      bindings: workspace.bindings.map((binding) =>
        binding.boundIsApiService ? { ...binding, windows: apiServiceQuota } : binding,
      ),
    };
  }, [apiServiceQuota, workspace]);

  const renderPlanBadge = useCallback(
    (driver: OrcaDriverKind, id?: string, plan?: string, apiService?: boolean): ReactNode =>
      createElement(T3codeAccountPlanBadge, {
        driver,
        accountId: id,
        plan,
        apiService,
        antigravity: id ? antigravityById.get(id) : undefined,
        codex: id ? codexById.get(id) : undefined,
        claude: id ? claudeById.get(id) : undefined,
      }),
    [antigravityById, claudeById, codexById],
  );

  const applySwitchOutcome = useCallback(
    (outcome: { workspace: OrcaWorkspaceView; restartRequired: boolean; message: string }) => {
      setWorkspace(outcome.workspace);
      setNeedsRestartNotice(outcome.restartRequired);
      setMessage({ tone: 'success', text: outcome.message });
    },
    [],
  );

  const withCodexConfirmation = useCallback(async <T,>(
    operation: OrcaCodexOperation,
    run: (consent?: OrcaCodexSwitchConsent) => Promise<T>,
  ): Promise<T> => {
    try {
      return await run();
    } catch (error) {
      const message = normalizeCodexSwitchError(error).message;
      if (!message.startsWith(CODEX_CONSENT_REQUIRED)) throw error;
      const accountId = message.slice(CODEX_CONSENT_REQUIRED.length);
      const wsAccount = activeWorkspace?.codexAccounts.find((item) => item.id === accountId);
      const wsBinding = activeWorkspace?.bindings.find(
        (item) => item.driver === 'codex' && item.boundAccountId === accountId,
      );
      const storeAccount = codexById.get(accountId);
      const rawLabel = wsAccount
        ? formatAccountLabel(wsAccount, gatewayName, maskAccountText)
        : wsBinding
          ? maskAccountText(
              wsBinding.boundAccountDisplayName?.trim() ||
                wsBinding.boundAccountEmail ||
                wsBinding.displayName,
            )
          : storeAccount
            ? maskAccountText(storeAccount.email)
            : '';
      const accountLabel = rawLabel.trim() || undefined;
      const accountPlanBadge = accountLabel
        ? renderPlanBadge(
            'codex',
            accountId,
            wsAccount?.planBadge ?? wsBinding?.boundAccountPlan,
            wsAccount?.isApiService ?? wsBinding?.boundIsApiService,
          )
        : undefined;
      return new Promise<T>((resolve, reject) => {
        const clear = () => {
          cancelPendingConfirmation.current = null;
          setCodexConfirmation(null);
        };
        const apply = async (consent: OrcaCodexSwitchConsent) => {
          try {
            const result = await run(consent);
            clear();
            resolve(result);
          } catch (failure) {
            const description = normalizeCodexSwitchError(failure).message;
            if (description.startsWith(CODEX_CONSENT_REQUIRED)) {
              throw new Error(t('orca.messages.accountUnavailable'));
            }
            if (description === 'APP_PATH_NOT_FOUND:orca') {
              throw new Error(t('common.automation.appPathMissing'));
            }
            throw new Error(description);
          }
        };
        cancelPendingConfirmation.current = () => reject(orcaCodexSwitchCancelled);
        setCodexConfirmation({
          operation,
          accountLabel,
          accountPlanBadge,
          cancel: () => {
            clear();
            reject(orcaCodexSwitchCancelled);
          },
          confirm: (remember) => apply({ accountId, remember }),
        });
      });
    }
  }, [activeWorkspace, codexById, gatewayName, maskAccountText, renderPlanBadge, t]);

  const addAccount = useCallback(
    async (driver: OrcaDriverKind, cockpitAccountId: string) => {
      setBusyKey(`add:${driver}`);
      setMessage(null);
      try {
        const res = await withCodexConfirmation('add', (codexConsent) =>
          service.addOrcaProviderAccount({ driver, cockpitAccountId, codexConsent }),
        );
        applySwitchOutcome(res);
        const linked = res.workspace.bindings.find(binding => binding.driver === driver && binding.boundAccountId === cockpitAccountId);
        if (linked) guideAdded('orca', { id: linked.bindingId });
      } finally {
        setBusyKey(null);
      }
    },
    [applySwitchOutcome, withCodexConfirmation],
  );

  const activateBinding = useCallback(
    async (binding: OrcaProviderBindingView) => {
      setBusyKey(binding.bindingId);
      setMessage(null);
      try {
        const res = await withCodexConfirmation('sync', (codexConsent) =>
          service.activateOrcaProviderBinding(binding.bindingId, codexConsent),
        );
        applySwitchOutcome(res);
        guideUsed('orca', binding.bindingId);
      } catch (err) {
        if (err !== orcaCodexSwitchCancelled) {
          setMessage({ tone: 'error', text: normalizeCodexSwitchError(err).message });
        }
      } finally {
        setBusyKey(null);
      }
    },
    [applySwitchOutcome, withCodexConfirmation],
  );

  const switchBindingAccount = useCallback(
    async (binding: OrcaProviderBindingView, cockpitAccountId: string) => {
      setBusyKey(binding.bindingId);
      setMessage(null);
      try {
        const res = await withCodexConfirmation('sync', (codexConsent) =>
          service.switchOrcaProviderBindingAccount({
            bindingId: binding.bindingId,
            cockpitAccountId,
            codexConsent,
          }),
        );
        applySwitchOutcome(res);
        guideUsed('orca', binding.bindingId);
      } finally {
        setBusyKey(null);
      }
    },
    [applySwitchOutcome, withCodexConfirmation],
  );

  const removeBinding = useCallback(
    async (binding: OrcaProviderBindingView) => {
      setBusyKey(binding.bindingId);
      setMessage(null);
      try {
        const res = await service.removeOrcaProviderBinding(binding.bindingId);
        applySwitchOutcome(res);
      } finally {
        setBusyKey(null);
      }
    },
    [applySwitchOutcome],
  );

  const saveRuntimeOverride = useCallback(
    async (
      driver: OrcaDriverKind,
      commandOverride: string,
      extraArgs: string,
      extraEnv: OrcaEnvVar[],
    ) => {
      setBusyKey(`runtime:${driver}`);
      setMessage(null);
      try {
        const res = await service.updateOrcaAgentRuntime({
          driver,
          commandOverride,
          extraArgs,
          extraEnv,
        });
        applySwitchOutcome(res);
      } finally {
        setBusyKey(null);
      }
    },
    [applySwitchOutcome],
  );

  const handleRefreshAll = useCallback(async () => {
    if (!activeWorkspace || refreshingAll) return;
    setRefreshingAll(true);
    setMessage(null);
    try {
      for (const binding of activeWorkspace.bindings) {
        try {
          const next = await service.refreshOrcaBindingQuota(binding.bindingId);
          setWorkspace(next);
        } catch {
          // Continue refreshing remaining bindings
        }
      }
      await loadApiServiceQuota();
    } finally {
      setRefreshingAll(false);
    }
  }, [activeWorkspace, loadApiServiceQuota, refreshingAll]);

  const handleStartOrRestart = useCallback(async () => {
    if (restarting || busyKey) return;
    const wasRunning = Boolean(activeWorkspace?.orcaRunning);
    setRestarting(true);
    setMessage(null);
    try {
      const next = await service.startOrRestartOrca(wasRunning);
      setWorkspace(next);
      setNeedsRestartNotice(false);
      const failedBinding = next.bindings.find((binding) => binding.statusMessage);
      if (failedBinding?.statusMessage) {
        setMessage({ tone: 'error', text: failedBinding.statusMessage });
        return;
      }
      setMessage({
        tone: 'success',
        text: t(
          wasRunning
            ? 'orca.messages.restartedSuccess'
            : 'orca.messages.launchedSuccess',
        ),
      });
    } catch (err) {
      const text = normalizeCodexSwitchError(err).message;
      if (text !== 'APP_PATH_NOT_FOUND:orca') {
        setMessage({ tone: 'error', text });
        void loadWorkspace(true);
      }
    } finally {
      setRestarting(false);
    }
  }, [activeWorkspace?.orcaRunning, busyKey, loadWorkspace, restarting, t]);

  const handleImportFromLocalOrca = useCallback(async () => {
    if (importingLocal) return;
    setImportingLocal(true);
    setMessage(null);
    try {
      const res = await service.importAccountsFromLocalOrca();
      const totalImported = res.importedCodexCount + res.importedClaudeCount;
      const totalSkipped = res.skippedCodexCount + res.skippedClaudeCount;
      if (res.importedCodexCount > 0) {
        await useCodexAccountStore.getState().fetchAccounts().catch(() => {});
        void emitAccountsChanged({ platformId: 'codex', reason: 'orca-local-import' });
      }
      if (res.importedClaudeCount > 0) {
        await useClaudeAccountStore.getState().fetchAccounts().catch(() => {});
        void emitAccountsChanged({ platformId: 'claude_manager', reason: 'orca-local-import' });
      }
      await loadWorkspace(true);
      if (totalImported > 0) {
        setMessage({
          tone: 'success',
          text: t('orca.localImport.successSummary', {
            codex: res.importedCodexCount,
            claude: res.importedClaudeCount,
            skipped: totalSkipped,
          }),
        });
      } else if (totalSkipped > 0) {
        setMessage({
          tone: 'success',
          text: t('orca.localImport.allExisting', { skipped: totalSkipped }),
        });
      } else {
        setMessage({
          tone: res.errors.length > 0 ? 'error' : 'success',
          text:
            res.errors.length > 0
              ? res.errors[0]
              : t('orca.localImport.empty'),
        });
      }
    } catch (err) {
      setMessage({ tone: 'error', text: String(err).replace(/^Error:\s*/, '') });
    } finally {
      setImportingLocal(false);
    }
  }, [importingLocal, loadWorkspace, t]);

  return {
    activeWorkspace,
    loading,
    loadError,
    message,
    setMessage,
    busyKey,
    refreshingAll,
    restarting,
    codexConfirmation,
    importingLocal,
    needsRestartNotice,
    isFlowNoticeCollapsed,
    setIsFlowNoticeCollapsed,
    privacyModeEnabled,
    togglePrivacyMode,
    maskAccountText,
    gatewayName,
    renderPlanBadge,
    loadWorkspace,
    loadApiServiceQuota,
    addAccount,
    activateBinding,
    switchBindingAccount,
    removeBinding,
    saveRuntimeOverride,
    handleRefreshAll,
    handleStartOrRestart,
    handleImportFromLocalOrca,
  };
}
