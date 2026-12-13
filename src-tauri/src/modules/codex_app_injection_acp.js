// The active Codex model can have a different display name from its ACP ID.
// Resolve within the selected account, even for names such as DeepSeek or GPT.
((binding, selectedModel, selection, labels, thread, formatContextUsage) => {
  const { driver, models, source } = binding;
  const locale = selection.resolveLocale(binding.locale);
  const bare = String(selectedModel || '').replace(/^(?:.*\/)?(?:workbuddy|antigravity)(?:\/|\s*·\s*)/i, '').trim();
  const normalize = text => text.toLowerCase().replace(/[\s._-]+/g, '');
  const selected = normalize(bare);
  let matched;
  let longest = 0;
  for (const entry of models) {
    for (const alias of [entry.name, entry.id]) {
      const key = normalize(alias);
      if (key.length > longest && selected.startsWith(key)) {
        matched = entry;
        longest = key.length;
      }
    }
  }
  const model = matched?.id || bare;
  const modelLabel = matched?.name || bare;
  const windows = selection.relevantWindows(source?.windows, { driver, model, modelLabel }, source?.groups);
  const credits = source?.credits;
  const formatAmount = value => value.toLocaleString(locale, {maximumFractionDigits: 2});
  const summary = driver === 'antigravity' ? selection.periodWindows(windows) : windows;
  const metrics = selection.capsuleWindows({ windows: summary }, locale, labels);
  const fields = metrics.map((metric, index) => ({
    key: driver + '-' + summary[index].id,
    label: metric.label || labels.quotaTitle,
    value: Number.isFinite(summary[index].remainingAmount) ? formatAmount(summary[index].remainingAmount) : metric.value,
    percent: metric.percent,
  }));
  if (driver !== 'antigravity' && Number.isFinite(credits)) {
    fields.push({key: 'ai-credits', label: labels.credits, value: formatAmount(credits)});
  }
  if (!fields.length) {
    fields.push({key: driver, label: driver === 'workbuddy' ? labels.credits : labels.quotaTitle,
      value: labels.missing, unknown: true});
  }
  const account = [labels.platform, source?.name].filter(Boolean).join(' · ');
  const now = Date.now();
  const updated = selection.formatUpdatedAgo(source?.updatedAt, locale, now, labels);
  const plan = source?.plan;
  const direct = {
    account, plan: plan && plan.toLowerCase() !== 'unknown' ? plan : '', model: modelLabel,
    windows: windows.map(window => {
      const reset = selection.formatResetDisplay(window.resetTime, locale, now, labels);
      return { label: selection.detailWindowLabel(window, labels), remainingPercent: window.remainingPercent,
        amount: Number.isFinite(window.remainingAmount) ? formatAmount(window.remainingAmount) : null,
        reset: reset.text, resetTitle: reset.title };
    }),
    balances: Number.isFinite(credits) ? [{ name: labels.aiCredits, value: formatAmount(credits) }] : [],
    resetLabel: labels.resetsAt, emptyText: labels.providerQuotaUnavailable,
    updatedText: updated.text, updatedTitle: updated.title,
  };
  const gauge = thread && thread.model === model ? thread.context : null;
  const used = gauge?.usedTokens;
  const limit = gauge?.maxTokens || matched?.contextWindow;
  const estimated = gauge?.estimated;
  const context = formatContextUsage?.(used, limit, labels, estimated);
  if (context?.percent != null) {
    context.value = (estimated ? '≈' : '') + context.percent;
    context.amount = (estimated ? '≈ ' : '') + [used, limit]
      .map(value => value.toLocaleString(locale)).join(' / ');
    context.tooltip = labels.context + ' ' + context.value + '\n' + context.amount + ' ' + labels.token;
  } else if (context && Number.isFinite(used) && used >= 0) {
    const count = (estimated ? '≈ ' : '') + used.toLocaleString(locale);
    context.value = labels.contextWindowPending;
    context.amount = `${count} ${labels.token} · ${labels.contextWindowPending}`;
    context.tooltip = `${labels.context} · ${labels.contextWindowPending}\n${count} ${labels.token}`;
  }
  return { fields, direct, locale, context, contextLabel: labels.context };
})
