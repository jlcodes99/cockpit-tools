// The footer uses the same active thread and quota button for both gateway modes.
((state, labels, binding, pools) => {
  if (!state || !labels) return null;
  if (state.phase === 'unavailable') {
    return { key:'activity', help:true, label:labels.unavailable.replace('{{platform}}', state.platform),
      value:'', hint:labels[state.platform.toLowerCase()] };
  }
  if (state.phase === 'reviewQuota' || state.phase === 'reviewFailed') {
    const label = state.phase === 'reviewQuota' && state.retryAt
      ? labels.reviewRetry?.replace('{{time}}', state.retryAt) : labels[state.phase];
    return label ? { key:'activity', label, value:'', hint:[label, labels.reviewHint].filter(Boolean).join(' · ') } : null;
  }
  const elapsed = Math.max(0, Date.now() - state.started);
  if (state.warm && !state.change && elapsed < 1200) return null;
  const format = key => labels[key]?.replace('{{platform}}', state.platform);
  const phase = format(state.phase);
  const change = state.change === 'platform'
    ? (state.platform === 'WorkBuddy' ? 'Antigravity' : 'WorkBuddy') + ' → ' + state.platform
    : format(state.change);
  const driver = state.platform.toLowerCase();
  const catalog = binding?.driver === driver ? binding : pools?.find(p => p.driver === driver);
  const model = catalog?.models?.find(m => m.id === state.model)?.name || state.model;
  const label = change && phase && change !== phase ? change + ' · ' + phase : change || phase;
  if (!label) return null;
  const value = labels.seconds.replace('{{count}}', String(Math.floor(elapsed / 1000)));
  const total = state.totalStarted != null && state.totalStarted < state.started
    ? labels.waitTotal?.replace('{{count}}', String(Math.max(0, Math.floor((Date.now() - state.totalStarted) / 1000))))
    : null;
  return { key: 'activity', label, value, hint: [label, model, value, total].filter(Boolean).join(' · ') };
})
