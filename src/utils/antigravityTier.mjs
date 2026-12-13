import rules from './antigravityTier.json' with { type: 'json' };

// The desktop injectors embed this expression with the same rules as the app.
export default (() => {
  const aliases = new Map();
  const tokens = [];
  for (const { aliases: ids, tokens: words, ...badge } of rules.badges) {
    for (const id of ids) aliases.set(id, badge);
    for (const word of words ?? []) tokens.push(['-' + word + '-', badge]);
  }

  return function getAntigravityTierBadge(quota) {
    const rawTier = quota?.subscription_tier?.trim();
    if (!rawTier || rawTier.toLowerCase() === 'unknown') {
      return { tier: 'UNKNOWN', label: '—', className: 'unknown' };
    }

    const slug = rawTier.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
    const prefix = rules.prefixes.find(value => slug.startsWith(value));
    const name = prefix ? slug.slice(prefix.length) : slug;
    const stripped = name.endsWith(rules.suffix) ? name.slice(0, -rules.suffix.length) : name;
    // Exact IDs distinguish g1-ultra-tier from the generic ULTRA tier.
    const bounded = '-' + slug + '-';
    const match = aliases.get(slug) ?? aliases.get(stripped) ?? tokens.find(([word]) => bounded.includes(word))?.[1];
    return match
      ? { ...match, rawTier }
      : { tier: 'UNKNOWN', label: rawTier, className: 'unknown', rawTier };
  };
})();
