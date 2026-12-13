import type { Plugin } from 'vite';

// Rust still embeds the full catalog. Only the context and vision helpers
// consume it in the WebView, which does not need the client instructions.
export function projectCodexCatalog(source: string): string {
  const catalog: { models: Record<string, unknown>[] } = JSON.parse(source);
  return JSON.stringify({
    models: catalog.models.map(({
      slug, context_window, max_context_window, auto_compact_token_limit, input_modalities,
    }) => ({ slug, context_window, max_context_window, auto_compact_token_limit, input_modalities })),
  });
}

export function codexModelProjection(projectRoot: string): Plugin {
  const catalog = projectRoot.replace(/\\/g, '/') + '/resources/codex/codex_client_models.json';
  return {
    name: 'codex-model-projection',
    enforce: 'pre',
    transform(source, id) {
      if (id.replace(/\\/g, '/') === catalog) {
        return { code: projectCodexCatalog(source), map: null };
      }
    },
  };
}
