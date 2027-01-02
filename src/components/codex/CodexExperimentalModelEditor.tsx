import { DialogSurface } from '../DialogFrame';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';
import {
  ChevronDown,
  GripVertical,
  LockKeyhole,
  Plus,
  RotateCcw,
  Star,
  Trash2,
  X,
} from "lucide-react";
import {
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import type {
  CodexExperimentalModelDefinition,
  CodexReasoningEffort,
} from "../../types/codex";
import {
  insertModelsBySource,
  moveModel,
} from "../../utils/codexExperimentalModelOrder";
import {
  deriveAutoCompactTokenLimit,
  deriveAutoCompactTokenLimitInput,
  getCodexModelContextTemplate,
  validateModelContext,
} from "../../utils/codexModelContext";
import { getCodexBaseCatalogSource, getCodexModelReasoningEfforts } from "../../services/codexService";
import { CODEX_REASONING_EFFORT_ORDER, sortCodexReasoningEfforts, withSupportedReasoningEfforts } from "../../utils/codexModelConfig";
import { dropdownLayer, dropdownPlacement, type DropdownPlacement } from "../../utils/dropdownPlacement";
import { renderPlatformIcon } from "../../utils/platformMeta";
import { useEscCloseTopmost } from "../../hooks/useEscClose";
import { SingleSelectDropdown } from "../SingleSelectDropdown";
import { CodexModelConfigTransferModal } from "./CodexModelConfigTransferModal";
import { CodexProviderModelFetch } from "./CodexProviderModelFetch";
import "./CodexExperimentalModelEditor.css";

export interface CodexExperimentalModelSource {
  label: string;
  kind: "subscription" | "api" | "missing";
  managed?: boolean;
  platform?: "antigravity" | "workbuddy" | "codex";
}

function ModelSourceBadge({ source, className }: {
  source: CodexExperimentalModelSource;
  className: string;
}) {
  return (
    <span className={className} data-kind={source.kind} title={source.label}>
      {source.platform && renderPlatformIcon(source.platform, 14)}
      <span className="codex-experimental-model-source-label">{source.label}</span>
    </span>
  );
}

export interface CodexAvailableChannel {
  id: string;
  namespace: string;
  providerName: string;
  models: string[];
  discovery?: {
    accountId: string;
    baseUrl: string;
    apiKey: string;
    wireApi?: string;
    authScheme?: "x-api-key" | "bearer";
  };
}

interface CodexExperimentalModelEditorProps {
  instanceId?: string;
  models: CodexExperimentalModelDefinition[];
  defaultModelId?: string | null;
  resetModels?: CodexExperimentalModelDefinition[];
  resetDefaultModelId?: string | null;
  disabled?: boolean;
  mode?: "inline" | "summary";
  availableChannels?: CodexAvailableChannel[];
  resolveModelSource?: (modelId: string) => CodexExperimentalModelSource;
  onChange: (models: CodexExperimentalModelDefinition[]) => void;
  onDefaultModelChange?: (modelId: string | null) => void;
  onValidationChange?: (error: string | null) => void;
  onModelRemoved?: (removedModelId: string) => void;
  onModelAdded?: (addedModelId: string, discoveredRouteId?: string) => void;
}

// The managed catalog always restores its root Reserve entry. A provider's
// namespaced model with the same leaf name is still a regular editable row.
const isFixedReserve = (id: string) => id.trim().toLowerCase() === "gpt-reserve";

const INVALID_MODEL_ID_CHARACTER = /[^A-Za-z0-9._:/@+-]/;
function isValidModelId(modelId: string): boolean {
  return modelId.length > 0
    && modelId.length <= 128
    && !INVALID_MODEL_ID_CHARACTER.test(modelId)
    && !modelId.split("/").some((segment) => segment === "." || segment === "..");
}

const channelModelId = (namespace: string, model: string) => namespace ? `${namespace}/${model.trim()}` : model.trim();
const CONTEXT_PRESETS = {
  preset_516k: { context_window: 516000, auto_compact_token_limit: 464400 },
  preset_1m: { context_window: 1000000, auto_compact_token_limit: 900000 },
} as const;
/** 自定义上下文弹框的兜底值：官方基准档 272K（不是 1M）。 */
const DEFAULT_CONTEXT_DRAFT = {
  context_window: 272000,
  auto_compact_token_limit: 244800,
} as const;
type ContextPresetId = "default" | keyof typeof CONTEXT_PRESETS | "custom";

/** 压缩阈值留空时按上下文窗口的 90% 派生；上下文非法时回落 NaN 交给校验报错。 */
function resolveDraftAutoCompactTokenLimit(
  contextWindow: number,
  compactInput: string,
): number {
  const rawCompact = compactInput.trim();
  if (rawCompact !== "") return Number(rawCompact);
  if (!Number.isInteger(contextWindow) || contextWindow <= 0) return Number.NaN;
  return deriveAutoCompactTokenLimit(contextWindow);
}

interface CustomContextDraft {
  index: number;
  contextWindow: string;
  autoCompactTokenLimit: string;
}

interface CustomContextDialogProps {
  draft: CustomContextDraft;
  contextWindow: number;
  autoCompactTokenLimit: number;
  error: string | null;
  onContextWindowChange: (value: string) => void;
  onAutoCompactTokenLimitChange: (value: string) => void;
  onClose: () => void;
  onSave: () => void;
}

function CustomContextDialog({
  draft,
  contextWindow,
  autoCompactTokenLimit,
  error,
  onContextWindowChange,
  onAutoCompactTokenLimitChange,
  onClose,
  onSave,
}: CustomContextDialogProps) {
  const { t } = useTranslation();
  return createPortal(
    <div className="codex-experimental-model-custom-context-overlay">
      <DialogSurface onDismiss={onClose}
        className="codex-experimental-model-custom-context-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="codex-experimental-model-custom-context-title"
      >
        <div className="codex-experimental-model-custom-context-modal__header">
          <h3 id="codex-experimental-model-custom-context-title">
            {t(
              "codex.experimentalModelCatalog.models.contextCustomShort",
              "自定义",
            )}
            {" · "}
            {t(
              "codex.experimentalModelCatalog.models.contextConfig",
              "上下文与压缩",
            )}
          </h3>
          <button
            type="button"
            className="codex-experimental-model-manager-modal__close"
            onClick={onClose}
            aria-label={t("common.close", "关闭")}
          >
            <X size={16} />
          </button>
        </div>
        <div className="codex-experimental-model-custom-context-modal__body">
          <label>
            <span>
              {t(
                "codex.experimentalModelCatalog.models.contextWindow",
                "上下文窗口",
              )}
            </span>
            <input
              type="number"
              min="1"
              step="1"
              value={draft.contextWindow}
              onChange={(event) => onContextWindowChange(event.target.value)}
              className={
                !Number.isInteger(contextWindow) || contextWindow <= 0
                  ? "has-error"
                  : ""
              }
              autoFocus
            />
            {(!Number.isInteger(contextWindow) || contextWindow <= 0) && (
              <small className="codex-experimental-model-editor__error">
                {t(
                  "codex.experimentalModelCatalog.models.validation.contextWindow",
                  "上下文窗口必须是大于 0 的整数。",
                )}
              </small>
            )}
          </label>
          <label>
            <span>
              {t(
                "codex.experimentalModelCatalog.models.autoCompactLimit",
                "压缩阈值",
              )}
            </span>
            <input
              type="number"
              min="1"
              step="1"
              value={draft.autoCompactTokenLimit}
              onChange={(event) =>
                onAutoCompactTokenLimitChange(event.target.value)
              }
              className={
                !Number.isInteger(autoCompactTokenLimit) ||
                autoCompactTokenLimit <= 0 ||
                autoCompactTokenLimit >= contextWindow
                  ? "has-error"
                  : ""
              }
            />
            {(!Number.isInteger(autoCompactTokenLimit) ||
              autoCompactTokenLimit <= 0) && (
              <small className="codex-experimental-model-editor__error">
                {t(
                  "codex.experimentalModelCatalog.models.validation.autoCompact",
                  "压缩阈值必须是大于 0 的整数。",
                )}
              </small>
            )}
            {Number.isInteger(autoCompactTokenLimit) &&
              autoCompactTokenLimit > 0 &&
              autoCompactTokenLimit >= contextWindow && (
                <small className="codex-experimental-model-editor__error">
                  {t(
                    "codex.experimentalModelCatalog.models.validation.autoCompactRange",
                    "压缩阈值必须小于上下文窗口。",
                  )}
                </small>
              )}
          </label>
        </div>
        {error && (
          <p role="alert" className="codex-experimental-model-editor__error">
            {error}
          </p>
        )}
        <div className="codex-experimental-model-custom-context-modal__footer">
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            {t("common.cancel", "取消")}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={onSave}
            disabled={Boolean(error)}
          >
            {t("common.confirm", "确认")}
          </button>
        </div>
      </DialogSurface>
    </div>,
    document.body,
  );
}

function resolveContextPreset(
  model: CodexExperimentalModelDefinition,
): ContextPresetId {
  if (
    model.context_window === undefined &&
    model.auto_compact_token_limit === undefined
  ) {
    return "default";
  }
  if (
    model.context_window === CONTEXT_PRESETS.preset_516k.context_window &&
    model.auto_compact_token_limit ===
      CONTEXT_PRESETS.preset_516k.auto_compact_token_limit
  ) {
    return "preset_516k";
  }
  if (
    model.context_window === CONTEXT_PRESETS.preset_1m.context_window &&
    model.auto_compact_token_limit ===
      CONTEXT_PRESETS.preset_1m.auto_compact_token_limit
  ) {
    return "preset_1m";
  }
  return "custom";
}

export function validateCodexExperimentalModels(
  models: CodexExperimentalModelDefinition[],
  translate: (key: string, fallback?: string) => string,
  effectiveEfforts?: Record<string, CodexReasoningEffort[]>,
): string | null {
  if (models.length === 0) {
    return translate(
      "codex.experimentalModelCatalog.models.validation.required",
      "至少保留一个模型。",
    );
  }
  const seen = new Set<string>();
  for (const model of models) {
    const modelId = model.model_id;
    if (!isValidModelId(modelId)) {
      return translate(
        "codex.experimentalModelCatalog.models.validation.modelId",
        "模型 ID 只能包含字母、数字、点、横线、下划线、斜杠和冒号。",
      );
    }
    if (!model.display_name.trim() || model.display_name.trim().length > 100) {
      return translate(
        "codex.experimentalModelCatalog.models.validation.displayName",
        "请输入不超过 100 个字符的展示名。",
      );
    }
    const key = modelId.toLowerCase();
    if (seen.has(key)) {
      return translate(
        "codex.experimentalModelCatalog.models.validation.duplicate",
        "模型 ID 不能重复。",
      );
    }
    const contextError = validateModelContext(model);
    if (contextError) return translate(contextError, contextError);
    const efforts = effectiveEfforts?.[model.model_id] ?? model.reasoning_efforts;
    if (model.default_reasoning_effort && efforts && !efforts.includes(model.default_reasoning_effort)) {
      return translate("codex.experimentalModels.defaultReasoningInvalid", "默认推理档位必须属于当前支持的档位。");
    }
    if (model.ultra_reasoning_effort && (model.ultra_reasoning_effort === "ultra"
      || (efforts && (!efforts.includes("ultra") || !efforts.includes(model.ultra_reasoning_effort))))) {
      return translate("codex.experimentalModels.ultraReasoningInvalid");
    }
    seen.add(key);
  }
  return null;
}

function nextModelDefinition(
  models: CodexExperimentalModelDefinition[],
): CodexExperimentalModelDefinition {
  const existing = new Set(
    models.map((model) => model.model_id.trim().toLowerCase()),
  );
  let suffix = 1;
  while (existing.has(`custom-model${suffix}`)) suffix += 1;
  return {
    model_id: `custom-model${suffix}`,
    display_name: `Custom Model ${suffix}`,
  };
}

export function CodexExperimentalModelEditor({
  instanceId = "__default__",
  models,
  defaultModelId = null,
  resetModels = [],
  resetDefaultModelId = null,
  disabled = false,
  mode = "summary",
  availableChannels,
  resolveModelSource,
  onChange: onModelsChange,
  onDefaultModelChange,
  onValidationChange,
  onModelRemoved,
  onModelAdded,
}: CodexExperimentalModelEditorProps) {
  const { t } = useTranslation();
  // Editor identity is independent of editable IDs and list positions.
  const rowKeys = useRef(new WeakMap<CodexExperimentalModelDefinition, number>());
  const nextRowKey = useRef(0);
  const rowKey = (model: CodexExperimentalModelDefinition) => {
    let key = rowKeys.current.get(model);
    if (key === undefined) {
      key = nextRowKey.current++;
      rowKeys.current.set(model, key);
    }
    return key;
  };
  const onChange = (nextModels: CodexExperimentalModelDefinition[]) => {
    const assignedKeys = new Set(
      nextModels.map((model) => rowKeys.current.get(model)).filter((key) => key !== undefined),
    );
    for (const model of nextModels) {
      if (rowKeys.current.has(model)) continue;
      const previous = models.find(
        (item) => item.model_id === model.model_id && !assignedKeys.has(rowKey(item)),
      );
      if (previous) {
        const key = rowKey(previous);
        rowKeys.current.set(model, key);
        assignedKeys.add(key);
      }
    }
    onModelsChange(nextModels);
  };
  const [managerOpen, setManagerOpen] = useState(false);
  const [usesEmbeddedCatalog, setUsesEmbeddedCatalog] = useState(false);
  useEffect(() => {
    let cancelled = false;
    void getCodexBaseCatalogSource().then((source) => {
      if (!cancelled) setUsesEmbeddedCatalog(source === "embedded");
    }).catch((error) => console.warn("[Codex] Failed to read base model catalog source:", error));
    return () => { cancelled = true; };
  }, []);
  const [transferOpen, setTransferOpen] = useState(false);
  const [effectiveEfforts, setEffectiveEfforts] = useState<Record<string, CodexReasoningEffort[]>>({});
  const [reasoningLoadFailed, setReasoningLoadFailed] = useState(false);
  const [reasoningReload, setReasoningReload] = useState(0);
  const modelsRef = useRef(models);
  modelsRef.current = models;
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const reasoningRequestKey = JSON.stringify(models.map((model) => ({
    model_id: model.model_id, display_name: model.display_name, reasoning_efforts: model.reasoning_efforts,
  })));
  useEffect(() => {
    let cancelled = false;
    setReasoningLoadFailed(false);
    void getCodexModelReasoningEfforts(JSON.parse(reasoningRequestKey), instanceId).then((result) => {
      if (cancelled) return;
      setEffectiveEfforts(result);
      const latest = modelsRef.current;
      const next = latest.map((model) => {
        const efforts = result[model.model_id];
        return model.default_reasoning_effort && efforts && !efforts.includes(model.default_reasoning_effort)
          ? { ...model, default_reasoning_effort: undefined } : model;
      });
      if (next.some((model, index) => model !== latest[index])) onChangeRef.current(next);
    }).catch(() => { if (!cancelled) setReasoningLoadFailed(true); });
    return () => { cancelled = true; };
  }, [reasoningRequestKey, reasoningReload, instanceId]);
  const [openReasoningIndex, setOpenReasoningIndex] = useState<number | null>(
    null,
  );
  const [openContextIndex, setOpenContextIndex] = useState<number | null>(null);
  const [customContextDraft, setCustomContextDraft] =
    useState<CustomContextDraft | null>(null);
  const [addMenuOpen, setAddMenuOpen] = useState(false);
  const [discoveredChannels, setDiscoveredChannels] = useState<Record<string, { source: string; models: string[] }>>({});
  const [draggingModelId, setDraggingModelId] = useState<string | null>(null);
  const [channelSearchQuery, setChannelSearchQuery] = useState("");
  const addMenuRef = useRef<HTMLDivElement | null>(null);
  const pickerTriggerRef = useRef<HTMLButtonElement | null>(null);
  const pickerMenuRef = useRef<HTMLDivElement | null>(null);
  const [pickerMenuStyle, setPickerMenuStyle] = useState<DropdownPlacement | null>(null);
  const pickerOpen = !disabled && (mode === "inline" || managerOpen)
    && (openReasoningIndex !== null || openContextIndex !== null);
  const closePicker = (restoreFocus = true) => {
    setOpenReasoningIndex(null);
    setOpenContextIndex(null);
    if (restoreFocus) pickerTriggerRef.current?.focus();
  };
  const focusPickerSelection = () => {
    (pickerMenuRef.current?.querySelector<HTMLElement>('[aria-selected="true"]')
      ?? pickerMenuRef.current?.querySelector<HTMLElement>('[role="option"]'))?.focus();
  };
  const openPicker = (kind: "reasoning" | "context", index: number) => {
    if ((kind === "reasoning" ? openReasoningIndex : openContextIndex) === index) {
      focusPickerSelection();
      return;
    }
    setPickerMenuStyle(null);
    setOpenReasoningIndex(kind === "reasoning" ? index : null);
    setOpenContextIndex(kind === "context" ? index : null);
  };
  const handlePickerKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Tab") {
      event.preventDefault();
      closePicker();
      return;
    }
    const items = Array.from(pickerMenuRef.current?.querySelectorAll<HTMLElement>('[role="option"]') ?? []);
    if (!items.length) return;
    const index = items.indexOf(document.activeElement as HTMLElement);
    const next = event.key === "Home" ? 0 : event.key === "End" ? items.length - 1
      : event.key === "ArrowDown" ? (index + 1) % items.length
      : event.key === "ArrowUp" ? (index - 1 + items.length) % items.length : -1;
    if (next >= 0) {
      event.preventDefault();
      items[next].focus();
    }
  };
  useEscCloseTopmost(pickerOpen, closePicker, pickerMenuRef);
  useEffect(() => {
    if (!pickerOpen || !pickerMenuStyle) return;
    focusPickerSelection();
  }, [pickerOpen, openReasoningIndex, openContextIndex, Boolean(pickerMenuStyle)]);
  useEffect(() => {
    if (!disabled && (mode === "inline" || managerOpen)) return;
    setOpenReasoningIndex(null);
    setOpenContextIndex(null);
  }, [disabled, mode, managerOpen]);

  useEffect(() => {
    if (!addMenuOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (addMenuRef.current && !containsWithScrollbar(addMenuRef.current, target)) {
        setAddMenuOpen(false);
      }
    };
    document.addEventListener("pointerdown", handlePointerDown);
    return () => document.removeEventListener("pointerdown", handlePointerDown);
  }, [addMenuOpen]);

  useEffect(() => {
    if (!pickerOpen) return;
    const updateMenuPosition = (event?: Event) => {
      const target = event?.target;
      if (event?.type === "scroll" && target instanceof Node && containsWithScrollbar(pickerMenuRef.current, target)) return;
      const trigger = pickerTriggerRef.current;
      if (!trigger) return;
      const layers: string[] = [];
      for (let ancestor: Element | null = trigger; ancestor; ancestor = ancestor.parentElement) {
        layers.push(window.getComputedStyle(ancestor).zIndex);
      }
      const nextStyle = dropdownPlacement(trigger.getBoundingClientRect(),
        { width: window.innerWidth, height: window.innerHeight }, "down", 180, 280, dropdownLayer(layers));
      setPickerMenuStyle((previous) => previous && previous.top === nextStyle.top && previous.bottom === nextStyle.bottom
        && previous.left === nextStyle.left && previous.width === nextStyle.width && previous.maxHeight === nextStyle.maxHeight
        && previous.zIndex === nextStyle.zIndex ? previous : nextStyle);
    };
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (containsWithScrollbar(pickerTriggerRef.current, target) || containsWithScrollbar(pickerMenuRef.current, target)) return;
      closePicker(false);
    };
    updateMenuPosition();
    document.addEventListener("pointerdown", handlePointerDown);
    window.addEventListener("resize", updateMenuPosition);
    window.addEventListener("scroll", updateMenuPosition, true);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      window.removeEventListener("resize", updateMenuPosition);
      window.removeEventListener("scroll", updateMenuPosition, true);
    };
  }, [openReasoningIndex, openContextIndex, managerOpen, pickerOpen]);

  useEffect(() => {
    if (draggingModelId === null) return;
    const handleMouseUp = () => setDraggingModelId(null);
    window.addEventListener("mouseup", handleMouseUp);
    return () => window.removeEventListener("mouseup", handleMouseUp);
  }, [draggingModelId]);

  const existingModelIds = useMemo(
    () => new Set(models.map((m) => m.model_id.trim().toLowerCase())),
    [models],
  );
  const catalogAdditions = useMemo(() => {
    const seen = new Set(existingModelIds);
    return resetModels.filter((model) => {
      const id = model.model_id.trim().toLowerCase();
      if (!id || seen.has(id)) return false;
      seen.add(id);
      return true;
    });
  }, [existingModelIds, resetModels]);
  const hasAddChoices = catalogAdditions.length > 0 || Boolean(availableChannels?.length);
  const catalogQuery = channelSearchQuery.trim().toLowerCase();
  const visibleCatalogAdditions = catalogAdditions.filter((model) =>
    model.model_id.toLowerCase().includes(catalogQuery) || model.display_name?.toLowerCase().includes(catalogQuery),
  );

  const resetAvailable = resetModels.length > 0;
  const isResetState = useMemo(
    () =>
      resetAvailable &&
      JSON.stringify(models) === JSON.stringify(resetModels) &&
      (defaultModelId ?? null) === (resetDefaultModelId ?? null),
    [defaultModelId, models, resetAvailable, resetDefaultModelId, resetModels],
  );

  const handleResetModels = () => {
    if (disabled || !resetAvailable || isResetState) return;
    const currentIds = new Set(
      models.map((model) => model.model_id.trim().toLowerCase()),
    );
    const resetIds = new Set(
      resetModels.map((model) => model.model_id.trim().toLowerCase()),
    );
    models.forEach((model) => {
      if (!resetIds.has(model.model_id.trim().toLowerCase())) {
        onModelRemoved?.(model.model_id);
      }
    });
    resetModels.forEach((model) => {
      if (!currentIds.has(model.model_id.trim().toLowerCase())) {
        onModelAdded?.(model.model_id);
      }
    });
    onChange(
      resetModels.map((model) => ({
        ...model,
        reasoning_efforts: model.reasoning_efforts
          ? [...model.reasoning_efforts]
          : undefined,
      })),
    );
    onDefaultModelChange?.(resetDefaultModelId);
    setAddMenuOpen(false);
    setOpenReasoningIndex(null);
    setOpenContextIndex(null);
    setCustomContextDraft(null);
  };

  const handleReorderDragStart = (
    event: ReactMouseEvent,
    modelId: string,
  ) => {
    if (disabled || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    setDraggingModelId(modelId);
  };

  const handleReorderDragMove = (targetIndex: number) => {
    if (disabled || draggingModelId === null) return;
    const from = models.findIndex((item) => item.model_id === draggingModelId);
    if (from < 0 || from === targetIndex) return;
    onChange(moveModel(models, from, targetIndex));
  };

  const handleAddBlankModel = () => {
    const newModel = nextModelDefinition(models);
    onChange(
      insertModelsBySource(models, [newModel], resolveModelSource),
    );
    onModelAdded?.(newModel.model_id);
    setAddMenuOpen(false);
  };

  const appendCatalogModels = (additions: CodexExperimentalModelDefinition[]) => {
    if (disabled || additions.length === 0) return;
    onChange([...models, ...additions]);
    additions.forEach((model) => onModelAdded?.(model.model_id));
    if (additions.length === catalogAdditions.length && !availableChannels?.length) {
      setAddMenuOpen(false);
    }
  };

  const handleToggleChannelModel = (namespace: string, upstreamModel: string, discoveredRouteId?: string) => {
    const modelId = channelModelId(namespace, upstreamModel);
    const isAdded = existingModelIds.has(modelId.toLowerCase());

    if (isAdded) {
      if (models.length <= 1 || isFixedReserve(modelId)) return;
      onChange(
        models.filter(
          (m) => m.model_id.trim().toLowerCase() !== modelId.toLowerCase(),
        ),
      );
      if (defaultModelId === modelId) {
        onDefaultModelChange?.(null);
      }
      if (namespace) onModelRemoved?.(modelId);
    } else {
      const displayName = namespace ? `${namespace} / ${upstreamModel.trim()}` : modelId;
      onChange(
        insertModelsBySource(
          models,
          [{ model_id: modelId, display_name: displayName }],
          resolveModelSource,
        ),
      );
      if (namespace) onModelAdded?.(modelId, discoveredRouteId);
    }
  };

  const handleAddAllChannelModels = (channel: CodexAvailableChannel, channelModels: string[]) => {
    const toAdd: CodexExperimentalModelDefinition[] = [];
    const seen = new Set(existingModelIds);
    const configured = new Set(channel.models.map((model) => model.toLowerCase()));
    for (const upstreamModel of channelModels) {
      const modelId = channelModelId(channel.namespace, upstreamModel);
      if (seen.has(modelId.toLowerCase())) continue;
      seen.add(modelId.toLowerCase());
      toAdd.push({
        model_id: modelId,
        display_name: channel.namespace ? `${channel.namespace} / ${upstreamModel.trim()}` : modelId,
      });
      if (channel.namespace) onModelAdded?.(modelId, configured.has(upstreamModel.toLowerCase()) ? undefined : channel.id);
    }
    if (toAdd.length > 0) {
      onChange(insertModelsBySource(models, toAdd, resolveModelSource));
    }
  };

  const handleRemoveAllChannelModels = (namespace: string, channelModels: string[]) => {
    const targetIds = new Set(
      channelModels.map((m) => channelModelId(namespace, m).toLowerCase()).filter(id => !isFixedReserve(id)),
    );
    const remaining = models.filter(
      (m) => !targetIds.has(m.model_id.trim().toLowerCase()),
    );
    if (remaining.length === 0 || remaining.length === models.length) return;

    for (const upstream of channelModels) {
      const fullId = channelModelId(namespace, upstream);
      if (namespace && existingModelIds.has(fullId.toLowerCase())) {
        onModelRemoved?.(fullId);
      }
    }
    if (defaultModelId && targetIds.has(defaultModelId.toLowerCase())) {
      onDefaultModelChange?.(null);
    }
    onChange(remaining);
  };

  const rowErrors = useMemo(() => {
    const counts = new Map<string, number>();
    models.forEach((model) => {
      const key = model.model_id.trim().toLowerCase();
      if (key) counts.set(key, (counts.get(key) ?? 0) + 1);
    });
    return models.map((model) => {
      const modelId = model.model_id;
      return {
        modelId:
          !isValidModelId(modelId)
            ? t(
                "codex.experimentalModelCatalog.models.validation.modelId",
                "模型 ID 只能包含字母、数字、点、横线、下划线、斜杠和冒号。",
              )
            : counts.get(modelId.toLowerCase())! > 1
              ? t(
                  "codex.experimentalModelCatalog.models.validation.duplicate",
                  "模型 ID 不能重复。",
                )
              : null,
        displayName:
          !model.display_name.trim() || model.display_name.trim().length > 100
            ? t(
                "codex.experimentalModelCatalog.models.validation.displayName",
                "请输入不超过 100 个字符的展示名。",
              )
            : null,
        context: (() => {
          const error = validateModelContext(model);
          return error ? t(error, error) : null;
        })(),
      };
    });
  }, [models, t]);

  const validationError = validateCodexExperimentalModels(
    models,
    (key, fallback) => fallback === undefined ? t(key) : t(key, fallback),
    effectiveEfforts,
  );
  useEffect(() => {
    onValidationChange?.(validationError);
  }, [onValidationChange, validationError]);

  const updateModel = (
    index: number,
    field: keyof CodexExperimentalModelDefinition,
    value: string,
  ) => {
    const previous = models[index];
    onChange(
      models.map((model, modelIndex) => {
        if (modelIndex !== index) return model;
        const updated = { ...model, [field]: value };
        rowKeys.current.set(updated, rowKey(model));
        return updated;
      }),
    );
    if (field === "model_id" && defaultModelId === previous?.model_id) {
      onDefaultModelChange?.(value.trim() || null);
    }
  };

  const reasoningLabel = (effort: CodexReasoningEffort) =>
    t(`codex.wakeup.reasoningEfforts.${effort}`, effort.toUpperCase());

  const updateReasoningEfforts = (
    index: number,
    effort: CodexReasoningEffort | "official",
  ) => {
    onChange(
      models.map((model, modelIndex) => {
        if (modelIndex !== index) return model;
        if (effort === "official") {
          // The capability read below retains valid explicit defaults and clears unsupported ones.
          return { ...model, reasoning_efforts: undefined };
        }
        const current = model.reasoning_efforts ?? [];
        if (current.includes(effort)) {
          if (current.length === 1) return model;
          return withSupportedReasoningEfforts(model, current.filter((item) => item !== effort));
        }
        return withSupportedReasoningEfforts(model, [...current, effort]);
      }),
    );
    if (effort === "official") closePicker();
  };

  const applyContextPreset = (
    index: number,
    preset: Exclude<ContextPresetId, "custom">,
  ) => {
    onChange(
      models.map((model, modelIndex) => {
        if (modelIndex !== index) return model;
        if (preset === "default") {
          const {
            context_window: _context,
            auto_compact_token_limit: _compact,
            ...rest
          } = model;
          return rest;
        }
        return { ...model, ...CONTEXT_PRESETS[preset] };
      }),
    );
    closePicker();
  };

  const openCustomContextEditor = (index: number) => {
    const model = models[index];
    const template = model.context_window == null ? getCodexModelContextTemplate(model.model_id) : undefined;
    closePicker();
    const contextWindow =
      model.context_window ?? template?.context_window ?? DEFAULT_CONTEXT_DRAFT.context_window;
    setCustomContextDraft({
      index,
      contextWindow: String(contextWindow),
      // 已保存值优先；无覆盖时读取模板，压缩阈值缺失时按窗口的 90% 派生。
      autoCompactTokenLimit: String(
        model.auto_compact_token_limit ??
          (model.context_window == null ? template?.auto_compact_token_limit : undefined) ??
          (deriveAutoCompactTokenLimitInput(String(contextWindow)) ||
            DEFAULT_CONTEXT_DRAFT.auto_compact_token_limit),
      ),
    });
  };

  const customContextWindow = customContextDraft
    ? Number(customContextDraft.contextWindow.trim())
    : Number.NaN;
  const customAutoCompactTokenLimit = customContextDraft
    ? resolveDraftAutoCompactTokenLimit(
        customContextWindow,
        customContextDraft.autoCompactTokenLimit,
      )
    : Number.NaN;
  const customContextError = customContextDraft
    ? validateModelContext({
        context_window: customContextWindow,
        auto_compact_token_limit: customAutoCompactTokenLimit,
      })
    : null;
  const customContextErrorText = customContextError
    ? t(customContextError, customContextError)
    : null;

  const saveCustomContext = () => {
    if (!customContextDraft || customContextError) return;
    onChange(
      models.map((model, index) =>
        index === customContextDraft.index
          ? {
              ...model,
              context_window: customContextWindow,
              auto_compact_token_limit: customAutoCompactTokenLimit,
            }
          : model,
      ),
    );
    setCustomContextDraft(null);
  };

  /** 只改上下文时联动派生压缩阈值，用户显式填过的值保持不变。 */
  const handleCustomContextWindowChange = (value: string) => {
    setCustomContextDraft((current) => {
      if (!current) return current;
      const nextCompactLimit =
        current.autoCompactTokenLimit.trim() === "" ||
        current.autoCompactTokenLimit ===
          deriveAutoCompactTokenLimitInput(current.contextWindow)
          ? deriveAutoCompactTokenLimitInput(value)
          : current.autoCompactTokenLimit;
      return {
        ...current,
        contextWindow: value,
        autoCompactTokenLimit: nextCompactLimit,
      };
    });
  };

  /** 不允许压缩阈值留空：清空后回落为按 90% 派生的值。 */
  const handleCustomAutoCompactTokenLimitChange = (value: string) => {
    setCustomContextDraft((current) => {
      if (!current) return current;
      return {
        ...current,
        autoCompactTokenLimit:
          value.trim() === ""
            ? deriveAutoCompactTokenLimitInput(current.contextWindow)
            : value,
      };
    });
  };

  const formatTokenSize = (value?: number) => {
    if (value === undefined) {
      return t(
        "codex.experimentalModelCatalog.models.contextDefault",
        "跟随模型",
      );
    }
    if (value === 1_000_000) return "1M";
    if (value % 1_000 === 0) return `${value / 1_000}K`;
    return value.toLocaleString();
  };

  const contextLabel = (model: CodexExperimentalModelDefinition) => {
    const preset = resolveContextPreset(model);
    if (preset === "default") {
      return t(
        "codex.experimentalModelCatalog.models.contextDefault",
        "跟随模型",
      );
    }
    if (preset === "preset_516k") return "516K/464K";
    if (preset === "preset_1m") return "1M/900K";
    return `${formatTokenSize(model.context_window)}/${formatTokenSize(
      model.auto_compact_token_limit,
    )}`;
  };

  const showModelSource = Boolean(resolveModelSource);
  const transferButton = <button type="button" className="btn btn-secondary codex-experimental-model-transfer-btn"
    onClick={() => setTransferOpen(true)} disabled={disabled}>{t("codex.modelConfig.transfer")}</button>;
  const transferDialog = transferOpen && <CodexModelConfigTransferModal instanceId={instanceId}
    onClose={() => setTransferOpen(false)} onImported={(nextModels, nextDefaultId) => {
      const previousIds = new Set(models.map((model) => model.model_id.toLowerCase()));
      const nextIds = new Set(nextModels.map((model) => model.model_id.toLowerCase()));
      models.filter((model) => !nextIds.has(model.model_id.toLowerCase())).forEach((model) => onModelRemoved?.(model.model_id));
      nextModels.filter((model) => !previousIds.has(model.model_id.toLowerCase())).forEach((model) => onModelAdded?.(model.model_id));
      onChange(nextModels); onDefaultModelChange?.(nextDefaultId);
    }} />;

  const embeddedCatalogNotice = usesEmbeddedCatalog && (
    <p className="codex-experimental-model-editor__hint">
      {t("codex.experimentalModelCatalog.models.embeddedFallback")}
    </p>
  );
  const editorContent = (
    <div className="codex-experimental-model-editor">
      <div className="codex-experimental-model-editor__header">
        {mode === "inline" && <span>{t("codex.experimentalModelCatalog.models.title")}</span>}
        <div className="codex-experimental-model-editor__header-actions">
          {transferButton}
          {resetAvailable && (
            <button
              type="button"
              className="codex-experimental-model-editor__reset-btn"
              onClick={handleResetModels}
              disabled={disabled || isResetState}
              title={t(
                "codex.experimentalModelCatalog.models.resetDefaults",
                "恢复默认",
              )}
            >
              <RotateCcw size={14} />
              <span>
                {t(
                  "codex.experimentalModelCatalog.models.resetDefaults",
                  "恢复默认",
                )}
              </span>
            </button>
          )}
          <div className="codex-experimental-model-editor__add-wrap" ref={addMenuRef}>
          <button
            type="button"
            className="codex-experimental-model-editor__add-btn"
            onClick={() => {
              if (hasAddChoices) {
                setAddMenuOpen((prev) => !prev);
              } else {
                handleAddBlankModel();
              }
            }}
            disabled={disabled}
            title={t("codex.experimentalModelCatalog.models.add", "添加模型")}
            aria-expanded={addMenuOpen}
          >
            <Plus size={14} />
            <span>{t("codex.experimentalModelCatalog.models.add", "添加模型")}</span>
            {hasAddChoices && (
              <ChevronDown size={13} className={addMenuOpen ? "is-open" : undefined} />
            )}
          </button>

          {addMenuOpen && (
            <div className="codex-experimental-model-editor__add-menu">
              <div className="codex-experimental-model-editor__add-menu-search">
                <input
                  type="text"
                  placeholder={t("common.search", "搜索渠道或模型...")}
                  value={channelSearchQuery}
                  onChange={(e) => setChannelSearchQuery(e.target.value)}
                  autoFocus
                />
              </div>

              <div className="codex-experimental-model-editor__add-menu-list">
                <button
                  type="button"
                  className="codex-experimental-model-editor__add-menu-item is-blank"
                  onClick={handleAddBlankModel}
                >
                  <Plus size={14} />
                  <span>{t("codex.experimentalModelCatalog.models.addCustomBlank")}</span>
                </button>

                {visibleCatalogAdditions.length > 0 && (
                  <div className="codex-experimental-model-editor__channel-group">
                    <div className="codex-experimental-model-editor__channel-head">
                      <span className="codex-experimental-model-editor__channel-title">
                        {t("codex.apiService.compat.modelCatalogLabel")}
                      </span>
                      <button
                        type="button"
                        className="codex-experimental-model-editor__channel-add-all"
                        disabled={disabled}
                        onClick={() => appendCatalogModels(visibleCatalogAdditions)}
                      >
                        {t("codex.experimentalModelCatalog.models.addAll", { count: visibleCatalogAdditions.length })}
                      </button>
                    </div>
                    {visibleCatalogAdditions.map((model) => (
                      <button
                        type="button"
                        key={model.model_id}
                        className="codex-experimental-model-editor__add-menu-item"
                        disabled={disabled}
                        onClick={() => appendCatalogModels([model])}
                        title={t("codex.experimentalModelCatalog.models.add")}
                      >
                        <span className="codex-experimental-model-editor__menu-model-id">{model.model_id}</span>
                        <span className="codex-experimental-model-editor__menu-status">{t("common.add")}</span>
                      </button>
                    ))}
                  </div>
                )}

                {availableChannels?.map((channel) => {
                  const query = catalogQuery;
                  const source = JSON.stringify(channel.discovery);
                  const result = discoveredChannels[channel.id];
                  const configured = new Set(channel.models.map((model) => model.toLowerCase()));
                  const fetched = result?.source === source && channel.discovery ? result.models : [];
                  const channelModels = [...channel.models, ...fetched.filter((model) => !configured.has(model.toLowerCase()))];
                  const channelMatches = channel.namespace.toLowerCase().includes(query) || channel.providerName.toLowerCase().includes(query);
                  const filtered = channelMatches ? channelModels : channelModels.filter((model) => model.toLowerCase().includes(query));

                  if (!channelMatches && filtered.length === 0) return null;

                  const unaddedModels = channelModels.filter(
                    (m) => !existingModelIds.has(channelModelId(channel.namespace, m).toLowerCase()),
                  );
                  const allAdded = unaddedModels.length === 0;
                  const onlyFixed = allAdded && channelModels.every(id => isFixedReserve(channelModelId(channel.namespace, id)));

                  return (
                    <div className="codex-experimental-model-editor__channel-group" key={channel.id}>
                      <div className="codex-experimental-model-editor__channel-head">
                        <span className="codex-experimental-model-editor__channel-title">
                          {channel.namespace && <span className="codex-experimental-model-editor__channel-ns">{channel.namespace}/</span>}
                          <span className="codex-experimental-model-editor__channel-name">{channel.providerName}</span>
                        </span>
                        {channelModels.length === 0 ? null : allAdded ? (
                          <button
                            type="button"
                            className="codex-experimental-model-editor__channel-add-all is-remove"
                            disabled={onlyFixed}
                            title={onlyFixed ? t("codex.experimentalModels.reserveFixed") : undefined}
                            onClick={() => handleRemoveAllChannelModels(channel.namespace, channelModels)}
                          >
                            {t("common.clearAll", "全部取消")}
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="codex-experimental-model-editor__channel-add-all"
                            onClick={() => handleAddAllChannelModels(channel, unaddedModels)}
                          >
                            {t("codex.experimentalModelCatalog.models.addAll", {
                              count: unaddedModels.length,
                            })}
                          </button>
                        )}
                      </div>

                      {channel.discovery && (
                        <CodexProviderModelFetch
                          {...channel.discovery}
                          disabled={disabled}
                          onModels={(ids) => setDiscoveredChannels((current) => ({
                            ...current,
                            [channel.id]: {
                              source,
                              models: Array.from(new Map(ids.filter((id) => isValidModelId(id) && isValidModelId(channelModelId(channel.namespace, id)))
                                .map((id) => [id.toLowerCase(), id])).values()),
                            },
                          }))}
                        />
                      )}

                      {filtered.map((upstreamModel) => {
                        const fullId = channelModelId(channel.namespace, upstreamModel);
                        const isAdded = existingModelIds.has(fullId.toLowerCase());
                        const fixed = isAdded && isFixedReserve(fullId);
                        return (
                          <button
                            type="button"
                            key={fullId}
                            className={`codex-experimental-model-editor__add-menu-item${
                              isAdded ? " is-added" : ""
                            }`}
                            onClick={() => handleToggleChannelModel(channel.namespace, upstreamModel,
                              configured.has(upstreamModel.toLowerCase()) ? undefined : channel.id)}
                            disabled={fixed}
                            title={fixed ? t("codex.experimentalModels.reserveFixed")
                              : isAdded ? t("codex.experimentalModelCatalog.models.remove") : t("codex.experimentalModelCatalog.models.add")}
                          >
                            <span className="codex-experimental-model-editor__menu-item-left">
                              <span className="codex-experimental-model-editor__menu-checkbox">
                                {isAdded ? "✓" : ""}
                              </span>
                              <span className="codex-experimental-model-editor__menu-model-id">{fullId}</span>
                            </span>
                            <span className="codex-experimental-model-editor__menu-status">
                              {isAdded ? t("codex.experimentalModelCatalog.models.added") : t("common.add", "+ 添加")}
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  );
                })}
              </div>
            </div>
          )}
          </div>
        </div>
      </div>
      {reasoningLoadFailed && <div className="codex-experimental-model-editor__error" role="alert">
        {t("codex.modelConfig.errors.read")}{" "}
        <button type="button" className="btn btn-secondary" onClick={() => setReasoningReload((value) => value + 1)}>{t("common.retry")}</button>
      </div>}

      <div
        className={`codex-experimental-model-editor__list${draggingModelId ? " is-sorting" : ""}`}
        tabIndex={0}
        role="region"
        aria-label={t("codex.experimentalModelCatalog.models.title")}
      >
        <div
          className={`codex-experimental-model-editor__table-head${
            showModelSource ? " has-source" : ""
          }`}
          aria-hidden="true"
        >
          <span className="codex-experimental-model-editor__drag-head" />
          <span>
            {t("codex.experimentalModelCatalog.models.modelId", "模型 ID")}
          </span>
          <span>
            {t("codex.experimentalModelCatalog.models.displayName", "展示名")}
          </span>
          {showModelSource && (
            <span>{t("codex.experimentalModelCatalog.models.source")}</span>
          )}
          <span>
            {t("codex.experimentalModelCatalog.models.reasoning", "推理强度")}
          </span>
          <span title={t("codex.experimentalModels.defaultReasoning")}>{t("codex.experimentalModels.defaultReasoning")}</span>
          <span title={t("codex.experimentalModels.ultraReasoning")}>{t("codex.experimentalModels.ultraReasoning")}</span>
          <span>
            {t(
              "codex.experimentalModelCatalog.models.contextConfig",
              "上下文与压缩",
            )}
          </span>
          <span>
            {t("codex.experimentalModelCatalog.models.operation", "操作")}
          </span>
        </div>
        {models.map((model, index) => {
          const source = resolveModelSource?.(model.model_id);
          const fixed = isFixedReserve(model.model_id);
          const removalLabel = fixed ? t("codex.experimentalModels.reserveFixed")
            : t("codex.experimentalModelCatalog.models.remove");
          const supportedEfforts = effectiveEfforts[model.model_id];
          const supportsUltra = supportedEfforts?.includes("ultra");
          return (
          <div
            className={`codex-experimental-model-editor__row${
              draggingModelId === model.model_id ? " is-dragging" : ""
            }`}
            key={rowKey(model)}
            onMouseEnter={() => handleReorderDragMove(index)}
          >
            <div
              className={`codex-experimental-model-editor__fields${
                showModelSource ? " has-source" : ""
              }`}
            >
              <button
                type="button"
                className="codex-experimental-model-editor__drag-handle"
                disabled={disabled}
                onMouseDown={(event) =>
                  handleReorderDragStart(event, model.model_id)
                }
                title={t(
                  "platformLayout.dragHandleLabel",
                  "拖动排序",
                )}
                aria-label={t(
                  "platformLayout.dragHandleLabel",
                  "拖动排序",
                )}
              >
                <GripVertical size={12} strokeWidth={1.75} />
              </button>
              <label>
                <span>
                  {t(
                    "codex.experimentalModelCatalog.models.modelId",
                    "模型 ID",
                  )}
                </span>
                <input
                  type="text"
                  value={model.model_id}
                  onChange={(event) =>
                    updateModel(index, "model_id", event.target.value)
                  }
                  disabled={disabled || Boolean(source?.managed)}
                  className={rowErrors[index]?.modelId ? "has-error" : ""}
                  placeholder="custom-model"
                />
                {rowErrors[index]?.modelId && (
                  <small className="codex-experimental-model-editor__error">
                    {rowErrors[index].modelId}
                  </small>
                )}
              </label>
              <label>
                <span>
                  {t(
                    "codex.experimentalModelCatalog.models.displayName",
                    "展示名",
                  )}
                </span>
                <input
                  type="text"
                  value={model.display_name}
                  onChange={(event) =>
                    updateModel(index, "display_name", event.target.value)
                  }
                  disabled={disabled}
                  className={rowErrors[index]?.displayName ? "has-error" : ""}
                  placeholder="Custom Model"
                />
                {rowErrors[index]?.displayName && (
                  <small className="codex-experimental-model-editor__error">
                    {rowErrors[index].displayName}
                  </small>
                )}
              </label>
              {showModelSource && (
                <div className="codex-experimental-model-editor__source">
                  <span className="codex-experimental-model-editor__field-label">
                    {t("codex.experimentalModelCatalog.models.source")}
                  </span>
                  {source && <ModelSourceBadge
                    className="codex-experimental-model-editor__source-badge"
                    source={source}
                  />}
                </div>
              )}
              <div
                className="codex-experimental-model-editor__reasoning"
              >
                <span className="codex-experimental-model-editor__field-label">
                  {t(
                    "codex.experimentalModelCatalog.models.reasoning",
                    "推理强度",
                  )}
                </span>
                <div className="codex-experimental-model-editor__reasoning-picker">
                  <button
                    ref={openReasoningIndex === index ? pickerTriggerRef : undefined}
                    type="button"
                    className="codex-experimental-model-editor__reasoning-trigger"
                    onClick={() => {
                      if (openReasoningIndex === index) closePicker();
                      else openPicker("reasoning", index);
                    }}
                    onKeyDown={(event) => {
                      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
                      event.preventDefault();
                      openPicker("reasoning", index);
                    }}
                    disabled={disabled}
                    aria-haspopup="listbox"
                    aria-expanded={openReasoningIndex === index}
                    title={
                      model.reasoning_efforts?.length
                        ? sortCodexReasoningEfforts(model.reasoning_efforts).map(reasoningLabel).join("、")
                        : t(
                            "codex.experimentalModelCatalog.models.followOfficial",
                            "跟随官方",
                          )
                    }
                  >
                    <span>
                      {model.reasoning_efforts?.length
                        ? sortCodexReasoningEfforts(model.reasoning_efforts).map(reasoningLabel).join("、")
                        : t(
                            "codex.experimentalModelCatalog.models.followOfficial",
                            "跟随官方",
                          )}
                    </span>
                    <ChevronDown size={14} />
                  </button>
                  {pickerOpen && openReasoningIndex === index && createPortal(
                    <div className="codex-experimental-model-editor__reasoning-menu"
                      ref={pickerMenuRef}
                      role="listbox"
                      aria-label={t("codex.experimentalModelCatalog.models.reasoning")}
                      aria-multiselectable="true"
                      onKeyDown={handlePickerKeyDown}
                      style={{ ...pickerMenuStyle, visibility: pickerMenuStyle ? "visible" : "hidden" }}>
                      <button
                        type="button"
                        role="option"
                        aria-selected={!model.reasoning_efforts?.length}
                        tabIndex={-1}
                        className={`codex-experimental-model-editor__reasoning-option${
                          !model.reasoning_efforts?.length
                            ? " is-selected"
                            : " is-muted"
                        }`}
                        onClick={() =>
                          updateReasoningEfforts(index, "official")
                        }
                      >
                        <span
                          className="codex-experimental-model-editor__check"
                          aria-hidden="true"
                        >
                          {!model.reasoning_efforts?.length ? "✓" : ""}
                        </span>
                        {t(
                          "codex.experimentalModelCatalog.models.followOfficial",
                          "跟随官方",
                        )}
                      </button>
                      {CODEX_REASONING_EFFORT_ORDER.map((effort) => {
                        const selected =
                          model.reasoning_efforts?.includes(effort) ?? false;
                        return (
                          <button
                            key={effort}
                            type="button"
                            role="option"
                            aria-selected={selected}
                            tabIndex={-1}
                            className={`codex-experimental-model-editor__reasoning-option${
                              selected
                                ? " is-selected"
                                : !model.reasoning_efforts?.length
                                  ? " is-muted"
                                  : ""
                            }`}
                            onClick={() =>
                              updateReasoningEfforts(index, effort)
                            }
                          >
                            <span
                              className="codex-experimental-model-editor__check"
                              aria-hidden="true"
                            >
                              {selected ? "✓" : ""}
                            </span>
                            {reasoningLabel(effort)}
                          </button>
                        );
                      })}
                    </div>,
                    document.body,
                  )}
                </div>
              </div>
              <div className="codex-experimental-model-editor__effort" title={t("codex.experimentalModels.defaultReasoningHint")}>
                <span className="codex-experimental-model-editor__field-label">{t("codex.experimentalModels.defaultReasoning")}</span>
                <SingleSelectDropdown value={model.default_reasoning_effort ?? ""}
                  className="codex-experimental-model-effort-select"
                  options={[{ value: "", label: t("codex.experimentalModels.defaultReasoningFollow") },
                    ...sortCodexReasoningEfforts(effectiveEfforts[model.model_id] ?? model.reasoning_efforts ?? []).map((effort) => ({ value: effort, label: reasoningLabel(effort) }))]}
                  disabled={disabled || reasoningLoadFailed || !effectiveEfforts[model.model_id]}
                  ariaLabel={t("codex.experimentalModels.defaultReasoning")}
                  onChange={(value) => onChange(models.map((item, itemIndex) => itemIndex === index
                    ? { ...item, default_reasoning_effort: value ? value as CodexReasoningEffort : undefined } : item))} />
                {model.default_reasoning_effort && effectiveEfforts[model.model_id] && !effectiveEfforts[model.model_id].includes(model.default_reasoning_effort)
                  && <small role="alert" className="codex-experimental-model-editor__error">{t("codex.experimentalModels.defaultReasoningInvalid")}</small>}
              </div>
              <div className="codex-experimental-model-editor__effort">
                <span className="codex-experimental-model-editor__field-label">{t("codex.experimentalModels.ultraReasoning")}</span>
                <SingleSelectDropdown
                  value={model.ultra_reasoning_effort ?? ""}
                  className="codex-experimental-model-effort-select"
                  options={[{ value: "", label: supportsUltra || model.ultra_reasoning_effort
                    ? t("codex.experimentalModels.defaultReasoningFollow")
                    : "—" },
                    ...sortCodexReasoningEfforts(supportedEfforts ?? [])
                      .filter((effort) => supportsUltra && effort !== "ultra")
                      .map((effort) => ({ value: effort, label: reasoningLabel(effort) }))]}
                  disabled={disabled || (!supportsUltra && !model.ultra_reasoning_effort)}
                  ariaLabel={t("codex.experimentalModels.ultraReasoning")}
                  onChange={(value) => onChange(models.map((item, itemIndex) => itemIndex === index
                    ? { ...item, ultra_reasoning_effort: value ? value as CodexReasoningEffort : undefined } : item))}
                />
                {model.ultra_reasoning_effort && supportedEfforts
                  && (!supportsUltra || !supportedEfforts.includes(model.ultra_reasoning_effort))
                  && <small role="alert" className="codex-experimental-model-editor__error">{t("codex.experimentalModels.ultraReasoningInvalid")}</small>}
              </div>
              <div
                className="codex-experimental-model-editor__context"
              >
                <span className="codex-experimental-model-editor__field-label">
                  {t(
                    "codex.experimentalModelCatalog.models.contextConfig",
                    "上下文与压缩",
                  )}
                </span>
                <div className="codex-experimental-model-editor__context-picker">
                  <button
                    ref={openContextIndex === index ? pickerTriggerRef : undefined}
                    type="button"
                    className="codex-experimental-model-editor__context-trigger"
                    onClick={() => {
                      if (openContextIndex === index) closePicker();
                      else openPicker("context", index);
                    }}
                    onKeyDown={(event) => {
                      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
                      event.preventDefault();
                      openPicker("context", index);
                    }}
                    disabled={disabled}
                    aria-haspopup="listbox"
                    aria-expanded={openContextIndex === index}
                    title={contextLabel(model)}
                  >
                    <span>{contextLabel(model)}</span>
                    <ChevronDown size={14} />
                  </button>
                  {pickerOpen && openContextIndex === index && createPortal(
                    <div className="codex-experimental-model-editor__context-menu"
                      ref={pickerMenuRef}
                      role="listbox"
                      aria-label={t("codex.experimentalModelCatalog.models.contextConfig")}
                      onKeyDown={handlePickerKeyDown}
                      style={{ ...pickerMenuStyle, visibility: pickerMenuStyle ? "visible" : "hidden" }}>
                      {(
                        [
                          [
                            "default",
                            t(
                              "codex.experimentalModelCatalog.models.contextDefaultShort",
                              "默认",
                            ),
                          ],
                          ["preset_516k", "516K/464K"],
                          ["preset_1m", "1M/900K"],
                          [
                            "custom",
                            t(
                              "codex.experimentalModelCatalog.models.contextCustomShort",
                              "自定义",
                            ),
                          ],
                        ] as Array<[ContextPresetId, string]>
                      ).map(([preset, label]) => (
                        <button
                          key={preset}
                          type="button"
                          role="option"
                          aria-selected={resolveContextPreset(model) === preset}
                          tabIndex={-1}
                          className={`codex-experimental-model-editor__context-option${
                            resolveContextPreset(model) === preset
                              ? " is-selected"
                              : ""
                          }`}
                          onClick={() => {
                            if (preset === "custom") {
                              openCustomContextEditor(index);
                            } else {
                              applyContextPreset(index, preset);
                            }
                          }}
                        >
                          {label}
                        </button>
                      ))}
                    </div>,
                    document.body,
                  )}
                </div>
                {rowErrors[index]?.context && (
                  <small className="codex-experimental-model-editor__error">
                    {rowErrors[index].context}
                  </small>
                )}
              </div>
              <div className="codex-experimental-model-editor__operation">
                <span className="codex-experimental-model-editor__field-label">
                  {t("codex.experimentalModelCatalog.models.operation", "操作")}
                </span>
                <div className="codex-experimental-model-editor__operation-actions">
                  <button
                    type="button"
                    className="codex-experimental-model-editor__icon-btn"
                    data-default={
                      defaultModelId === model.model_id ? "true" : undefined
                    }
                    onClick={() => onDefaultModelChange?.(model.model_id)}
                    disabled={disabled || !onDefaultModelChange}
                    title={t(
                      "codex.experimentalModelCatalog.models.setDefault",
                      "设为默认模型",
                    )}
                    aria-label={t(
                      "codex.experimentalModelCatalog.models.setDefault",
                      "设为默认模型",
                    )}
                    aria-pressed={defaultModelId === model.model_id}
                  >
                    <Star
                      size={14}
                      fill={
                        defaultModelId === model.model_id
                          ? "currentColor"
                          : "none"
                      }
                    />
                  </button>
                  <button
                    type="button"
                    className={`codex-experimental-model-editor__icon-btn${fixed ? "" : " is-danger"}`}
                    onClick={() => {
                      if (fixed) return;
                      const targetModelId = model.model_id;
                      onChange(
                        models.filter((_, itemIndex) => itemIndex !== index),
                      );
                      if (defaultModelId === targetModelId)
                        onDefaultModelChange?.(null);
                      onModelRemoved?.(targetModelId);
                    }}
                    disabled={disabled || models.length === 1 || fixed}
                    title={removalLabel}
                    aria-label={removalLabel}
                  >
                    {fixed ? <LockKeyhole size={14} /> : <Trash2 size={14} />}
                  </button>
                </div>
              </div>
            </div>
          </div>
          );
        })}
      </div>
      {embeddedCatalogNotice}
      <p className="codex-experimental-model-editor__hint">
        {t(
          "codex.experimentalModelCatalog.models.inheritHint",
          "官方模型保留原有能力字段；自定义模型使用通用能力模板。可见模型可直接新增或删除。",
        )}
      </p>
    </div>
  );

  if (mode === "summary") {
    const modelLabel = t("codex.experimentalModelCatalog.models.model");
    const detailLabels = [
      t("codex.experimentalModelCatalog.models.reasoning"),
      t("codex.experimentalModels.defaultReasoning"),
      t("codex.experimentalModels.ultraReasoning"),
      t("codex.experimentalModelCatalog.models.contextConfig"),
    ];
    const defaultLabel = t("codex.experimentalModelCatalog.models.default");
    const follow = t("codex.experimentalModels.defaultReasoningFollow");
    return (
      <>
        <div className="codex-experimental-model-summary">
          <div className="codex-experimental-model-summary__header">
            <span>{t("codex.experimentalModelCatalog.models.title")} · {models.length}</span>
            <div className="codex-experimental-model-editor__header-actions">
              {transferButton}
              <button
                type="button"
                className="btn btn-secondary btn-sm codex-experimental-model-summary__manage"
                onClick={() => setManagerOpen(true)}
                disabled={disabled}
              >
                {t("codex.experimentalModelCatalog.models.manage")}
              </button>
            </div>
          </div>
          {embeddedCatalogNotice}
          {models.length === 0 ? (
            <p className="codex-experimental-model-editor__hint">{t("common.noData")}</p>
          ) : (
            <div className={`codex-experimental-model-summary__list${draggingModelId ? " is-sorting" : ""}`}
              tabIndex={0} role="region" aria-label={t("codex.experimentalModelCatalog.models.title")}>
              <div className={`codex-experimental-model-summary__table-head${showModelSource ? " has-source" : ""}`}
                aria-hidden="true">
                <span />
                <span title={modelLabel}>{modelLabel}</span>
                {showModelSource && <span>{t("codex.experimentalModelCatalog.models.source")}</span>}
                {detailLabels.map((label, index) => <span key={index} title={label}>{label}</span>)}
              </div>
              {models.map((model, index) => {
                const source = resolveModelSource?.(model.model_id);
                const name = model.display_name || model.model_id;
                const details = [
                  model.reasoning_efforts?.length
                    ? sortCodexReasoningEfforts(model.reasoning_efforts).map(reasoningLabel).join("、")
                    : t("codex.experimentalModelCatalog.models.followOfficial"),
                  model.default_reasoning_effort ? reasoningLabel(model.default_reasoning_effort) : follow,
                  model.ultra_reasoning_effort ? reasoningLabel(model.ultra_reasoning_effort)
                    : effectiveEfforts[model.model_id]?.includes("ultra") ? follow : "—",
                  contextLabel(model),
                ];
                return (
                  <div
                    className={`codex-experimental-model-summary__row${showModelSource ? " has-source" : ""}${draggingModelId === model.model_id ? " is-dragging" : ""}`}
                    key={rowKey(model)}
                    onMouseEnter={() => handleReorderDragMove(index)}
                  >
                    <button
                      type="button"
                      className="codex-experimental-model-editor__drag-handle"
                      disabled={disabled}
                      onMouseDown={(event) => handleReorderDragStart(event, model.model_id)}
                      title={t("platformLayout.dragHandleLabel")}
                      aria-label={t("platformLayout.dragHandleLabel")}
                    >
                      <GripVertical size={12} strokeWidth={1.75} />
                    </button>
                    <div className="codex-experimental-model-summary__identity">
                      <div>
                        <strong title={name}>{name}</strong>
                        {defaultModelId === model.model_id && (
                          <span role="img" title={defaultLabel} aria-label={defaultLabel}>
                            <Star size={12} fill="currentColor" aria-hidden="true" />
                          </span>
                        )}
                      </div>
                      {model.model_id !== name && <code title={model.model_id}>{model.model_id}</code>}
                    </div>
                    {source && <ModelSourceBadge className="codex-experimental-model-summary__source" source={source} />}
                    {details.map((value, column) => (
                      <span className="codex-experimental-model-summary__detail" key={column}
                        title={`${detailLabels[column]} · ${value}`}>
                        <span>{detailLabels[column]}</span>
                        <span>{value}</span>
                      </span>
                    ))}
                  </div>
                );
              })}
            </div>
          )}
        </div>
        {managerOpen && (
          <div className="codex-experimental-model-manager-overlay">
            <DialogSurface onDismiss={() => setManagerOpen(false)}
              className="codex-experimental-model-manager-modal"
              role="dialog"
              aria-modal="true"
              aria-labelledby="codex-experimental-model-manager-title"
            >
              <div className="codex-experimental-model-manager-modal__header">
                <h3 id="codex-experimental-model-manager-title">
                  {t("codex.experimentalModelCatalog.models.title", "模型列表")}
                </h3>
                <button
                  type="button"
                  className="codex-experimental-model-manager-modal__close"
                  onClick={() => setManagerOpen(false)}
                  aria-label={t("common.close", "关闭")}
                >
                  <X size={16} />
                </button>
              </div>
              {editorContent}
            </DialogSurface>
          </div>
        )}
        {customContextDraft && (
          <CustomContextDialog
            draft={customContextDraft}
            contextWindow={customContextWindow}
            autoCompactTokenLimit={customAutoCompactTokenLimit}
            error={customContextErrorText}
            onContextWindowChange={handleCustomContextWindowChange}
            onAutoCompactTokenLimitChange={
              handleCustomAutoCompactTokenLimitChange
            }
            onClose={() => setCustomContextDraft(null)}
            onSave={saveCustomContext}
          />
        )}
        {transferDialog}
      </>
    );
  }

  return (
    <>
      {editorContent}
      {transferDialog}
      {customContextDraft ? (
        <CustomContextDialog
          draft={customContextDraft}
          contextWindow={customContextWindow}
          autoCompactTokenLimit={customAutoCompactTokenLimit}
          error={customContextErrorText}
          onContextWindowChange={handleCustomContextWindowChange}
          onAutoCompactTokenLimitChange={handleCustomAutoCompactTokenLimitChange}
          onClose={() => setCustomContextDraft(null)}
          onSave={saveCustomContext}
        />
      ) : null}
    </>
  );
}
