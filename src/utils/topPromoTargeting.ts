import type { Page } from '../types/navigation';
import type { TopRightAd } from '../types/topRightAd';

const TOP_PROMO_DEFAULT_EXCLUDED_PAGES: readonly Page[] = ['api-relay', 'settings'];

const TOP_PROMO_PAGE_PLATFORM_TARGETS: Partial<Record<Page, readonly string[]>> = {
  overview: ['antigravity', 'antigravity-ide'],
  'antigravity-usage': ['antigravity', 'antigravity-ide'],
  'antigravity-forecast': ['antigravity', 'antigravity-ide'],
  instances: ['antigravity', 'antigravity-ide'],
  wakeup: ['antigravity', 'antigravity-ide'],
  verification: ['antigravity', 'antigravity-ide'],
  codex: ['codex'],
  'codex-api-service': ['codex_api_service', 'codex'],
  'codex-instances': ['codex'],
  claude: ['claude', 'claude-manager'],
  'claude-cli': ['claude', 'claude-manager'],
  zed: ['zed'],
  'github-copilot': ['github-copilot'],
  windsurf: ['windsurf'],
  kiro: ['kiro'],
  cursor: ['cursor'],
  grok: ['grok'],
  codebuddy: ['codebuddy'],
  'codebuddy-cn': ['codebuddy-cn'],
  qoder: ['qoder'],
  'qoder-cn': ['qoder-cn'],
  zcode: ['zcode'],
  t3code: ['t3code'],
  orca: ['orca'],
  trae: ['trae', 'trae-suite'],
  'trae-solo': ['trae-solo', 'trae-suite'],
  'trae-cn': ['trae-cn', 'trae-suite'],
  'trae-solo-cn': ['trae-solo-cn', 'trae-suite'],
  workbuddy: ['workbuddy'],
  minimaxcode: ['minimaxcode'],
};

function normalizePromoTarget(value: string): string {
  return value.trim().toLowerCase().replace(/_/g, '-');
}

function normalizePromoTargets(values?: string[] | null): string[] {
  if (!Array.isArray(values)) {
    return [];
  }
  return values.map((value) => normalizePromoTarget(value)).filter(Boolean);
}

function promoTargetsMatch(configuredTargets: string[], activeTargets: Set<string>): boolean {
  return configuredTargets.some((target) => target === '*' || activeTargets.has(target));
}

function resolveTopPromoDisplayMode(ad: TopRightAd): string {
  const mode = ad.displayMode ? normalizePromoTarget(ad.displayMode).replace(/[^a-z0-9]/g, '') : '';
  if (!mode) {
    return ad.displayPages?.length || ad.displayPlatforms?.length ? 'targets' : 'all';
  }
  return mode;
}

export function isTopPromoAdVisibleOnPage(ad: TopRightAd, page: Page): boolean {
  const pageTargets = new Set([normalizePromoTarget(page)]);
  const platformTargets = new Set(
    (TOP_PROMO_PAGE_PLATFORM_TARGETS[page] ?? []).map((value) => normalizePromoTarget(value)),
  );
  const displayPages = normalizePromoTargets(ad.displayPages);
  const displayPlatforms = normalizePromoTargets(ad.displayPlatforms);
  const pageMatches = promoTargetsMatch(displayPages, pageTargets);
  const platformMatches = promoTargetsMatch(displayPlatforms, platformTargets);

  if (
    TOP_PROMO_DEFAULT_EXCLUDED_PAGES.includes(page) &&
    !pageMatches &&
    !displayPages.includes('*')
  ) {
    return false;
  }

  if (promoTargetsMatch(normalizePromoTargets(ad.excludePages), pageTargets)) {
    return false;
  }
  if (promoTargetsMatch(normalizePromoTargets(ad.excludePlatforms), platformTargets)) {
    return false;
  }

  switch (resolveTopPromoDisplayMode(ad)) {
    case 'dashboard':
      return page === 'dashboard';
    case 'platforms':
      return platformMatches;
    case 'dashboardandplatforms':
      return page === 'dashboard' || platformMatches;
    case 'pages':
      return pageMatches;
    case 'dashboardandpages':
      return page === 'dashboard' || pageMatches;
    case 'targets':
      return pageMatches || platformMatches;
    case 'all':
    default:
      return true;
  }
}
