/**
 * Built-in ATS boards. They are always rendered in Settings so they can be
 * turned on/off but never deleted; user-added boards live next to them as
 * "custom" entries and can still be removed.
 *
 * Slugs were checked against the live public APIs (Ashby, Greenhouse, Lever
 * and Workable). Lever slugs are case-sensitive, so keep their casing.
 */
export type AtsSource = 'ashby' | 'greenhouse' | 'lever' | 'workable';

export const BOARD_SOURCES: readonly AtsSource[] = [
  'ashby',
  'greenhouse',
  'lever',
  'workable',
];

export const BOARD_URL_PATTERNS: Record<AtsSource, string> = {
  ashby: 'jobs.ashbyhq.com/<slug>',
  greenhouse: 'boards.greenhouse.io/<token>',
  lever: 'jobs.lever.co/<slug>',
  workable: 'apply.workable.com/<account>',
};

export const BOARD_PRESETS: Record<AtsSource, readonly string[]> = {
  ashby: [
    'openai',
    'ramp',
    'notion',
    'supabase',
    'plaid',
    'clickhouse',
    'nubank',
    'thoughtworks',
    'cohere',
    'elevenlabs',
    'perplexity',
    'modal',
    'sentry',
    'render',
    'replit',
    'warp',
    'posthog',
    'linear',
    'docker',
    'vanta',
  ],
  greenhouse: [
    'gitlab',
    'quintoandar',
    'c6bank',
    'stone',
    'ebanx',
    'vtex',
    'rdstation',
    'cortex',
    'gympass',
    'cloudflare',
    'datadog',
    'stripe',
    'anthropic',
    'databricks',
    'coinbase',
    'vercel',
    'figma',
    'reddit',
    'brex',
    'tailscale',
    'bitwarden',
    'canonical',
    'elastic',
    'mongodb',
  ],
  lever: [
    'jobgether',
    'ciandt',
    'toptal',
    'neon',
    'supermove',
    'bluecoding',
    'voltus',
    'scaleway',
    'fly',
    '15five',
    'logrocket',
    'logz',
    'Ubiminds',
    'Yassir',
  ],
  workable: ['huggingface', 'datavisor-jobs', 'performyard', '1password'],
};

export function isAtsSource(value: string): value is AtsSource {
  return (BOARD_SOURCES as readonly string[]).includes(value);
}

/** Returns the catalog spelling for a slug (Lever casing matters). */
export function presetSlug(source: AtsSource, slug: string): string | undefined {
  const wanted = slug.trim().toLowerCase();
  return BOARD_PRESETS[source].find((preset) => preset.toLowerCase() === wanted);
}

export function isPreset(source: AtsSource, slug: string): boolean {
  return presetSlug(source, slug) !== undefined;
}
