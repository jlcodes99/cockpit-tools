import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { setBootSplashStage } from "../utils/bootSplash";
import { markFrontendReady } from "../utils/errorReporter";

// WebKit can suspend animation frames while the window is hidden or the screen
// is locked. Report the React commit here, independently of page readiness.
export function FrontendMountMarker() {
  const reported = useRef(false);
  useLayoutEffect(() => {
    if (reported.current) return;
    reported.current = true;
    setBootSplashStage("react_mounted");
    markFrontendReady("react_mounted");
  }, []);
  return null;
}

export function BootReadyMarker() {
  useEffect(() => {
    setBootSplashStage("page_ready");
  }, []);
  return null;
}

export function VisibleBootPage({
  when,
  motion = false,
  children,
}: {
  when: boolean;
  /** Apply the shared layered page-entrance animation (motion.css). */
  motion?: boolean;
  children: ReactNode;
}) {
  if (!when) {
    return null;
  }
  return (
    <>
      {motion ? <div className="anim-tab-enter">{children}</div> : children}
      <BootReadyMarker />
    </>
  );
}
