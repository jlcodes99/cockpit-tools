import { reloadSideNavPreferences } from './stores/useSideNavLayoutStore';
import { reloadUiTimeDisplayPreference } from './stores/useUiConfigStore';
import { installTauriEventCleanupGuard, subscribeTauriEvent } from "./utils/tauriEventListener";
import React from "react";
import ReactDOM from "react-dom/client";
import { initI18n } from "./i18n";
import { AccountAppearanceProvider } from "./components/platform/AccountAppearanceProvider";
import { AppRuntimeGuard } from "./components/AppRuntimeGuard";
import { CodexProxyEngineProvider } from "./components/codex/CodexProxyEngineProvider";
import {
  captureError,
  initErrorReporter,
  markFrontendReady,
  recordFrontendStage,
} from "./utils/errorReporter";
import { setBootSplashStage } from "./utils/bootSplash";
import { applyPlatformLayoutSnapshot, hydrateUiPreferences } from "./utils/uiPreferences";
import { applyDurableUiSnapshot, hydrateDurableUiSettings } from "./utils/durableUiSettings";
import { installAppScrollbars } from './utils/appScrollbars';
import './styles/scrollbars.css';
import './components/remote-environment/RemoteEnvironment.css';

initErrorReporter();
recordFrontendStage("script_loaded");
setBootSplashStage("script_loaded");
void initI18n();

void (async () => {
  const { default: App } = await import("./App");

  const rootElement = document.getElementById("root");
  if (!rootElement) {
    throw new Error("Root element not found");
  }

  recordFrontendStage("react_mount_start");
  installTauriEventCleanupGuard();
  const disposeScrollbars = installAppScrollbars();
  import.meta.hot?.dispose(disposeScrollbars);
  ReactDOM.createRoot(rootElement).render(
    <React.StrictMode>
      <AppRuntimeGuard>
        <AccountAppearanceProvider>
          <CodexProxyEngineProvider><App /></CodexProxyEngineProvider>
        </AccountAppearanceProvider>
      </AppRuntimeGuard>
    </React.StrictMode>,
  );

  window.requestAnimationFrame(() => {
    setBootSplashStage("react_mounted");
    markFrontendReady("react_mounted");
  });
  // Durable preferences hydrate in the background; never block the first render.
  void hydrateUiPreferences();
  subscribeTauriEvent<Parameters<typeof applyDurableUiSnapshot>[0]>('ui-preferences:updated', event => {
    applyDurableUiSnapshot(event.payload);
    applyPlatformLayoutSnapshot(event.payload);
  });
  window.addEventListener('agtools:ui-time-display-changed', reloadUiTimeDisplayPreference);
  window.addEventListener('agtools:side-nav-preferences-changed', reloadSideNavPreferences);
  void hydrateDurableUiSettings().catch(error => console.warn('[UI preferences]', error));
})().catch(error => {
  window.dispatchEvent(new Event("cockpit:boot-failed"));
  captureError(error, { source: "frontend_boot", phase: "startup" });
});
