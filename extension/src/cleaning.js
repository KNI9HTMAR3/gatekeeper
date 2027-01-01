// Takes tracking out of the addresses of pages before the browser asks for them.
const CLEANING = 1;
/** The browser wants names in full, Betterlink also knows `utm_*`. */
const UTM = ['source', 'medium', 'campaign', 'term', 'content', 'id', 'name', 'cid', 'reader', 'social']
  .concat(['source_platform', 'creative_format', 'marketing_tactic', 'pubreferrer', 'swu', 'viz_id'])
  .map((name) => `utm_${name}`);

const fullNames = (names) =>
  names.flatMap((name) => {
    if (name === 'utm_*') return UTM;
    return name.includes('*') ? [] : [name];
  });

function cleaningRule(names, alone) {
  const removeParams = fullNames(names);
  return {
    id: CLEANING,
    action: { type: 'redirect', redirect: { transform: { queryTransform: { removeParams } } } },
    condition: {
      resourceTypes: ['main_frame'],
      requestMethods: ['get'],
      ...(alone.length && { excludedRequestDomains: alone }),
    },
  };
}

async function syncCleaning() {
  const { clean, alone } = await settings();
  const isWanted = clean && (await api.permissions.contains(ALL_SITES));
  const names = isWanted ? await ask({ type: 'tracking' }) : [];
  await api.declarativeNetRequest.updateDynamicRules({
    removeRuleIds: [CLEANING],
    addRules: fullNames(names).length ? [cleaningRule(names, alone)] : [],
  });
}
