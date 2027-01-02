export interface AntigravityFailure {
  message: string;
  validationUrl?: string | null;
  appealUrl?: string | null;
}

// Renewal keeps the first line for recovery logic. It isn't part of the official message.
export function agyRenewalDetail(error: string) {
  return /^(?:error_code=\w+: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE|ANTIGRAVITY_QUOTA_AUTH_REQUIRED|ANTIGRAVITY_RENEWAL_FAILED|[^\n]*\[transient_transport\] agy usage)\n([\s\S]+)$/.exec(error)?.[1];
}

export function parseAntigravityFailure(text: string): AntigravityFailure {
  const failure: AntigravityFailure = { message: '' };
  const lines: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    const action = /^(Verify account|Appeal): (https:\/\/\S+)$/i.exec(line);
    if (!action) {
      lines.push(line);
      continue;
    }
    if (action[1].toLowerCase() === 'appeal') failure.appealUrl = action[2];
    else failure.validationUrl = action[2];
  }
  failure.message = lines.join('\n').trim();
  return failure;
}
