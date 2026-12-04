import type { CliAccountTarget } from './platformCliSkill';

const accountId = 'example-account';
const updatedAt = 1800000000;
const observedAtMs = updatedAt * 1000;
const expiresAtMs = observedAtMs + 12 * 3600000;

const credits = {
  remainingCredits: 17, unlimited: false, hasExpiringCredits: true, expiringCredits: 17,
  expiringWithinHours: 24, expiryComplete: true, nextExpiryAtMs: expiresAtMs,
};

// Match the public quota projections in src-tauri/src/modules/automation/quotas.rs.
function quotaData(target: CliAccountTarget): object {
  switch (target) {
    case 'codebuddy_cn':
    case 'codebuddy_cn_cli':
      return { ...credits, packages: [{
        code: 'promo', remaining: 17, unlimited: false, expiresAtMs, expiringSoon: true,
      }] };
    case 'antigravity':
    case 'antigravity_ide':
      return { models: [{ name: 'example-model', percentage: 75, reset_time: '2027-01-15T09:00:00Z' }] };
    case 'codex': return { hourly: { remainingPercent: 75, windowMinutes: 300 } };
    case 'claude_manager': return { fiveHour: { usedPercent: 25 }, sevenDay: { usedPercent: 10 } };
    case 'zed': return { tokenSpend: { usedCents: 25, limitCents: 100, remainingCents: 75 } };
    case 'github-copilot': return { windows: { premium_interactions: { remaining: 75, entitlement: 100 } } };
    case 'windsurf': return { plan: { dailyRemainingPercent: 75 } };
    case 'kiro': return { credits: { used: 25, total: 100 } };
    case 'cursor': return { plan: { usedPercent: 25 } };
    case 'grok': return { weeklyLimitPercent: 25 };
    case 'codebuddy':
    case 'workbuddy':
    case 'workbuddy_ai':
      return { packages: [{ name: 'Example', total: 100, remaining: 75 }] };
    case 'qoder':
    case 'qoder_cn':
      return { credits: { used: 25, total: 100, remaining: 75 } };
    case 'zcode': return { used: 25, total: 100, remaining: 75 };
    case 'trae':
    case 'trae_solo':
    case 'trae_cn':
    case 'trae_solo_cn':
      return { basic: { used: 25, total: 100 } };
    case 'minimaxcode': return { remaining: 75 };
  }
}

export function platformCliExamples(target: CliAccountTarget) {
  const launchesCli = target === 'codebuddy_cn_cli';
  const platform = launchesCli ? 'codebuddy_cn' : target;
  const isCodebuddyCn = platform === 'codebuddy_cn';
  const hasLoginName = ['zed', 'github-copilot', 'windsurf'].includes(target);
  const summary = {
    id: accountId, email: target === 'zed' ? null : 'demo@example.com',
    name: hasLoginName ? 'demo' : null, plan: null, tags: [],
  };
  const list = isCodebuddyCn ? [{
    ...summary,
    quota: { status: 'available', updatedAt, data: credits },
    rateLimit: { status: 'not_observed', entries: [] },
  }] : [summary];
  const quota = {
    platform, accountId, quota: { status: 'available', updatedAt, data: quotaData(target) },
    ...(isCodebuddyCn && { rateLimit: { status: 'rate_limited', entries: [{
      status: 'rate_limited', model: 'example-model', source: 'probe',
      observedAtMs, resetAtMs: observedAtMs + 3600000, recoveredAtMs: null,
    }] } }),
  };
  let effect = 'client_credentials_applied';
  if (launchesCli) effect = 'cli_launch_dispatched';
  if (target === 'grok') effect = 'account_profile_prepared';
  return { list, quota, switchAccount: { platform: target, accountId, effect, warnings: [] } };
}
