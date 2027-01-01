import { invoke } from '@tauri-apps/api/core';

type WindowPreferences = {
  language: string;
  theme: string;
  theme_color?: string;
  reduced_motion_enabled: boolean;
  ui_scale?: number;
  startup_page?: string;
  top_right_ad_visible?: boolean;
};

let current: { event?: Event; read: Promise<WindowPreferences> } | undefined;

// Startup effects and the listeners for one config-updated dispatch share the
// same native read. A new settings event must always see the committed edit,
// even when a slower startup read is still waiting on the OS login-item query.
export function readMainWindowPreferences(event?: Event): Promise<WindowPreferences> {
  if (current && (!event || event === current.event)) return current.read;
  const read = invoke<WindowPreferences>('get_general_config');
  current = { event, read };
  const clear = () => {
    if (current?.read === read) current = undefined;
  };
  void read.then(clear, clear);
  return read;
}
