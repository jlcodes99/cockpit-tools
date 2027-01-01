import type {
  CodexModelProviderChatTestRecord,
  CodexModelProviderChatTestTarget,
} from '../../services/codexModelProviderService';
import {
  isCodexApiKeyAccount, isCodexChatgptPlanAccount, type CodexAccount,
} from '../../types/codex';
import { codexRemoteBindingValue } from '../../utils/codexRemoteBinding';

export function canProbeRelay(account: CodexAccount) {
  return isCodexApiKeyAccount(account) && !isCodexChatgptPlanAccount(account)
    && Boolean(account.api_base_url?.trim() && account.openai_api_key?.trim());
}

export function relayProbeBinding(account: CodexAccount) {
  return codexRemoteBindingValue(JSON.stringify([
    account.api_base_url?.trim().replace(/\/+$/, ''), account.api_wire_api,
    account.api_auth_scheme, account.api_model_catalog, account.api_startup_model,
  ]), account.openai_api_key ?? '');
}

export function relayProbeTarget(account: CodexAccount): CodexModelProviderChatTestTarget {
  // Provider test metadata is forwarded upstream. It need not identify the local account.
  return {
    providerId: 'relay-probe', providerName: 'API',
    baseUrl: account.api_base_url?.trim() ?? '',
    apiKey: account.openai_api_key?.trim() ?? '',
    authScheme: account.api_auth_scheme ?? undefined, wireApi: account.api_wire_api,
    modelCatalog: account.api_model_catalog ?? [],
  };
}

export interface RelayResult {
  binding: string;
  model: string;
  success: boolean;
  checkedAt: number;
  durationMs?: number;
  httpStatus?: string;
}

export function relayResult(
  account: CodexAccount, record: CodexModelProviderChatTestRecord, requestedModel: string,
): RelayResult | null {
  if (record.error === 'MODEL_PROVIDER_CHAT_TEST_CANCELLED') return null;
  const model = record.modelId?.trim() || requestedModel.trim();
  // A relay can echo headers, URLs or credentials in the error body or its models list.
  const key = account.openai_api_key?.trim();
  return {
    binding: relayProbeBinding(account), model: key && model.includes(key) ? '' : model,
    success: record.success, checkedAt: record.timestamp,
    durationMs: record.durationMs ?? undefined,
    httpStatus: record.error?.match(/(?:HTTP(?:\/\d(?:\.\d)?)?\s+|\()([45]\d{2})\b/i)?.[1],
  };
}

export async function probeRelaySelection(input: {
  accounts: CodexAccount[];
  current: (id: string) => CodexAccount | undefined;
  model: string;
  signal: AbortSignal;
  probe: (target: CodexModelProviderChatTestTarget, model: string, signal: AbortSignal) =>
    Promise<CodexModelProviderChatTestRecord | undefined>;
  report: (accountId: string, result: RelayResult) => void;
  progress: (accountId: string, completed: number) => void;
}) {
  const ids = new Set<string>();
  let incomplete = false;
  for (const account of input.accounts) {
    if (input.signal.aborted) break;
    if (!canProbeRelay(account) || ids.has(account.id)) continue;
    const matches = () => {
      const current = input.current(account.id);
      return current && canProbeRelay(current) && relayProbeBinding(current) === relayProbeBinding(account);
    };
    if (!matches()) { incomplete = true; continue; }
    input.progress(account.id, ids.size);
    ids.add(account.id);
    const model = input.model.trim() || account.api_startup_model?.trim() || '';
    let record: CodexModelProviderChatTestRecord | undefined;
    try {
      record = await input.probe(relayProbeTarget(account), model, input.signal);
    } catch {
      // A failed command has no model verdict. Keep its last result and finish the other selections.
      if (!input.signal.aborted) incomplete = true;
      continue;
    }
    if (input.signal.aborted) break;
    const result = record && relayResult(account, record, model);
    if (result && matches()) input.report(account.id, result);
    else incomplete = true;
  }
  return { incomplete };
}
