// Read-only support for previously saved platform shortcuts.
export interface ClassicPlatformSections {
  sidebar: string[];
  more: string[];
}

export function readClassicPlatformSections(value: string | null): ClassicPlatformSections | null {
  try {
    const data = JSON.parse(value ?? 'null');
    if (Array.isArray(data?.sidebar) && data.sidebar.every((id: unknown) => typeof id === 'string')
      && Array.isArray(data?.more) && data.more.every((id: unknown) => typeof id === 'string')) {
      return { sidebar: data.sidebar, more: data.more };
    }
  } catch {
    // The platform layout can still be derived from the existing selections.
  }
  return null;
}
