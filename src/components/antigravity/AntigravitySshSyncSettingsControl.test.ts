import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness.ts';

function withNavigator(platform: string, userAgent: string, run: () => void) {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'navigator', {
    configurable: true,
    value: { platform, userAgent },
  });
  try {
    run();
  } finally {
    if (original) Object.defineProperty(globalThis, 'navigator', original);
    else Reflect.deleteProperty(globalThis, 'navigator');
  }
}

function renderControl(platform: string, userAgent: string) {
  let loadCalls = 0;
  let rendered: unknown = null;
  withNavigator(platform, userAgent, () => {
    const h = loadHookModule(new URL('./AntigravitySshSyncSettingsControl.tsx', import.meta.url), {
      'lucide-react': { Server: () => null, Settings2: () => null },
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../../stores/useAntigravitySshSyncStore': {
        useAntigravitySshSyncStore: () => ({
          config: { enabled: false, revision: '1', targets: [] },
          loading: false,
          loadFailed: false,
          saving: false,
          load: async () => { loadCalls += 1; },
          save: async () => {},
        }),
      },
      './AntigravitySshSyncModal': { AntigravitySshSyncModal: () => null },
    });
    rendered = h.render(() => h.exports.AntigravitySshSyncSettingsControl({ variant: 'settings' }));
    h.unmount();
  });
  return { rendered, loadCalls };
}

test('Antigravity SSH sync settings control is visible on macOS and Windows and hidden on Linux', () => {
  const mac = renderControl('MacIntel', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15');
  assert.notEqual(mac.rendered, null);
  assert.equal(mac.loadCalls, 1);

  const win = renderControl('Win32', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36');
  assert.notEqual(win.rendered, null);
  assert.equal(win.loadCalls, 1);

  const linux = renderControl('Linux x86_64', 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36');
  assert.equal(linux.rendered, null);
  assert.equal(linux.loadCalls, 0);
});
