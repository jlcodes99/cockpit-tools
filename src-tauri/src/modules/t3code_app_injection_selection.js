(() => {
  function normalizeLoopbackOrigin(raw) {
    if (typeof raw !== 'string') return '';
    const match = raw.trim().match(/^(https?):\/\/(\[[^\]]+\]|[^/:?#]+)(?::(\d+))?/i);
    if (!match) return '';
    const protocol = match[1].toLowerCase();
    const host = match[2].toLowerCase();
    const normalizedHost = host === 'localhost' || host === '::1' || host === '[::1]' ? '127.0.0.1' : host;
    const port = match[3] || (protocol === 'https' ? '443' : '80');
    return `${protocol}://${normalizedHost}:${port}`;
  }

  function readSelection(picker, state) {
    if (!picker) return null;
    const fiberKey = Object.keys(picker).find(key =>
      key.startsWith('__reactFiber$') || key.startsWith('__reactInternalInstance$'));
    for (let fiber = fiberKey ? picker[fiberKey] : null; fiber; fiber = fiber.return) {
      const props = fiber.memoizedProps;
      if (!props?.isComposerOwned || typeof props.activeInstanceId !== 'string' ||
          typeof props.model !== 'string' || !Array.isArray(props.instanceEntries)) continue;

      const entry = props.instanceEntries.find(item => item.instanceId === props.activeInstanceId);
      if (!entry) return null;
      // ACP shares one native driver across providers. Resolve only the instance
      // in Cockpit's local workspace so quotas and switches use the same account.
      const managedAcp = entry.driverKind === 'acpRegistry' && state?.environmentId &&
        props.environmentId === state.environmentId
        ? state.workspace?.providerInstances?.find(row => row.instanceId === entry.instanceId)
        : null;
      const instanceOptions = props.modelOptionsByInstance?.get?.(entry.instanceId);
      const effectiveModel = props.model === 'antigravity-default'
        ? (instanceOptions?.find(item => item.isDefault)?.slug ||
           entry.snapshot?.models?.find(item => item.isDefault)?.slug ||
           props.model)
        : props.model;
      const option = instanceOptions?.find(item => item.slug === effectiveModel);
      const nativeOption = entry.snapshot?.models?.find(item => item.slug === effectiveModel);
      const thread = readActiveThread(fiber, props.environmentId);
      const threadModel = thread?.modelSelection;
      const sameModel = threadModel?.instanceId === entry.instanceId &&
        (threadModel.model === props.model || threadModel.model === effectiveModel);
      return {
        environmentId: props.environmentId,
        threadId: thread?.id ?? null,
        contextProviderThreadId: sameModel ? thread.activeProviderThreadId ?? null : null,
        instanceId: entry.instanceId,
        driver: managedAcp?.driver ?? entry.driverKind,
        supportsQuota: Boolean(managedAcp) || ['codex', 'antigravity', 'claudeAgent', 'grok'].includes(entry.driverKind),
        managedAcp: Boolean(managedAcp),
        name: entry.label || entry.displayName || entry.snapshot?.displayName || entry.driverKind,
        model: effectiveModel,
        modelLabel: option?.name || option?.label || option?.displayName || effectiveModel,
        effort: entry.driverKind === 'antigravity'
          ? readAntigravityEffort(fiber, entry.instanceId, effectiveModel,
              option?.capabilities?.optionDescriptors ?? nativeOption?.capabilities?.optionDescriptors)
          : null,
        snapshot: entry.snapshot,
        instanceEntries: props.instanceEntries,
        multiple: Array.isArray(props.selectedModels ?? props.multipleModelSelections) &&
          (props.selectedModels ?? props.multipleModelSelections).length > 1,
      };
    }
    return null;
  }

  function providerStatus(entries, gateways) {
    return entries.filter(entry => entry.snapshot && typeof entry.instanceId === 'string').slice(0, 256)
      .map(({ instanceId, snapshot }) => {
        const endpointOrigin = normalizeLoopbackOrigin(snapshot.auth?.endpoint);
        return {
          instanceId,
          accountEmail: snapshot.auth?.email,
          workspaceId: snapshot.auth?.workspaceId,
          authStatus: snapshot.auth?.status,
          installed: snapshot.installed,
          version: snapshot.version,
          status: snapshot.status,
          checkedAt: snapshot.checkedAt,
          message: snapshot.message,
          modelCount: !snapshot.modelsRetained && Array.isArray(snapshot.models) ? snapshot.models.length : 0,
          availability: snapshot.availability ?? (snapshot.status === 'ready' ? 'available' : undefined),
          matchesGateway: Boolean(endpointOrigin && gateways?.some(row =>
            row.instanceId === instanceId && normalizeLoopbackOrigin(row.usage?.origin) === endpointOrigin)),
        };
      });
  }

  function readActiveThread(fiber, environmentId) {
    for (let node = fiber; node; node = node.return) {
      const props = node.memoizedProps;
      if (props?.environmentId === environmentId && props.routeKind === 'server' &&
          typeof props.activeThreadId === 'string' && props.activeThread?.id === props.activeThreadId) {
        return props.activeThread;
      }
    }
    return null;
  }

  const slug = value => String(value ?? '').trim().toLowerCase().replaceAll(/[^a-z0-9]+/g, '-');

  function readAntigravityEffort(fiber, instanceId, model, descriptors) {
    const reasoning = descriptors?.find(option => option.type === 'select' && option.role === 'reasoning');
    if (!reasoning) return null;
    const optionValue = selection => selection?.instanceId === instanceId && selection.model === model
      ? selection.options?.find(option => option.id === reasoning.id)?.value
      : undefined;
    let reported;
    let selected;
    for (let node = fiber; node; node = node.return) {
      const props = node.memoizedProps;
      selected = optionValue(props?.selectedModelSelection);
      if (typeof selected === 'string') break;
      reported ??= optionValue(props?.reportedModelSelection);
    }
    const value = selected ?? reported ?? reasoning.currentValue;
    if (typeof value !== 'string') return null;
    const level = slug(value).match(/(?:^|-)(minimal|low|medium|high|xhigh|max)$/);
    return level?.[1] ?? null;
  }

  function antigravityFamily(value) {
    const id = slug(value);
    if (/^(3p|claude|gpt)(-|$)/.test(id)) return '3p';
    // Argon retired into the shared Gemini pool; Carbon keeps its own pool.
    if (/^carbon(-|$)|^gemini-.*\bcarbon\b/.test(id)) return 'carbon';
    if (/^gemini(-|$)/.test(id)) return 'gemini';
    return null;
  }

  function bucket(id) {
    const match = slug(id).match(/^(3p|claude|carbon|gemini(?:-carbon(?:-wtu)?)?)-(5h|weekly)$/);
    return match ? { family: antigravityFamily(match[1]), period: match[2] } : null;
  }

  function quotaModel(value) {
    return slug(value).replace(/-(minimal|low|medium|high|xhigh|max|thinking)$/, '');
  }

  function orchestratorSelection(model, modelLabel) {
    const label = String(modelLabel ?? '').split(/\s*·\s*/, 1)[0].trim();
    const orchestrator = /^orchestrator(?:\s+(.+))?$/i.exec(label);
    const modelId = quotaModel(model);
    const variantId = /^(?:gemini-pro-)?orchestrator(?:-(neon|carbon|argon))?$/.exec(modelId) ??
      /^gemini-(neon|carbon|argon)-orchestrator$/.exec(modelId);
    if (!orchestrator && !variantId) return null;

    const planner = orchestrator?.[1];
    const ids = [model, label];
    if (/^(?:Default \(Gemini Pro\)|The Orchestrator's own planner)$/i.test(planner)) {
      return { ids: [...ids, 'Orchestrator'], plannerLabel: null };
    }
    const variant = planner?.match(/^\((neon|carbon|argon)\)$/i)?.[1].toLowerCase() ?? variantId?.[1];
    if (variant) ids.push(`Orchestrator (${variant})`, `orchestrator-${variant}`, `gemini-pro-orchestrator-${variant}`);
    const variantPlanner = variant && `Gemini 4 ${variant[0].toUpperCase()}${variant.slice(1)}`;
    return { ids, plannerLabel: planner && !planner.startsWith('(') ? planner : variantPlanner };
  }

  function isRetiredArgonWindow(id) {
    const raw = String(id ?? '').trim().toLowerCase();
    return raw === 'argon:weekly' || raw === 'argon:5h' ||
      (raw.startsWith('gemini-argon-') && (raw.endsWith('-weekly') || raw.endsWith('-5h')));
  }

  function isRetiredArgonGroup(id) {
    const raw = String(id ?? '').trim().toLowerCase();
    return raw === 'argon' || raw === 'gemini-argon' || raw === 'gemini-argon-wtu';
  }

  function reportedGroupWindows(groups, availableWindows, models, family) {
    const candidates = (groups ?? []).filter(item => !isRetiredArgonGroup(item.id));
    const group = candidates.find(item => item.models?.some(model => models.has(quotaModel(model)))) ??
      candidates.find(item => family !== undefined && !item.models?.length && antigravityFamily(item.id) === family) ??
      (family === 'gemini' && (groups ?? []).some(item => isRetiredArgonGroup(item.id))
        ? candidates.find(item => antigravityFamily(item.id) === 'gemini')
        : undefined);
    if (!group) return [];
    return group.windows
      .filter(entry => !isRetiredArgonWindow(entry.id))
      .map(entry => {
        const source = availableWindows.find(window => window.id === entry.id);
        return {
          id: entry.id, label: source?.label || group.name, resetTime: source?.resetTime,
          period: entry.period, remainingPercent: entry.percentage,
        };
      }).filter(window => Number.isFinite(window.remainingPercent));
  }

  function displayGroupWindows(windows) {
    const byPeriod = new Map();
    for (const window of windows) {
      const period = window.period || bucket(window.id)?.period;
      const key = period || window.id;
      if (!byPeriod.has(key) || window.remainingPercent < byPeriod.get(key).remainingPercent) {
        const shortLabel = period === '5h' ? '5h' : period === 'weekly' ? '7d' : undefined;
        byPeriod.set(key, { ...window, shortLabel });
      }
    }
    const main = ['5h', 'weekly'].flatMap(period => {
      const window = byPeriod.get(period);
      byPeriod.delete(period);
      return window ? [window] : [];
    });
    return [...main, ...byPeriod.values()];
  }

  function relevantWindows(windows, selection, groups) {
    const available = (windows || []).filter(window =>
      Number.isFinite(window.remainingPercent) || Number.isFinite(window.remainingAmount));
    let { model, modelLabel } = selection;
    const orchestrator = selection.driver === 'antigravity' && orchestratorSelection(model, modelLabel);
    if (orchestrator) {
      const exactModels = new Set(orchestrator.ids.map(slug).filter(Boolean));
      const models = new Set(orchestrator.ids.map(quotaModel).filter(Boolean));
      const matchesModel = id => exactModels.has(slug(id));
      const scoped = available.filter(window => !window.modelIds?.length || window.modelIds.some(matchesModel));
      const reported = reportedGroupWindows(groups, scoped, models);
      if (reported.length) return displayGroupWindows(reported);
      const individual = scoped.filter(window => !isRetiredArgonWindow(window.id) &&
        (matchesModel(window.id) || window.modelIds?.some(matchesModel)));
      if (individual.length) return individual;
      if (!orchestrator.plannerLabel) return [];

      // Scope the original quota windows to the planner only after checking Orchestrator's own quota.
      modelLabel = orchestrator.plannerLabel;
      model = quotaModel(modelLabel);
    }

    const valid = available.filter(window => !window.modelIds?.length || window.modelIds.includes(model));
    if (selection.driver === 'claudeAgent') {
      const sonnet = /^claude-sonnet(-|$)/.test(slug(model));
      return valid.filter(window => window.id !== 'sonnet-weekly' || sonnet);
    }
    if (selection.driver !== 'antigravity') return valid;

    const modelIds = [model, modelLabel];
    const family = modelIds.map(antigravityFamily).find(Boolean);
    const models = new Set(modelIds.map(quotaModel).filter(Boolean));
    const reported = reportedGroupWindows(groups, valid, models, family);
    if (reported.length) return displayGroupWindows(reported);
    if (!family) return [];

    const isGpt = modelIds.some(id => /^gpt(-|$)/.test(slug(id)));
    const groupMatch = window => bucket(window.id)?.family === family &&
      !(isGpt && /^claude-/.test(window.id));
    // Explicit membership can displace the legacy bucket/model naming.
    const permittedLegacy = valid.filter(window => !groups?.some(group =>
      group.models?.length && group.windows.some(entry => entry.id === window.id)));
    const matching = permittedLegacy.filter(groupMatch);
    if (matching.length) return displayGroupWindows(matching);

    // Historical cache entries can predate group members. Google's shared
    // Gemini allowance covers these documented models when the account only
    // reports the shared bucket. An independent bucket always takes precedence.
    if ([...models].some(model => /^gemini-(4-(neon|carbon|argon|hydrogen)|3-8-flash)$/.test(model))) {
      const shared = permittedLegacy.filter(window => bucket(window.id)?.family === 'gemini');
      if (shared.length) return displayGroupWindows(shared);
    }
    const exactModels = new Set(modelIds.map(slug).filter(Boolean));
    if (selection.effort) {
      // The ACP picker sends a base model and a separate reasoning level. Older
      // Antigravity quota records may include that level in the model ID.
      const effortModels = new Set(Array.from(exactModels)
        .filter(id => antigravityFamily(id) === family && !/-(minimal|low|medium|high|xhigh|max)$/.test(id))
        .map(id => `${id}-${selection.effort}`));
      const effortWindows = valid.filter(window => effortModels.has(slug(window.id)));
      if (effortWindows.length) return effortWindows;
    }
    return valid.filter(window => exactModels.has(slug(window.id)) ||
      window.modelIds?.includes(model) ||
      // Older upstream snapshots supply per-family reported limits without model IDs.
      (family !== 'carbon' &&
        window.id === (family === 'gemini' ? 'gemini-quota' : isGpt ? 'gpt-quota' : 'claude-quota')));
  }

  function windowPeriod(window) {
    const raw = window.label || '';
    if (window.id === 'sonnet-weekly' || /^sonnet\b.*\b(7d|weekly)/i.test(raw)) return 'sonnet-weekly';
    if (window.period === '5h' || window.windowDurationMins === 300 || /(?:^|-)5h$/i.test(window.id) ||
        /^(?:5\s*h(?:our)?s?|five[\s-]*hour)(?:\s+limit)?(?:\s+remaining)?$/i.test(raw)) return '5h';
    if (window.kind === 'weekly' || window.period === 'weekly' || /(?:^|-)(?:weekly|7d)$/i.test(window.id) ||
        /^(?:7\s*d(?:ays?)?|weekly)(?:\s+limit)?(?:\s+remaining)?$/i.test(raw)) return 'weekly';
    return null;
  }

  function detailWindowLabel(window, customLabels = labels) {
    const raw = window.label || '';
    if (window.id === 'credits') return customLabels.credits || raw;
    switch (windowPeriod(window)) {
      case 'sonnet-weekly': return customLabels.sonnetWeeklyRemaining || raw;
      case '5h': return customLabels.fiveHourRemaining || customLabels.fiveHour || raw;
      case 'weekly': return customLabels.weeklyRemaining || customLabels.weekly || raw;
      default: return raw;
    }
  }

  function windowLabel(window) {
    if (window.id === 'credits') return labels.credits;
    const label = window.shortLabel || window.label;
    const period = windowPeriod(window);
    if (period === 'weekly' || period === 'sonnet-weekly' || /^(7d|weekly)$/i.test(label)) return labels.weekly;
    if (period === '5h') return '5h';
    if (/^[0-9]+[mhdw]$/i.test(label)) return label;
    if (Number.isFinite(window.remainingAmount)) return label;
    // Model-level records may report a percentage without specifying a quota period.
    return '';
  }

  function resolveLocale(locale) {
    if (typeof locale !== 'string' || !locale) return undefined;
    try {
      new Intl.DateTimeFormat(locale);
      return locale;
    } catch {
      return undefined;
    }
  }

  function timestampDate(value) {
    const timestamp = typeof value === 'number' && Math.abs(value) < 1e11 ? value * 1000 : value;
    const date = typeof timestamp === 'number' || typeof timestamp === 'string' ? new Date(timestamp) : null;
    return date && Number.isFinite(date.getTime()) ? date : null;
  }

  const clockOptions = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' };
  const dateOptions = { month: '2-digit', day: '2-digit', ...clockOptions };
  const fullDateOptions = { year: 'numeric', ...dateOptions, second: '2-digit', timeZoneName: 'short' };

  function resetCountdown(diffMs, locale) {
    const minutes = Math.ceil(diffMs / 60_000);
    const hours = Math.floor(minutes / 60);
    const days = Math.floor(hours / 24);
    const [primary, secondary] = days ? [[days, 'day'], [hours % 24, 'hour']]
      : hours ? [[hours, 'hour'], [minutes % 60, 'minute']] : [[minutes, 'minute']];
    const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'always', style: 'narrow' });
    if (!secondary?.[0]) return relative.format(...primary);

    const phrase = relative.formatToParts(...secondary);
    const index = phrase.findIndex(part => part.type === 'integer');
    // Some locales express singular or dual units without a numeric part.
    if (index < 0) return relative.format(...primary);
    const [value, unit] = primary;
    const leading = new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: 'narrow' }).format(value);
    const separator = /^(zh|ja)\b/.test(relative.resolvedOptions().locale) ? '' : ' ';
    return phrase.map((part, position) =>
      position === index ? leading + separator + part.value : part.value).join('');
  }

  function formatResetDisplay(value, locale, nowMs = Date.now(), customLabels = labels) {
    const reset = timestampDate(value);
    if (!reset) return { text: '', title: '' };
    const resolvedLocale = resolveLocale(locale);
    const now = new Date(nowMs);
    const sameDay = reset.toDateString() === now.toDateString();
    const sameYear = reset.getFullYear() === now.getFullYear();
    const options = sameDay ? clockOptions : sameYear ? dateOptions : { year: 'numeric', ...dateOptions };
    const clock = new Intl.DateTimeFormat(resolvedLocale, options).format(reset);
    const diffMs = reset.getTime() - nowMs;
    const countdown = diffMs > 60_000 ? resetCountdown(diffMs, resolvedLocale)
      : diffMs >= -300_000 ? customLabels.resetsSoon || 'Resets soon' : '';
    const title = new Intl.DateTimeFormat(resolvedLocale, fullDateOptions).format(reset);
    return { text: countdown ? `${countdown} · ${clock}` : clock, title: [customLabels.resetsAt, title].filter(Boolean).join(' ') };
  }

  function formatUpdatedAgo(value, locale, nowMs = Date.now(), customLabels = labels) {
    const updated = timestampDate(value);
    if (!updated || updated.getTime() <= 0) return { text: '', title: '' };
    const resolvedLocale = resolveLocale(locale);
    const elapsed = Math.max(0, nowMs - updated.getTime());
    let time;
    if (elapsed < 60_000) {
      time = customLabels.justNow || new Intl.RelativeTimeFormat(resolvedLocale, { numeric: 'auto' }).format(0, 'second');
    } else if (elapsed < 86_400_000) {
      const [duration, unit] = elapsed < 3_600_000 ? [60_000, 'minute'] : [3_600_000, 'hour'];
      time = new Intl.RelativeTimeFormat(resolvedLocale, { numeric: 'auto', style: 'short' }).format(-Math.floor(elapsed / duration), unit);
    } else {
      time = new Intl.DateTimeFormat(resolvedLocale, dateOptions).format(updated);
    }
    const text = (customLabels.updatedAt || '{{time}}').replace(/\{\{\s*time\s*\}\}/g, () => time);
    return { text, title: new Intl.DateTimeFormat(resolvedLocale, fullDateOptions).format(updated) };
  }

  function remainingAmountText(window, locale) {
    return Number.isFinite(window.remainingAmount)
      ? window.remainingAmount.toLocaleString(locale, { maximumFractionDigits: 6 }) : null;
  }

  function capsuleWindows(source, locale) {
    return source.windows.slice(0, 2).map(window => {
      const label = windowLabel(window);
      const value = remainingAmountText(window, locale) ?? `${Math.round(window.remainingPercent)}%`;
      return {
        label,
        value,
        text: [label, value].filter(Boolean).join(' '),
        percent: window.remainingPercent,
      };
    });
  }

  function readNativeQuota(snapshot) {
    const auth = snapshot?.auth;
    return {
      account: auth?.email || '',
      plan: snapshot?.badgeLabel || auth?.label || '',
      windows: auth?.status === 'unauthenticated' ? [] : (snapshot?.usageLimits?.windows || []).map(window => ({
        id: window.id,
        label: window.label,
        modelIds: window.modelIds,
        kind: window.kind,
        period: window.period,
        windowDurationMins: window.windowDurationMins,
        remainingPercent: Number.isFinite(window.usedPercent) ? 100 - window.usedPercent : null,
        resetTime: window.resetsAt,
      })),
    };
  }

  function displayPlan(driver, value) {
    const raw = slug(value);
    if (driver === 'antigravity') {
      const antigravityPlans = {
        'g1-ultra-lite-tier': 'Ultra Lite', 'g1-ultra-lite': 'Ultra Lite', 'ultra-lite': 'Ultra Lite',
        'g1-ultra-tier': 'Ultra', 'g1-ultra': 'Ultra', 'gcp-ge-ultra-tier': 'Ultra', 'ws-ai-ultra-business-tier': 'Ultra', ultra: 'Ultra',
        'gcp-ge-edu-pro-tier': 'Edu Pro', 'gcp-ge-edu-pro-emerging-tier': 'Edu Pro', 'edu-pro': 'Edu Pro',
        'gdp-premium-tier': 'Premium', premium: 'Premium',
        'g1-pro-tier': 'Pro', 'g1-pro': 'Pro', pro: 'Pro',
        'g1-plus-tier': 'Plus', 'g1-plus': 'Plus', 'gcp-ge-plus-tier': 'Plus', plus: 'Plus',
        'free-tier': 'Free', free: 'Free', 'standard-tier': 'Free', standard: 'Free',
        'cs-standard-tier': 'Free', 'gcp-standard-tier': 'Free', 'gcp-ge-standard-tier': 'Free',
        'gcp-ge-standard-emerging-tier': 'Free', 'legacy-tier': 'Free', legacy: 'Free', 'unlicensed-tier': 'Free',
        'gcp-enterprise-tier': 'Enterprise', 'enterprise-agent-tier': 'Enterprise', enterprise: 'Enterprise',
        'ge-business-tier': 'Business', business: 'Business',
        'ge-business-trial-tier': 'Trial', trial: 'Trial',
        'agy-business-paygo-tier': 'Paygo', 'gcp-ge-paygo-tier': 'Paygo', paygo: 'Paygo',
        'gcp-ge-edu-tier': 'Edu', 'gcp-ge-edu-emerging-tier': 'Edu', edu: 'Edu',
        'gcp-ge-frontline-worker-tier': 'Frontline', 'gcp-ge-frontline-starter-tier': 'Frontline',
        'googler-tier': 'Googler', 'googler-dogfood-tier': 'Googler', 'aida-tier': 'Aida',
      };
      const stripped = raw.replace(/^(?:antigravity|google-one-ai|google-one|google-ai|g1)-/, '').replace(/-tier$/, '');
      if (Object.hasOwn(antigravityPlans, raw)) return antigravityPlans[raw];
      if (Object.hasOwn(antigravityPlans, stripped)) return antigravityPlans[stripped];
      return labels.unknownPlan;
    }
    const plans = {
      free: 'Free', pro: 'Pro', ultra: 'Ultra', plus: 'Plus', max: 'Max',
      team: 'Team', business: 'Business', enterprise: 'Enterprise', edu: 'Edu',
      'api-key': 'API Key', 'max-5x': 'max-5x', 'max-20x': 'max-20x',
    };
    const key = raw.replace(/^(g1|google-one|google-ai|chatgpt|(?:default-)?claude)-/, '').replace(/-tier$/, '');
    if (Object.hasOwn(plans, key)) return plans[key];
    if (raw === 'unknown') return labels.unknownPlan;
    return value || '';
  }

  function accountBadge(source, selection, badge, codexStyle) {
    const instance = source.instance;
    if (source.identityProblem || instance?.boundIsApiService) return '';
    if (!instance?.boundAccountId) return undefined;
    const plan = instance.boundAccountPlan?.trim();
    const known = plan && plan.toLowerCase() !== 'unknown';
    const kind = instance.boundAccountPlanBadgeKind;
    const appearance = kind ?? (known ? displayPlan(selection.driver, plan) : undefined);
    const normalizedAntigravity = selection.driver === 'antigravity' &&
      Boolean(known && appearance && appearance !== labels.unknownPlan);
    const showRaw = !normalizedAntigravity && (!kind || kind === 'cockpit-api');
    return badge(known ? plan : '—', showRaw, selection.driver === 'codex' ? codexStyle : '', appearance);
  }

  function quotaSource(state, selection) {
    const auth = selection.snapshot?.auth;
    const local = Boolean(state.environmentId && state.environmentId === selection.environmentId);
    const instance = local ? state.workspace?.providerInstances?.find(row =>
      row.instanceId === selection.instanceId && row.driver === selection.driver) : null;
    const status = readNativeQuota(selection.snapshot);
    const native = {
      account: status.account,
      plan: displayPlan(selection.driver, status.plan),
      windows: relevantWindows(status.windows, selection),
      providerQuotas: [],
      instance,
    };
    if (!instance) return native;

    if (instance.boundIsApiService) {
      const usage = state.gateways?.find(item => item.instanceId === instance.instanceId)?.usage;
      const usageOrigin = normalizeLoopbackOrigin(usage?.origin);
      const endpointOrigin = normalizeLoopbackOrigin(auth?.endpoint);
      // A saved binding alone cannot show which source the active Codex server uses.
      if (!usageOrigin || !endpointOrigin || endpointOrigin !== usageOrigin) return native;
      if (usage.serviceStopped === true) {
        return {
          account: labels.gatewayName, plan: '', windows: [], providerQuotas: [],
          gateway: null, isApiService: true, apiServiceStopped: true, instance,
        };
      }
      return {
        account: labels.gatewayName,
        plan: '',
        windows: relevantWindows(usage.windows, selection),
        providerQuotas: usage.providerQuotas || [],
        gateway: usage,
        quotaUpdatedAt: usage.quotaUpdatedAt ?? null,
        isApiService: true,
        instance,
      };
    }

    if (!instance.boundAccountEmail && !instance.boundAccountId) {
      if (!instance.matchedAccountId) return native;
      return {
        ...native,
        windows: native.windows.length ? native.windows : relevantWindows(instance.matchedAccountWindows, selection),
        refreshAccountId: instance.matchedAccountId,
        quotaUpdatedAt: instance.quotaUpdatedAt ?? null,
      };
    }
    // A previously opened provider session may continue reporting the old account.
    const email = auth?.email || (selection.driver === 'antigravity' ? instance.runtime?.accountEmail : null);
    const sameAccount = Boolean(email && instance.boundAccountEmail &&
      email.toLowerCase() === instance.boundAccountEmail.toLowerCase() &&
      (!instance.boundAccountWorkspaceId || auth?.workspaceId === instance.boundAccountWorkspaceId ||
        (selection.driver === 'grok' && !auth?.workspaceId)) &&
      auth?.status !== 'unauthenticated');
    const mismatch = instance.runtime?.authUsesKeyring || (email && instance.boundAccountEmail && !sameAccount);
    if (mismatch || (selection.driver === 'antigravity' && !sameAccount)) {
      return { instance, account: email || '', plan: '', windows: [], providerQuotas: [],
        identityProblem: mismatch ? labels.accountMismatch
          : instance.modelRefreshError ? labels.modelRefreshFailed
            : instance.modelRefreshPending ? labels.identityPending : labels.modelsUnverified };
    }
    const windows = relevantWindows(instance.windows, selection, instance.quotaSummaryGroups);
    return {
      account: instance.boundAccountEmail || native.account,
      refreshAccountId: selection.driver !== 'claudeAgent' || instance.boundAccountPlan !== 'API_KEY'
        ? instance.boundAccountId : null,
      quotaUpdatedAt: instance.quotaUpdatedAt ?? null,
      plan: instance.boundAccountPlan ? displayPlan(selection.driver, instance.boundAccountPlan) : sameAccount ? native.plan : '',
      windows: windows.length ? windows : sameAccount ? native.windows : [],
      providerQuotas: instance.providerQuota ? [instance.providerQuota] : [],
      instance,
    };
  }

  function centeredCapsulePosition(bounds, picker, controls, capsule, viewport) {
    const gap = 6;
    const top = (picker.top + picker.bottom - capsule.height) / 2;
    const bottom = top + capsule.height;
    const left = Math.max(bounds.left, 0) + gap;
    const right = Math.min(bounds.right, viewport.width) - gap;
    if (capsule.width <= 0 || capsule.height <= 0 || right - left < capsule.width ||
        top < Math.max(bounds.top, 0) || bottom > Math.min(bounds.bottom, viewport.height)) return null;

    const occupied = controls
      .filter(rect => rect.width > 0 && rect.height > 0 && top < rect.bottom && bottom > rect.top &&
        rect.right + gap > left && rect.left - gap < right)
      .map(rect => [Math.max(left, rect.left - gap), Math.min(right, rect.right + gap)])
      .sort((a, b) => a[0] - b[0]);
    let cursor = left;
    let widest = 0;
    let position = null;
    for (const [start, end] of [...occupied, [right, right]]) {
      const width = start - cursor;
      if (width >= capsule.width && width > widest) {
        widest = width;
        position = { left: cursor + (width - capsule.width) / 2, top };
      }
      cursor = Math.max(cursor, end);
    }
    return position;
  }

  return { readSelection, relevantWindows, quotaSource, capsuleWindows, detailWindowLabel, remainingAmountText,
    resolveLocale, formatResetDisplay, formatUpdatedAgo, centeredCapsulePosition, displayPlan, accountBadge, providerStatus };
})()
