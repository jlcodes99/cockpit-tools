// A deliberate choice always wins over the version used for the first migration.
export const INTERFACE_LAYOUT_KEY = 'agtools.interface.layout.v1';
export type InterfaceLayout = 'classic' | 'modern';
export function isInterfaceLayout(value: string | null): value is InterfaceLayout {
  return value === 'classic' || value === 'modern';
}

export function initialInterfaceLayout(previous: string): InterfaceLayout {
  const version = /^v?(\d+)\.(\d+)(?:\.|$)/.exec(previous.trim());
  return version && (+version[1] < 1 || (+version[1] === 1 && +version[2] < 7))
    ? 'classic' : 'modern';
}
