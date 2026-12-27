// Runs inside the serialized CDP wrapper. All user-facing labels come from i18n.
(() => {
  const root = window.__cockpitCodexInjection || (window.__cockpitCodexInjection = {});
  const ownSelector = '[data-cockpit-quota-footer], [data-cockpit-quota-details], [data-cockpit-quota-style]';
  if (root.statuslineVersion !== 27) {
    root.activity?.remove();
    root.activity = null;
    root.observer?.disconnect();
    root.layoutObserver?.disconnect();
    if (root.watchdogTimer) window.clearInterval(root.watchdogTimer);
    if (root.resizeHandler) window.removeEventListener('resize', root.resizeHandler);
    if (root.scrollHandler) window.removeEventListener('scroll', root.scrollHandler, true);
    if (root.keyHandler) window.removeEventListener('keydown', root.keyHandler);
    if (root.focusHandler) window.removeEventListener('focusin', root.focusHandler);
    if (root.outsidePointerHandler) window.removeEventListener('pointerdown', root.outsidePointerHandler, true);
    document.querySelectorAll(ownSelector).forEach(node => node.remove());
    root.observer = null;
    root.watchdogTimer = null;
    root.resizeHandler = null;
    root.scrollHandler = null;
    root.keyHandler = null;
    root.focusHandler = null;
    root.outsidePointerHandler = null;
    root.layoutObserver = null;
    root.layoutNodes = null;
    root.metricNodes = null;
    root.metricHost = null;
    root.nativeSpeedState = null;
    root.visibleModelFooter = null;
    usageDialog.reset(root);
    root.statuslineVersion = 27;
  }
  const staleBalanceRoot = window.__cockpitDeepSeekBalance;
  if (staleBalanceRoot) {
    if (staleBalanceRoot.watchdogTimer) window.clearInterval(staleBalanceRoot.watchdogTimer);
    staleBalanceRoot.observer?.disconnect();
    if (staleBalanceRoot.resizeHandler) window.removeEventListener('resize', staleBalanceRoot.resizeHandler);
    if (staleBalanceRoot.scrollHandler) window.removeEventListener('scroll', staleBalanceRoot.scrollHandler, true);
    if (staleBalanceRoot.focusHandler) window.removeEventListener('focusin', staleBalanceRoot.focusHandler);
    if (staleBalanceRoot.outsidePointerHandler) window.removeEventListener('pointerdown', staleBalanceRoot.outsidePointerHandler, true);
    badgeLayout.disconnect(staleBalanceRoot);
    delete window.__cockpitDeepSeekBalance;
  }
  document.querySelectorAll('[data-cockpit-deepseek-balance], [data-cockpit-deepseek-balance-details]').forEach(node => node.remove());
  root.hostHeartbeatAt = Date.now();
  root.hostAvailable = true;
  root.providerName = providerName;
  root.weeklyPercent = weeklyPercent;
  root.fiveHourPercent = fiveHourPercent;
  const pendingRefreshToken = typeof root.refreshRequestToken === 'string' && root.refreshRequestToken !== handledRefreshToken
    ? root.refreshRequestToken : null;
  root.refreshing = refreshInProgress || Boolean(pendingRefreshToken);
  if (handledRefreshToken && root.refreshRequestToken === handledRefreshToken) root.refreshRequestToken = null;
  // A newly acknowledged request clears the preceding error even before it finishes.
  const refreshResultKey = String(handledRefreshToken || '') + '|' + String(refreshError || '');
  if (root.refreshing) root.refreshError = null;
  else if (root.refreshResultKey !== refreshResultKey) {
    root.refreshError = refreshError;
    root.refreshResultKey = refreshResultKey;
  }
  root.usageState = usageState;
  let observedModelThisRender = null;
  let usageSelectionThisRender = null;

  const escapeHtml = value => String(value ?? '').replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
  const formatPercent = value => Number.isFinite(value) ? Math.round(value) + '%' : missingLabel;
  const speedDecimal = new Intl.NumberFormat('en-US', {
    useGrouping:false, minimumFractionDigits:1, maximumFractionDigits:1, roundingMode:'trunc',
  });
  const formatCachePercent = ({ input, cached }) => {
    // Truncate the token ratio exactly, without floating-point or upward rounding.
    const tenths = BigInt(cached) * 1000n / BigInt(input);
    return String(tenths / 10n) + '.' + String(tenths % 10n) + '%';
  };
  const shortProductLabel = value => {
    const text = String(value || '').trim();
    return text.replace(/^grok[\s_\-]*/i, '') || text || 'Grok';
  };
  const formatMoney = (value, currency) => {
    if (!Number.isFinite(value)) return missingLabel;
    const symbols = { CNY: '¥', RMB: '¥', USD: '$', EUR: '€' };
    const symbol = symbols[String(currency || '').toUpperCase()];
    return symbol ? symbol + value.toFixed(2) : value.toFixed(2) + (currency ? ' ' + currency : '');
  };
  const classifyModel = value => {
    const slug = String(value || '').trim().toLowerCase();
    if (!slug) return null;
    const platform = usageDialog.platformKind(slug);
    if (platform) return platform;
    if (slug.includes('deepseek')) return 'deepseek';
    if (slug.includes('grok')) return 'grok';
    if (slug.includes('gpt') || slug.includes('codex') || slug.includes('openai') || /^[0-9]/.test(slug)) return 'codex';
    return null;
  };
  // Color the displayed remaining percentage exactly as the account overview.
  // Pool totals stay sums; speed, cache and monetary balances never use this scale.
  const quotaTone = usageDialog.quotaTone;
  const metricField = (key, label, value, hint, options = {}) => ({ key, label, value, hint,
    usage: Boolean(options.usage), stale: Boolean(options.stale), unknown: Boolean(options.unknown),
    tone: options.tone ?? null, unit: options.unit || '' });

  function normalizeModel(value) {
    return String(value || '').trim().toLowerCase().replace(/^gpt[-\s]*/, '').replace(/[^a-z0-9]/g, '');
  }
  function normalizeTier(value) {
    const tier = typeof value === 'string' ? value.trim().toLowerCase() : '';
    return tier === 'fast' ? 'priority' : tier === 'standard' ? 'default' : tier || null;
  }
  // Exact public SVGs used by the native model-label service-tier renderer.
  // A new/unknown icon is unavailable evidence, never a generic lightning match.
  function nativeIconTier(trigger) {
    const known = [{"tier":"priority","viewBox":"0 0 20 20","path":"M9.80999 17.8302C9.49666 18.1969 9.08999 18.3869 8.58999 18.4002C8.09666 18.4136 7.69666 18.2436 7.38999 17.8902C7.08999 17.5436 7.02666 17.0636 7.19999 16.4502L8.06999 13.2902H3.89999C3.43333 13.2902 3.06999 13.1602 2.80999 12.9002C2.55666 12.6336 2.42999 12.3136 2.42999 11.9402C2.42999 11.5602 2.55666 11.2169 2.80999 10.9102L10.16 2.18022C10.4733 1.81356 10.8767 1.62356 11.37 1.61022C11.87 1.59689 12.27 1.76689 12.57 2.12022C12.8767 2.47356 12.9433 2.95356 12.77 3.56023L11.87 6.78023H16.05C16.51 6.78023 16.87 6.91356 17.13 7.18023C17.3967 7.44023 17.53 7.76023 17.53 8.14023C17.53 8.52023 17.4 8.86023 17.14 9.16023L9.80999 17.8302ZM15.89 8.50023C15.93 8.44689 15.95 8.39356 15.95 8.34023C15.9567 8.28689 15.94 8.24356 15.9 8.21023C15.86 8.17023 15.8033 8.15023 15.73 8.15023H11.1C10.9133 8.15023 10.7533 8.10356 10.62 8.01023C10.4933 7.91689 10.4067 7.79023 10.36 7.63023C10.3133 7.47023 10.3167 7.29023 10.37 7.09023L11.33 3.62022C11.3567 3.52022 11.3467 3.44356 11.3 3.39022C11.2533 3.33022 11.19 3.30356 11.11 3.31022C11.0367 3.31689 10.9733 3.35356 10.92 3.42023L4.04999 11.5702C4.00999 11.6236 3.98666 11.6769 3.97999 11.7302C3.97999 11.7836 3.99999 11.8269 4.03999 11.8602C4.07999 11.8936 4.13999 11.9102 4.21999 11.9102H8.78999C9.00333 11.9102 9.17666 11.9569 9.30999 12.0502C9.44999 12.1436 9.54333 12.2736 9.58999 12.4402C9.63666 12.6002 9.63333 12.7802 9.57999 12.9802L8.63999 16.3902C8.61333 16.4902 8.62333 16.5702 8.66999 16.6302C8.71666 16.6836 8.77666 16.7069 8.84999 16.7002C8.92999 16.6936 8.99666 16.6602 9.04999 16.6002L15.89 8.50023Z"},{"tier":"ultrafast","viewBox":"-1 -1 22 22","path":"M12.496 1.55042C13.3266 0.810781 14.6664 1.57948 14.3945 2.70277L13.3867 6.86097H18.0634C19.0535 6.86124 19.5922 8.01841 18.955 8.77601L11.248 17.9284C11.0114 18.2091 10.5914 18.2449 10.3105 18.0084C10.0297 17.7718 9.99389 17.3518 10.2304 17.0709L17.7089 8.19105H15.206C15.199 8.46403 15.1069 8.74127 14.9043 8.98206L7.24312 18.0797C6.45061 19.0208 4.92981 18.25 5.21968 17.0543L6.1689 13.1383H1.7607C0.663874 13.1383 0.0668853 11.8562 0.773392 11.0172L8.43453 1.91956C9.22701 0.978906 10.7474 1.74955 10.458 2.94495L9.50874 6.86097H12.0175L12.956 2.98987L12.7773 3.17933C12.5246 3.44588 12.1034 3.45737 11.8369 3.20472C11.5706 2.95204 11.5599 2.53172 11.8125 2.26527L12.4169 1.62659L12.496 1.55042Z"}];
    for (const node of trigger?.querySelectorAll('svg') || []) {
      if (node.getClientRects().length === 0) continue;
      const paths = node.querySelectorAll('path');
      if (paths.length !== 1) continue;
      const icon = known.find(value => node.getAttribute('viewBox') === value.viewBox && paths[0].getAttribute('d') === value.path);
      if (icon) return icon.tier;
    }
    return null;
  }
  function syncMetrics(host, fields, count) {
    if (root.metricHost !== host || !root.metricNodes) {
      root.metricHost = host;
      root.metricNodes = new Map();
    }
    const keys = new Set(fields.map(field => field.key));
    for (const [key, node] of root.metricNodes) {
      if (!keys.has(key)) { node.remove(); root.metricNodes.delete(key); }
    }
    const visible = fields.slice(0, count);
    const visibleKeys = new Set(visible.map(field => field.key));
    for (const field of fields) {
      let node = root.metricNodes.get(field.key);
      if (!node) {
        node = document.createElement('span');
        node.setAttribute('data-cockpit-quota-metric', '');
        node.setAttribute('data-cockpit-metric-key', field.key);
        root.metricNodes.set(field.key, node);
      }
      // Keep labels, numbers and units distinct without replacing the focused
      // parent button or detaching unchanged metric nodes on every poll.
      const labelAttr = field.key.startsWith('antigravity-') ? 'data-cockpit-metric-value' : 'data-cockpit-metric-label';
      const content = (field.key === 'speed' ? '<span data-cockpit-metric-icon aria-hidden="true">↗</span>' : '')
        + (field.label ? '<span ' + labelAttr + '>' + escapeHtml(field.label) + ' </span>' : '')
        + '<span data-cockpit-metric-value>' + escapeHtml(field.value) + '</span>'
        + (field.unit ? '<span data-cockpit-metric-unit> ' + escapeHtml(field.unit) + '</span>' : '');
      if (node.__cockpitMetricContent !== content) {
        node.innerHTML = content;
        node.__cockpitMetricContent = content;
      }
      node.setAttribute('title', field.hint);
      node.setAttribute('aria-label', [field.label, field.value, field.unit].filter(Boolean).join(' '));
      if (field.key === 'context') {
        node.setAttribute('data-cockpit-context-ring', '');
        node.setAttribute('aria-label', field.hint);
        node.style.setProperty('--cockpit-context-fill', field.fill);
      }
      if (field.usage) node.setAttribute('data-cockpit-session-metric', '');
      else node.removeAttribute('data-cockpit-session-metric');
      if (field.stale) node.setAttribute('data-stale', 'true');
      else node.removeAttribute('data-stale');
      if (field.tone) node.setAttribute('data-cockpit-quota-tone', field.tone);
      else node.removeAttribute('data-cockpit-quota-tone');
      if (field.unknown) node.setAttribute('data-cockpit-metric-unknown', '');
      else node.removeAttribute('data-cockpit-metric-unknown');
      if (!visibleKeys.has(field.key)) node.remove();
    }
    visible.forEach((field, index) => {
      const node = root.metricNodes.get(field.key);
      if (host.children[index] !== node) host.insertBefore(node, host.children[index] || null);
    });
  }
  function setDetailsOpen(open, trigger, restoreFocus = true) {
    root.quotaDetailsOpen = open;
    if (trigger) root.lastTrigger = trigger;
    if (!open) { root.refreshError = null; usageDialog.cancel(root); }
    root.render();
    if (open) document.querySelector('[data-cockpit-quota-close]')?.focus();
    else if (restoreFocus) {
      root.lastTrigger = document.querySelector('[data-cockpit-quota-footer]');
      if (root.lastTrigger?.isConnected) root.lastTrigger.focus();
    }
  }
  function render() {
    let host = document.querySelector('[data-cockpit-quota-footer]');
    let details = document.querySelector('[data-cockpit-quota-details]');
    const card = usageMetrics.visibleCard(root.card);
    const nextThreadId = card ? usageMetrics.threadId(card) : '';
    const home = !nextThreadId && card?.closest('[data-codex-composer-root]')?.getAttribute('data-composer-placement') === 'home';
    if (root.draftChoice && (nextThreadId || (card && !home) || root.draftChoice.binding !== usageState.__binding?.binding)) {
      usageDialog.clearDraft(root);
    }
    const footer = usageMetrics.composerFooter(card);
    const permissions = footer && [...footer.querySelectorAll('[data-composer-navigation-target="permissions"]')].find(node => node.getClientRects().length > 0);
    if (!card || !permissions) {
      if (host) host.style.display = 'none';
      if (details) details.style.display = 'none';
      if (root.quotaDetailsOpen) usageDialog.cancel(root);
      root.quotaDetailsOpen = false;
      root.threadId = '';
      root.nativeSpeedState = null;
      root.visibleModel = null;
      root.visibleModelAt = 0;
      root.visibleModelFooter = null;
      badgeLayout.disconnect(root);
      return;
    }
    const modelTrigger = [...footer.querySelectorAll('[data-composer-navigation-target="reasoning"]')].find(node => node.getClientRects().length > 0);
    // Portal menus live outside the composer. Only consume a menu owned by this
    // open trigger; another composer must not supply this conversation's tier.
    const openTriggers = [...document.querySelectorAll('[data-composer-navigation-target="reasoning"]')]
      .filter(node => node.getClientRects().length > 0 && (node.getAttribute('aria-expanded') === 'true' || node.getAttribute('data-state') === 'open'));
    const dropdowns = [...document.querySelectorAll('[class*="ModelPickerDropdownContent_"]')]
      .filter(node => node.getClientRects().length > 0);
    const menuId = modelTrigger?.getAttribute('aria-controls');
    const modelDropdown = openTriggers.includes(modelTrigger)
      ? (menuId ? dropdowns.find(node => node.getAttribute('id') === menuId)
        : openTriggers.length === 1 && dropdowns.length === 1 ? dropdowns[0] : null) : null;
    if (root.threadId !== nextThreadId) {
      root.quotaDetailsOpen = false;
      root.refreshError = null;
      root.threadId = nextThreadId;
      root.lastTrigger = null;
      root.lastTriggerIndex = 0;
      usageDialog.reset(root);
      root.nativeSpeedState = null;
      root.visibleModel = null;
      root.visibleModelAt = 0;
    }
    // React may replace the composer card without changing its conversation.
    // That must not erase a verified list or close an already open dialog.
    root.card = card;
    if (!host) {
      host = document.createElement('button');
      host.setAttribute('type', 'button');
      host.setAttribute('data-cockpit-quota-footer', 'true');
      host.setAttribute('data-cockpit-quota-open', 'true');
      host.setAttribute('aria-haspopup', 'dialog');
      host.setAttribute('aria-controls', 'cockpit-quota-details');
      host.setAttribute('aria-label', usageLabels.title);
    }
    // Preserve the original adaptive toolbar gap without changing composer height.
    if (host.parentElement !== document.body) document.body.appendChild(host);
    host.style.display = 'flex';
    if (root.visibleModelFooter !== footer) {
      root.visibleModel = null;
      root.visibleModelAt = 0;
      root.visibleModelFooter = footer;
    }
    const readVisibleModel = () => {
      const nodes = [];
      if (modelTrigger) {
        // The enclosing trigger also contains screen-reader and animated
        // effort layers. Its textContent can repeat the model several times.
        const label = modelTrigger.querySelector('[data-model-selection-label]');
        const id = label?.getAttribute?.('data-model-selection-label')?.trim();
        if (id && label.getClientRects().length) {
          if (acpQuota || usageDialog.platformKind(id)) return id;
          // A bare DeepSeek/GPT ID may still be inside an ACP model group.
          if (classifyModel(id) && !usageDialog.platformKind(modelTrigger.textContent)) return id;
        }
        nodes.push(label);
        nodes.push(modelTrigger.querySelector('[class*="ModelPickerTriggerModelLabel"]'));
        nodes.push(modelTrigger.querySelector('[class*="ModelPickerTriggerModelGroup"]'));
        nodes.push(modelTrigger.querySelector('[class*="ModelPickerTriggerContent"]'));
        nodes.push(modelTrigger);
      }
      if (modelDropdown) {
        nodes.push(modelDropdown.querySelector('[class*="ViewToggleModelLabel"]'));
      }
      let firstLabel = '';
      for (const node of nodes) {
        if (!node || node.getClientRects().length === 0) continue;
        const text = String(node.textContent || '').replace(/\s+/g, ' ').trim();
        if (acpQuota && text) return text;
        // Some Codex versions put the provider on the enclosing model group.
        if (usageDialog.platformKind(text)) return text;
        if (!firstLabel && classifyModel(text)) firstLabel = text;
      }
      return firstLabel;
    };
    const visibleModel = readVisibleModel();
    if (visibleModel) {
      root.visibleModel = visibleModel;
      root.visibleModelAt = Date.now();
      observedModelThisRender = visibleModel;
    }
    const fastNodes = [...footer.querySelectorAll('[data-fast-mode-enabled]')];
    if (modelDropdown) fastNodes.push(...modelDropdown.querySelectorAll('[data-fast-mode-enabled]'));
    const fastNode = fastNodes.find(node => node.getClientRects().length > 0
      && ['true','false'].includes(node.getAttribute('data-fast-mode-enabled')));
    const binding = root.usageState?.__binding;
    const selectionKey = String(root.threadId || '') + '|' + String(binding?.binding || '')
      + '|' + normalizeModel(visibleModel || root.visibleModel || binding?.model);
    const iconTier = nativeIconTier(modelTrigger);
    root.nativeSpeedState = fastNode ? {
      key:selectionKey,enabled:fastNode.getAttribute('data-fast-mode-enabled') === 'true',
      value:fastNode.getAttribute('data-fast-mode-enabled') === 'true'
        ? fastNode.querySelector('[class*="UltrafastIcon_"]') || iconTier === 'ultrafast' ? 'ultrafast' : 'priority' : null,
    } : iconTier ? {key:selectionKey,enabled:true,value:iconTier}
      // Native per-chat choices can reach the renderer before config.toml is
      // updated. Closing the menu is not evidence that its last choice changed.
      : root.nativeSpeedState?.key === selectionKey ? root.nativeSpeedState : null;
    const nativeTier = root.nativeSpeedState;
    const configuredTier = normalizeTier(binding?.serviceTier);
    const selectedTier = nativeTier?.enabled === true ? nativeTier.value
      : nativeTier?.enabled === false && ['priority','ultrafast'].includes(configuredTier) ? 'not-fast' : configuredTier;
    const modelLabel = visibleModel || root.visibleModel;
    const configuredModel = typeof binding?.model === 'string' && binding.model.trim() ? binding.model.trim() : null;
    usageSelectionThisRender = {
      model:configuredModel && (!modelLabel || normalizeModel(modelLabel) === normalizeModel(configuredModel)) ? configuredModel : null,
      serviceTier:selectedTier === 'not-fast' ? null : selectedTier,
    };
    const modelStickyMs = 15000;
    const stickyFresh = Boolean(root.visibleModel) && Date.now() - (root.visibleModelAt || 0) <= modelStickyMs;
    const selectedModel = stickyFresh ? root.visibleModel : (fallbackModel || '');
    const data = root.threadId && root.usageState[root.threadId];
    const platform = acpQuota?.(selectedModel, data);
    const badgeKind = usageState.__acp?.driver || classifyModel(selectedModel) || hostBadgeKind;
    // Only an exact current-thread request-log measurement may supply speed.
    // Rollout token-count intervals include tool/wait time and are never a fallback.
    const measured = binding?.binding && data?.threadId === root.threadId && data.outputSpeed?.threadId === root.threadId
      && data.outputSpeed.binding === binding.binding
      ? data.outputSpeed : null;
    const rate = typeof measured?.tokensPerSecond === 'number' && Number.isFinite(measured.tokensPerSecond)
      && measured.tokensPerSecond > 0 && Number.isInteger(measured.samples) && measured.samples > 0
      && Number.isFinite(measured.observedAtMs) && measured.observedAtMs > 0 ? measured.tokensPerSecond : null;
    const input = measured?.totalInputTokens, cached = measured?.totalCachedTokens;
    const cacheMeasurement = Number.isSafeInteger(input) && input > 0 && Number.isSafeInteger(cached)
      && cached >= 0 && cached <= input ? {input,cached} : null;
    const remote = root.usageState?.__remoteService;
    const relay = remote?.product === 'cockpit-statusline';
    const antigravityQuota = badgeKind === 'antigravity' && (platform != null || !remote);
    const compactMetric = text => antigravityQuota ? text.replace(/\.0(?=%?$)/, '') : text;
    const speedValue = rate === null ? missingLabel : compactMetric(speedDecimal.format(rate));
    const speedStale = rate !== null && Date.now() - measured.observedAtMs > 120000;
    const speed = speedValue + ' tok/s';
    const averageSpeed = rate === null ? missingLabel : speed;
    const cache = cacheMeasurement === null ? missingLabel : formatCachePercent(cacheMeasurement);
    const averageCache = cache;
    const fields = [];
    let scopedQuota = false;
    if (platform) {
      for (const item of platform.fields) {
        const hint = [platform.direct.account, item.label, item.value, platform.direct.updatedText].filter(Boolean).join(' · ');
        fields.push(metricField(item.key, item.label, item.value, hint, {
          tone: quotaTone(item.percent), unknown: item.unknown, stale: usageState.__acp.source?.stale || Boolean(refreshError),
        }));
      }
    } else if (relay) {
      const error = !root.refreshing && usageLabels[usageState.__quotaReadError];
      for (const row of usageDialog.relayFields(remote, formatMoney)) {
        const hint = [remote.serviceName, row.label, row.value, row.reset].filter(Boolean).join(' · ');
        fields.push(metricField(row.key, row.label, row.value, error || hint,
          {tone:quotaTone(row.percent), stale:Boolean(error)}));
      }
    } else if (remote?.product === 'cockpit-tools') {
      const amount = remote.budget?.remainingMicrousd;
      const value = Number.isFinite(amount) ? formatMoney(amount / 1000000, 'USD') : usageLabels.remoteUnlimited;
      fields.push(metricField('remote-budget', usageLabels.remoteBudget, value, usageLabels.remoteBudgetHint,
        { unknown: !remote.budget }));
    } else if (badgeKind === 'workbuddy' || badgeKind === 'antigravity') {
      // A different platform has not served this turn yet. Use its labelled
      // pool until a successful scoped response identifies the account.
      const account = data?.outputSpeed && !measured ? null : measured?.accountQuota;
      for (const item of usageDialog.poolFields(badgeKind, selectedModel, undefined, antigravityQuota, account)) {
        fields.push(metricField(item.key, item.label, item.value, item.title, item));
      }
    } else if (badgeKind === 'deepseek') {
      const line = balanceLines[0];
      const text = balanceLabel + ' ' + (line ? formatMoney(line.totalBalance, line.currency) : missingLabel);
      fields.push(metricField('deepseek', balanceLabel, line ? formatMoney(line.totalBalance, line.currency) : missingLabel, text,
        { unknown: !line }));
    } else if (badgeKind === 'grok') {
      const grokPercent = formatPercent(grokBadgePercent);
      const text = shortProductLabel(grokBadgeProduct) + ' ' + grokPercent;
      fields.push(metricField('grok', shortProductLabel(grokBadgeProduct), grokPercent, quotaOverviewLabel + ' ' + text,
        { tone: quotaTone(grokBadgePercent,'grok'), unknown: !Number.isFinite(grokBadgePercent) }));
    } else {
      const readError = !root.refreshing && usageLabels[usageState.__quotaReadError];
      const choice = usageDialog.footerChoice(root);
      const pinned = choice?.selected?.driver === 'codex' ? choice.selected : null;
      const scope = pinned ? usageLabels.choicePinned : choice || (!remote && accountCount > 1) ? usageLabels.choicePool : '';
      const hint = pinned ? usageLabels.choiceHint : usageLabels.aggregateHint;
      scopedQuota = Boolean(scope);
      if (choice?.readFailed) {
        fields.push(metricField('choice', '', missingLabel, usageLabels.choiceFailed, { unknown:true }));
      } else if (pinned?.paused || pinned?.unavailable) {
        fields.push(metricField('choice', scope, pinned.paused ? usageLabels.choicePaused : missingLabel,
          usageLabels.choiceUnavailable, { unknown:true }));
      } else if (usageDialog.choiceExhausted(pinned, selectedModel)) {
        fields.push(metricField('choice', scope, usageLabels.choiceExhausted, usageLabels.choiceExhaustedHint,
          { tone:'critical' }));
      } else {
        const stale = pinned ? pinned.stale : Boolean(readError);
        const windows = [['five-hour',fiveHourLabel,pinned ? pinned.fiveHour : fiveHourPercent],
          ['weekly',weeklyLabel,pinned ? pinned.weekly : weeklyPercent]];
        for (const [key, label, percent] of windows) {
          if (!Number.isFinite(percent)) continue;
          fields.push(metricField(key, !fields.length && scope ? scope + ' · ' + label : label, formatPercent(percent),
            stale ? (pinned ? usageLabels.providerQuotaStale : readError) : hint,
            { tone: stale && pinned ? null : quotaTone(percent), stale }));
        }
        if (!fields.length) {
          fields.push(metricField('five-hour', scope || fiveHourLabel, missingLabel,
            pinned ? usageLabels.choiceHint : readError || quotaEmptyLabel, { unknown:true }));
          if (!scope) fields.push(metricField('weekly', weeklyLabel, missingLabel, readError || quotaEmptyLabel, { unknown:true }));
        }
      }
    }
    // Keep summary numbers compact without rounding cache hit rates upward.
    const context = platform?.context;
    if (!antigravityQuota && context?.value != null) {
      const field = metricField('context', '', context.value, context.tooltip, {
        usage: true, unknown: context.percent === null,
      });
      field.fill = context.percent ?? '';
      fields.splice(1, 0, field);
    }
    let quotaFieldCount = platform || antigravityQuota || relay || scopedQuota ? 1 : fields.length;
    const cacheShort = compactMetric(cache);
    const sampleTime = rate !== null ? new Date(measured.observedAtMs).toLocaleString() : '';
    if (rate !== null) fields.push(metricField('speed', '', speedValue, usageLabels.speedHint
      + (speedStale ? ' ' + usageLabels.recent : '') + (sampleTime ? ' · ' + sampleTime : ''),
      { usage: true, stale: speedStale, unit: 'tok/s', unknown: rate === null }));
    if (Number.isSafeInteger(measured?.firstResponseMs) && measured.firstResponseMs >= 0) {
      fields.push(metricField('first-response', usageLabels.firstResponse, String(measured.firstResponseMs),
        usageLabels.firstResponse, { usage: true, unit: 'ms' }));
    }
    if (cacheMeasurement !== null) fields.push(metricField('cache', usageLabels.cacheShort, cacheShort, usageLabels.cacheHint,
      { usage: true, stale:speedStale, unknown: cacheMeasurement === null }));
    const progress = root.hostAvailable && root.threadId && usageState.__acpProgress?.[root.threadId];
    const activity = footerActivity(progress, labels.acpProgressLabels, usageState.__acp, acpPools);
    if (activity) {
      fields.splice(0, fields.length, activity);
      quotaFieldCount = 1;
    }
    host.setAttribute('data-cockpit-activity', activity?.help ? 'help' : activity ? 'true' : 'false');
    host.setAttribute('aria-label', activity ? activity.hint : usageLabels.title);
    let placement = null;
    // Keep the original measured gap. Yield cache first, then speed, without
    // moving native controls or changing the composer's height.
    for (let count = fields.length; count >= quotaFieldCount; count--) {
      // Keep stable nodes and measure the whole strip, including its shared shell.
      syncMetrics(host, fields, count);
      placement = badgeLayout.place(root, host, footer, permissions, Boolean(activity));
      if (placement) break;
    }
    if (!placement) root.quotaDetailsOpen = false;
    host.setAttribute('aria-expanded', String(Boolean(root.quotaDetailsOpen)));
    host.onclick = activity?.help ? () => { root.runtimeHelp = nextThreadId; }
      : () => setDetailsOpen(!root.quotaDetailsOpen, host);
    if (!details) {
      details = document.createElement('section');
      details.setAttribute('id', 'cockpit-quota-details');
      details.setAttribute('data-cockpit-quota-details', 'true');
      details.setAttribute('role', 'dialog');
      details.setAttribute('aria-modal', 'false');
      details.setAttribute('aria-label', usageLabels.title);
      document.body.appendChild(details);
    }
    details.style.display = root.quotaDetailsOpen ? 'flex' : 'none';
    if (root.quotaDetailsOpen) {
      usageDialog.render(root, details, {
        badgeKind, selectedModel, speed, averageSpeed, cache, averageCache, formatMoney, shortProductLabel,
        allowChoice: (home || Boolean(nextThreadId)) && !platform && !usageState.__remoteService && Boolean(binding?.binding),
        direct: platform?.direct, locale: platform?.locale, showSessionMetrics: !platform || measured != null,
        contextLabel: platform?.contextLabel, contextDetail: context?.amount,
        accountBadge: platform && usageDialog.accountBadge(platform.direct.plan, badgeKind),
      });
      details.querySelector('[data-cockpit-quota-close]').onclick = () => setDetailsOpen(false);
      const refreshButton = details.querySelector('[data-cockpit-quota-refresh]');
      refreshButton.onclick = () => {
        if (root.refreshing || root.hostAvailable === false) return;
        root.refreshError = null;
        if (!platform) usageDialog.refresh(root);
        root.refreshRequestToken = Date.now().toString(36) + '-' + Math.random().toString(36).slice(2);
        root.refreshing = true;
        root.render();
      };
      usageDialog.place(details, host);
    }
  }
  root.render = render;
  root.scheduleRender = () => {
    if (root.renderScheduled) return;
    root.renderScheduled = true;
    requestAnimationFrame(() => { root.renderScheduled = false; root.render(); });
  };
  if (!root.resizeHandler) {
    root.resizeHandler = () => root.scheduleRender();
    window.addEventListener('resize', root.resizeHandler, {passive:true});
  }
  if (!root.scrollHandler) {
    root.scrollHandler = () => root.scheduleRender();
    window.addEventListener('scroll', root.scrollHandler, {passive:true,capture:true});
  }
  if (!root.focusHandler) {
    root.focusHandler = () => root.scheduleRender();
    window.addEventListener('focusin', root.focusHandler);
  }
  if (!root.keyHandler) {
    root.keyHandler = event => {
      if (event.key === 'Escape' && root.quotaDetailsOpen) {
        event.preventDefault();
        if (!usageDialog.dismissPicker(root)) setDetailsOpen(false);
      }
    };
    window.addEventListener('keydown', root.keyHandler);
  }
  badgeLayout.bindOutsideDismiss(root, () => root.quotaDetailsOpen, () => setDetailsOpen(false, null, false));
  if (!root.observer) {
    root.observer = new MutationObserver(mutations => {
      const relevant = mutations.some(mutation => {
        if (mutation.target.closest?.(ownSelector)) return false;
        if (mutation.type !== 'childList') return true;
        // A composer refresh can remove only our portal from document.body.
        // Ignore our own moves and metric edits, but recreate a detached button.
        if ([...mutation.removedNodes].some(node => !node.isConnected &&
          node.matches?.('[data-cockpit-quota-footer]'))) return true;
        // A picker can replace just its text node when the model changes.
        if (mutation.target.closest?.('[data-composer-navigation-target="reasoning"]')) return true;
        const changed = [...mutation.addedNodes, ...mutation.removedNodes];
        return changed.some(node => node.nodeType === 1 && !node.matches?.(ownSelector));
      });
      if (relevant) root.scheduleRender();
    });
    root.observer.observe(document.documentElement, {childList:true,subtree:true,characterData:true,attributes:true,
      attributeFilter:['class','style','hidden','aria-hidden','aria-expanded','data-state','data-fast-mode-enabled','data-dictation-view','data-above-composer-conversation-id','data-composer-placement','data-composer-navigation-target','data-model-selection-label','data-app-action-sidebar-thread-selected','data-app-action-sidebar-thread-id']});
  }
  const styleText = footerStyles + dialogStyles;
  let style = document.querySelector('[data-cockpit-quota-style]');
  if (!style) {
    style = document.createElement('style');
    style.setAttribute('data-cockpit-quota-style', 'true');
    document.head.appendChild(style);
  }
  if (style.textContent !== styleText) {
    style.textContent = styleText;
    const details = document.querySelector('[data-cockpit-quota-details]');
    if (details) delete details.__cockpitDialogSize;
  }
  if (!root.watchdogTimer) {
    root.watchdogTimer = window.setInterval(() => {
      const hostAvailable = Date.now() - (root.hostHeartbeatAt || 0) <= hostHeartbeatTimeoutMs;
      const phase = root.usageState?.__acpProgress?.[root.threadId]?.phase;
      if (hostAvailable && phase && phase !== 'unavailable') root.scheduleRender();
      if (root.hostAvailable === hostAvailable && (hostAvailable || (!root.refreshing && !root.refreshRequestToken))) return;
      root.hostAvailable = hostAvailable;
      if (!hostAvailable) {
        root.refreshing = false;
        root.refreshRequestToken = null;
      }
      root.render();
    }, 1000);
  }
  render();
  const runtimeHelp = Boolean(root.runtimeHelp && root.runtimeHelp === root.threadId);
  root.runtimeHelp = null;
  return {runtimeHelp, refreshRequestToken: pendingRefreshToken, selectedModel: observedModelThisRender, usageSelection:usageSelectionThisRender,
    threadId: root.threadId || null, dialogRequest: acpQuota ? null : usageDialog.query(root)};
})()
