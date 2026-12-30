import { create } from 'zustand';
import * as codexWakeupService from '../services/codexWakeupService';
import {
  CodexCliStatus,
  CodexWakeupBatchResult,
  CodexWakeupModelPreset,
  CodexWakeupReasoningEffort,
  CodexWakeupState,
  CodexWakeupTask,
} from '../types/codexWakeup';

interface CodexWakeupStoreState {
  runtime: CodexCliStatus | null;
  state: CodexWakeupState;
  loading: boolean;
  saving: boolean;
  runningTaskId: string | null;
  testing: boolean;
  error: string | null;
  loadAll: (refreshAfterPending?: boolean) => Promise<void>;
  refreshRuntime: (runtimeConfig?: { codexCliPath?: string; nodePath?: string }) => Promise<void>;
  saveState: (
    enabled: boolean,
    tasks: CodexWakeupTask[],
    modelPresets: CodexWakeupModelPreset[],
  ) => Promise<CodexWakeupState>;
  runTask: (taskId: string, runId: string) => Promise<CodexWakeupBatchResult>;
  runTest: (
    accountIds: string[],
    runId: string,
    prompt?: string,
    model?: string,
    modelDisplayName?: string,
    modelReasoningEffort?: CodexWakeupReasoningEffort,
    cancelScopeId?: string,
  ) => Promise<CodexWakeupBatchResult>;
  cancelTestScope: (cancelScopeId: string) => Promise<void>;
  releaseTestScope: (cancelScopeId: string) => Promise<void>;
  cancelStaggerRound: (taskId: string) => Promise<CodexWakeupState>;
  clearHistory: () => Promise<void>;
}

const EMPTY_STATE: CodexWakeupState = {
  enabled: false,
  tasks: [],
  model_presets: [],
  model_preset_migrations: [],
};

let loadAllInFlight: Promise<void> | null = null;
// Sequence at dispatch, but advance each field's revision only on success.
// A failed write must not invalidate the initial snapshot or a previous save.
let requestSequence = 0;
let pendingSaves = 0;
let activeRun = 0;
let activeTest = 0;
let stateRevision = 0;
let runtimeRevision = 0;

function acceptChanges(revision: number, state?: CodexWakeupState, runtime?: CodexCliStatus) {
  const patch: Partial<CodexWakeupStoreState> = {};
  if (state && revision > stateRevision) {
    patch.state = state;
    stateRevision = revision;
  }
  if (runtime && revision > runtimeRevision) {
    patch.runtime = runtime;
    runtimeRevision = revision;
  }
  return patch;
}

export const useCodexWakeupStore = create<CodexWakeupStoreState>((set, get) => ({
  runtime: null,
  state: EMPTY_STATE,
  loading: false,
  saving: false,
  runningTaskId: null,
  testing: false,
  error: null,
  loadAll: async (refreshAfterPending = false): Promise<void> => {
    if (loadAllInFlight) {
      if (refreshAfterPending) {
        await loadAllInFlight;
        return get().loadAll();
      }
      return loadAllInFlight;
    }
    set((current) => ({
      loading: current.runtime === null && current.state.tasks.length === 0,
      error: null,
    }));
    const startStateRevision = stateRevision;
    const startRuntimeRevision = runtimeRevision;
    loadAllInFlight = (async () => {
      try {
        const overview = await codexWakeupService.getCodexWakeupOverview();
        set((current) => ({
          runtime: startRuntimeRevision === runtimeRevision ? overview.runtime : current.runtime,
          state: startStateRevision === stateRevision ? overview.state : current.state,
          loading: false,
        }));
      } catch (error) {
        set(startStateRevision === stateRevision && startRuntimeRevision === runtimeRevision
          ? { loading: false, error: String(error) } : { loading: false });
      } finally {
        loadAllInFlight = null;
      }
    })();
    return loadAllInFlight;
  },
  refreshRuntime: async (runtimeConfig) => {
    const revision = ++requestSequence;
    try {
      const runtime = runtimeConfig
        ? await codexWakeupService.updateCodexWakeupRuntimeConfig(
            runtimeConfig.codexCliPath,
            runtimeConfig.nodePath,
          )
        : await codexWakeupService.getCodexWakeupCliStatus();
      set(acceptChanges(revision, undefined, runtime));
    } catch (error) {
      if (revision > runtimeRevision) set({ error: String(error) });
      throw error;
    }
  },
  saveState: async (enabled, tasks, modelPresets) => {
    const revision = ++requestSequence;
    pendingSaves++;
    set({ saving: true, error: null });
    try {
      const currentMigrations = useCodexWakeupStore.getState().state.model_preset_migrations;
      const state = await codexWakeupService.saveCodexWakeupState(
        enabled,
        tasks,
        modelPresets,
        currentMigrations,
      );
      set(acceptChanges(revision, state));
      return state;
    } catch (error) {
      if (revision > stateRevision) set({ error: String(error) });
      throw error;
    } finally {
      set({ saving: --pendingSaves > 0 });
    }
  },
  runTask: async (taskId, runId) => {
    const revision = ++requestSequence;
    activeRun = revision;
    set({ runningTaskId: taskId, error: null });
    try {
      const result = await codexWakeupService.runCodexWakeupTask(taskId, runId);
      const [state, runtime] = await Promise.all([
        codexWakeupService.getCodexWakeupState(),
        codexWakeupService.getCodexWakeupCliStatus(),
      ]);
      set(acceptChanges(revision, state, runtime));
      return result;
    } catch (error) {
      if (activeRun === revision) set({ error: String(error) });
      throw error;
    } finally {
      if (activeRun === revision) set({ runningTaskId: null });
    }
  },
  runTest: async (
    accountIds,
    runId,
    prompt,
    model,
    modelDisplayName,
    modelReasoningEffort,
    cancelScopeId,
  ) => {
    const revision = ++requestSequence;
    activeTest = revision;
    set({ testing: true, error: null });
    try {
      const result = await codexWakeupService.testCodexWakeup(
        accountIds,
        runId,
        prompt,
        model,
        modelDisplayName,
        modelReasoningEffort,
        cancelScopeId,
      );
      const runtime = await codexWakeupService.getCodexWakeupCliStatus();
      set(acceptChanges(revision, undefined, runtime));
      return result;
    } catch (error) {
      if (activeTest === revision) set({ error: String(error) });
      throw error;
    } finally {
      if (activeTest === revision) set({ testing: false });
    }
  },
  cancelTestScope: async (cancelScopeId) => {
    await codexWakeupService.cancelCodexWakeupScope(cancelScopeId);
  },
  releaseTestScope: async (cancelScopeId) => {
    await codexWakeupService.releaseCodexWakeupScope(cancelScopeId);
  },
  cancelStaggerRound: async (taskId) => {
    const revision = ++requestSequence;
    pendingSaves++;
    set({ saving: true, error: null });
    try {
      const state = await codexWakeupService.cancelCodexWakeupStaggerRound(taskId);
      set(acceptChanges(revision, state));
      return state;
    } catch (error) {
      if (revision > stateRevision) set({ error: String(error) });
      throw error;
    } finally {
      set({ saving: --pendingSaves > 0 });
    }
  },
  clearHistory: async () => {
    set({ error: null });
    await codexWakeupService.clearCodexWakeupHistory();
  },
}));
