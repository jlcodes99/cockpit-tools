import { useEffect, type ReactNode } from "react";
import { setBootSplashStage } from "../utils/bootSplash";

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
