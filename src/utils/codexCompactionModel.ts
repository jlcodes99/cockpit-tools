import type { CodexModelRulesPatch } from "../services/codexLocalAccessService";
import type { CodexLocalAccessCollection } from "../types/codexLocalAccess";
import { parseModelRuleText } from "./codexApiKeyModelRules";
import { parseModelAliasText, serializeModelAliases } from "./codexServiceModelAliases";

export function compactionModelIds(ids: readonly string[], selected: string): string[] {
  const candidates = ids.map((id) => id.trim()).filter((id) =>
    id && !/(?:^|\/)(?:gpt-image-|grok-imagine-|codex-auto-review$)/i.test(id),
  );
  // Keep a custom ID visible even if the catalog does not currently advertise it.
  if (selected && !candidates.includes(selected)) candidates.unshift(selected);
  return [...new Set(candidates)];
}

export function changedModelRules(
  saved: Pick<CodexLocalAccessCollection, "modelAliases" | "excludedModels" | "compactionModel">,
  aliases: string,
  excluded: string,
  compaction: string,
): CodexModelRulesPatch {
  const patch: CodexModelRulesPatch = {};
  if (aliases !== serializeModelAliases(saved.modelAliases)) {
    patch.modelAliases = parseModelAliasText(aliases);
  }
  if (excluded !== (saved.excludedModels ?? []).join("\n")) {
    patch.excludedModels = parseModelRuleText(excluded);
  }
  if (compaction.trim() !== (saved.compactionModel ?? "")) {
    patch.compactionModel = compaction.trim();
  }
  return patch;
}

export async function withModelRulesTimeout<T>(request: Promise<T>, message: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      request,
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error(message)), 10_000);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}
