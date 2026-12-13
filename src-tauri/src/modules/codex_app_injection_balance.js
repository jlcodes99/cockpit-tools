(() => {
  const badgeLayout = __COCKPIT_BADGE_LAYOUT__;
  const usageMetrics = __COCKPIT_USAGE_METRICS__;
  const hostHeartbeatTimeoutMs = 8000;
  return (state, labels) => {
    const { balance, refreshInProgress, handledRefreshToken } = state;
    const { balanceLabel, accountBalanceLabel, totalBalanceLabel, grantedBalanceLabel,
        toppedUpBalanceLabel, availableLabel, unavailableLabel, refreshLabel, closeLabel } = labels;
    const root = window.__cockpitDeepSeekBalance || (window.__cockpitDeepSeekBalance = {});
    root.hostHeartbeatAt = Date.now();
    root.hostAvailable = true;
    root.hasBalance = Boolean(balance);
    // 余额注入运行期间不再叠加 API 服务额度徽章：清掉切换绑定后残留的宿主、定时器与
    // 额度脚本专属状态，共享命名空间里的模型注入字段保持不变。
    const staleQuotaRoot = window.__cockpitCodexInjection;
    if (staleQuotaRoot) {
      if (staleQuotaRoot.watchdogTimer) window.clearInterval(staleQuotaRoot.watchdogTimer);
      if (staleQuotaRoot.observer) staleQuotaRoot.observer.disconnect();
      if (staleQuotaRoot.resizeHandler) window.removeEventListener('resize', staleQuotaRoot.resizeHandler);
      if (staleQuotaRoot.scrollHandler) window.removeEventListener('scroll', staleQuotaRoot.scrollHandler, true);
      if (staleQuotaRoot.keyHandler) window.removeEventListener('keydown', staleQuotaRoot.keyHandler);
      if (staleQuotaRoot.focusHandler) window.removeEventListener('focusin', staleQuotaRoot.focusHandler);
      if (staleQuotaRoot.outsidePointerHandler) window.removeEventListener('pointerdown', staleQuotaRoot.outsidePointerHandler, true);
      badgeLayout.disconnect(staleQuotaRoot);
      for (const key of ['keyHandler', 'focusHandler', 'outsidePointerHandler', 'statuslineVersion', 'layoutCard', 'card', 'threadId', 'usageState', 'poolState', 'lastTrigger', 'lastTriggerIndex', 'refreshError', 'refreshResultKey']) delete staleQuotaRoot[key];
      delete staleQuotaRoot.watchdogTimer;
      delete staleQuotaRoot.observer;
      delete staleQuotaRoot.resizeHandler;
      delete staleQuotaRoot.layoutObserver;
      delete staleQuotaRoot.layoutNodes;
      delete staleQuotaRoot.scrollHandler;
      delete staleQuotaRoot.render;
      delete staleQuotaRoot.scheduleRender;
      delete staleQuotaRoot.renderScheduled;
      delete staleQuotaRoot.providerName;
      delete staleQuotaRoot.weeklyPercent;
      delete staleQuotaRoot.fiveHourPercent;
      delete staleQuotaRoot.refreshRequestToken;
      delete staleQuotaRoot.refreshing;
      delete staleQuotaRoot.quotaDetailsOpen;
      delete staleQuotaRoot.layoutFooter;
      delete staleQuotaRoot.layoutPermissions;
      delete staleQuotaRoot.visibleModelFooter;
    }
    document.querySelectorAll('[data-cockpit-quota-footer], [data-cockpit-quota-details]').forEach((node) => node.remove());
    const pendingRefreshToken = typeof root.refreshRequestToken === 'string' && root.refreshRequestToken !== handledRefreshToken
      ? root.refreshRequestToken
      : null;
    root.refreshing = refreshInProgress || Boolean(pendingRefreshToken);
    if (handledRefreshToken && root.refreshRequestToken === handledRefreshToken) root.refreshRequestToken = null;
    const escapeHtml = (value) => String(value ?? '').replace(/[&<>"']/g, (char) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
    const currencySymbol = (code) => {
      const key = String(code || '').toUpperCase();
      if (key === 'CNY' || key === 'RMB') return '¥';
      if (key === 'USD') return '$';
      if (key === 'EUR') return '€';
      return '';
    };
    const formatMoney = (value, currency) => {
      if (!Number.isFinite(value)) return '—';
      const symbol = currencySymbol(currency);
      const amount = Number(value).toFixed(2);
      return symbol ? symbol + amount : (currency ? amount + ' ' + String(currency) : amount);
    };
    const render = () => {
      let host = document.querySelector('[data-cockpit-deepseek-balance]');
      let details = document.querySelector('[data-cockpit-deepseek-balance-details]');
      const card = usageMetrics.visibleCard(root.card);
      const footer = usageMetrics.composerFooter(card);
      const permissions = footer && [...footer.querySelectorAll('[data-composer-navigation-target="permissions"]')].find((node) => node.getClientRects().length > 0);
      if (root.card !== card) root.detailsOpen = false;
      root.card = card;
      if (!permissions || !footer || !balance) {
        if (host) host.style.display = 'none';
        if (details) details.style.display = 'none';
        root.detailsOpen = false;
        badgeLayout.disconnect(root);
        return;
      }
      if (!host) {
        host = document.createElement('div');
        host.setAttribute('data-cockpit-deepseek-balance', 'true');
        document.body.appendChild(host);
      }
      if (!details) {
        details = document.createElement('div');
        details.setAttribute('data-cockpit-deepseek-balance-details', 'true');
        document.body.appendChild(details);
      }
      const permissionsRect = permissions.getBoundingClientRect();
      host.style.cssText = 'position:fixed;transform:translate(-50%,-50%);z-index:2;display:flex;align-items:center;justify-content:center;gap:6px;width:max-content;color:var(--color-token-text-secondary,#737373);font-size:12px;line-height:1;white-space:nowrap;pointer-events:none;';
      const badgeStyle = 'display:inline-flex;align-items:center;gap:6px;height:24px;border:1px solid var(--color-token-border-subtle,rgba(127,127,127,.20));border-radius:999px;padding:0 9px;background:var(--color-token-main-surface-primary,rgba(127,127,127,.10));color:inherit;font:inherit;box-shadow:0 1px 2px rgba(0,0,0,.08);backdrop-filter:blur(8px);font-weight:500;cursor:pointer;pointer-events:auto;';
      const currency = balance.currency || null;
      const totalText = formatMoney(balance.totalBalance, currency);
      const badgeHtml = '<button type="button" data-cockpit-deepseek-balance-open style="' + badgeStyle + '"><span style="width:6px;height:6px;border-radius:999px;background:#3b82f6"></span>' + escapeHtml(balanceLabel) + ' ' + escapeHtml(totalText) + '</button>'
        + '<button type="button" data-cockpit-deepseek-balance-refresh title="' + escapeHtml(refreshLabel) + '" aria-label="' + escapeHtml(refreshLabel) + '" style="display:inline-flex;align-items:center;justify-content:center;width:24px;height:24px;border:1px solid var(--color-token-border-subtle,rgba(127,127,127,.20));border-radius:999px;padding:0;background:var(--color-token-main-surface-primary,rgba(127,127,127,.10));color:inherit;box-shadow:0 1px 2px rgba(0,0,0,.08);backdrop-filter:blur(8px);cursor:pointer;pointer-events:auto;"><svg data-cockpit-deepseek-balance-refresh-icon viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6v5h-5"></path><path d="M4 18v-5h5"></path><path d="M6.1 9a7 7 0 0 1 11.6-2.6L20 11"></path><path d="M4 13l2.3 4.6A7 7 0 0 0 17.9 15"></path></svg></button>';
      if (host.innerHTML !== badgeHtml) host.innerHTML = badgeHtml;
      const placement = badgeLayout.place(root, host, footer, permissions);
      if (!placement) root.detailsOpen = false;
      const badgeAnchorLeft = placement ? placement.left : 0;
      const row = (label, value) => '<div style="display:flex;align-items:center;justify-content:space-between;gap:9px;padding:6px 0;border-bottom:1px solid var(--color-token-border-subtle,rgba(127,127,127,.10));"><span style="color:var(--color-token-text-secondary,#737373);font-weight:500;white-space:nowrap;">' + escapeHtml(label) + '</span><span style="color:var(--color-token-text-secondary,#737373);text-align:right;white-space:nowrap;">' + escapeHtml(value) + '</span></div>';
      details.style.cssText = 'position:fixed;z-index:4;width:min(240px,calc(100vw - 24px));box-sizing:border-box;padding:9px 11px;border:1px solid var(--color-token-border-subtle,rgba(127,127,127,.16));border-radius:10px;background:var(--color-token-main-surface-primary,#fff);color:var(--color-token-text-secondary,#737373);box-shadow:0 4px 14px rgba(0,0,0,.09);font-family:inherit;font-size:12px;line-height:1.3;letter-spacing:normal;pointer-events:auto;';
      details.style.left = badgeAnchorLeft + 'px';
      details.style.top = Math.max(12, Math.round(permissionsRect.top - 2)) + 'px';
      details.style.transform = 'translate(-50%,-100%)';
      details.style.display = root.detailsOpen ? 'block' : 'none';
      if (root.detailsOpen) {
        const detailsHtml = '<div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin:0 0 4px;padding-bottom:6px;border-bottom:1px solid var(--color-token-border-subtle,rgba(127,127,127,.10));"><span style="display:inline-flex;align-items:center;gap:6px;font-size:12px;font-weight:500;color:var(--color-token-text-secondary,#737373);"><i style="width:6px;height:6px;border-radius:999px;background:#3b82f6;box-shadow:0 0 0 2px rgba(59,130,246,.12);"></i>' + escapeHtml(accountBalanceLabel) + '</span><button type="button" data-cockpit-deepseek-balance-close aria-label="' + escapeHtml(closeLabel) + '" title="' + escapeHtml(closeLabel) + '" style="display:inline-flex;align-items:center;justify-content:center;width:18px;height:18px;border:0;border-radius:4px;background:transparent;color:var(--color-token-text-secondary,#737373);font:inherit;font-size:14px;line-height:1;cursor:pointer;padding:0;opacity:.72;">×</button></div>'
          + '<div>'
          + row(totalBalanceLabel, totalText)
          + row(grantedBalanceLabel, formatMoney(balance.grantedBalance, currency))
          + row(toppedUpBalanceLabel, formatMoney(balance.toppedUpBalance, currency))
          + '</div>'
          + '<div style="display:flex;justify-content:space-between;gap:10px;padding-top:7px;font-size:11px;opacity:.78;"><span>' + escapeHtml(balance.isAvailable ? availableLabel : unavailableLabel) + '</span><span>' + escapeHtml(currency || '') + '</span></div>';
        if (details.innerHTML !== detailsHtml) details.innerHTML = detailsHtml;
      }
      const openButton = host.querySelector('[data-cockpit-deepseek-balance-open]');
      if (openButton) openButton.onclick = () => { root.detailsOpen = !root.detailsOpen; root.render(); };
      const closeButton = details.querySelector('[data-cockpit-deepseek-balance-close]');
      if (closeButton) closeButton.onclick = () => { root.detailsOpen = false; root.render(); };
      const refreshButton = host.querySelector('[data-cockpit-deepseek-balance-refresh]');
      if (refreshButton) {
        const refreshDisabled = root.refreshing || root.hostAvailable === false;
        refreshButton.disabled = refreshDisabled;
        refreshButton.style.cursor = refreshDisabled ? 'not-allowed' : 'pointer';
        refreshButton.style.opacity = root.refreshing ? '.7' : (root.hostAvailable === false ? '.45' : '1');
        const refreshIcon = refreshButton.querySelector('[data-cockpit-deepseek-balance-refresh-icon]');
        if (refreshIcon) refreshIcon.style.animation = root.refreshing ? 'cockpit-quota-spin .8s linear infinite' : 'none';
        refreshButton.onclick = () => {
          if (refreshDisabled) return;
          root.refreshRequestToken = Date.now().toString(36) + '-' + Math.random().toString(36).slice(2);
          root.refreshing = true;
          root.render();
        };
      }
    };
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
    badgeLayout.bindOutsideDismiss(root, () => root.detailsOpen, () => {
      root.detailsOpen = false;
      root.render();
    });
    if (!root.observer) {
      root.observer = new MutationObserver((mutations) => {
        const host = document.querySelector('[data-cockpit-deepseek-balance]');
        const details = document.querySelector('[data-cockpit-deepseek-balance-details]');
        if (host && mutations.every((mutation) => mutation.target === host || host.contains(mutation.target) || (details && (mutation.target === details || details.contains(mutation.target))))) return;
        root.scheduleRender();
      });
      root.observer.observe(document.documentElement, {childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['class','style','hidden','aria-hidden','data-state','data-dictation-view']});
    }
    if (!document.querySelector('[data-cockpit-quota-style]')) {
      const style = document.createElement('style');
      style.setAttribute('data-cockpit-quota-style', 'true');
      style.textContent = '@keyframes cockpit-quota-spin{to{transform:rotate(360deg)}}';
      document.head.appendChild(style);
    }
    if (!root.watchdogTimer) {
      root.watchdogTimer = window.setInterval(() => {
        const hostAvailable = Date.now() - (root.hostHeartbeatAt || 0) <= hostHeartbeatTimeoutMs;
        if (root.hostAvailable === hostAvailable && (hostAvailable || (!root.refreshing && !root.refreshRequestToken))) return;
        root.hostAvailable = hostAvailable;
        if (!hostAvailable) {
          root.refreshing = false;
          root.refreshRequestToken = null;
        }
        if (root.render) root.render();
      }, 1000);
    }
    render();
    return {refreshRequestToken: pendingRefreshToken};
    };
})()
