(async (mode, threadId, withRpc) => {
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html" || document.visibilityState !== "visible") {
    return null;
  }

  const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
  const sidebarSelector = "[data-sidebar-destination]";
  const selectedLocalThread = '[data-app-action-sidebar-thread-selected="true"][data-app-action-sidebar-thread-kind="local"][data-app-action-sidebar-thread-host-id="local"]';
  function visibleConversation() {
    const composers = [...document.querySelectorAll(
      '[data-codex-composer-root][data-composer-placement="thread"]'
    )].filter((root) => root.getClientRects().length > 0);
    const portal = composers.length === 1
      ? composers[0].querySelector("[data-above-composer-conversation-id]")
      : null;
    const conversation = portal?.getAttribute("data-above-composer-conversation-id");
    return typeof conversation === "string" && uuid.test(conversation) ? conversation.toLowerCase() : null;
  }

  function readLocalThread(threadId) {
    return withRpc("cockpit_navigation", async request => {
      const reply = await request("thread/read", { threadId, includeTurns: false }, 1800);
      return reply?.result?.thread;
    });
  }

  const conversation = visibleConversation();
  let activeThread = null;
  if (conversation && (mode === "capture" || conversation === threadId)) {
    if (document.querySelector(selectedLocalThread)) {
      activeThread = conversation;
    } else if (!document.querySelector(sidebarSelector)) {
      // Collapsing the sidebar unmounts the selection. Confirm the visible
      // composer with the local app-server before treating it as a local thread.
      const thread = await readLocalThread(conversation);
      if (thread?.id === conversation && document.visibilityState === "visible" &&
          visibleConversation() === conversation &&
          (!document.querySelector(sidebarSelector) || document.querySelector(selectedLocalThread))) {
        activeThread = conversation;
      }
    }
  }

  if (mode === "capture") {
    return activeThread ? { threadId: activeThread, focused: document.hasFocus() } : null;
  }
  if (!uuid.test(threadId)) return null;
  if (activeThread === threadId) return "opened";
  if (mode !== "open" || !document.querySelector(`${sidebarSelector}, [data-codex-composer-root]`)) return null;

  // Deliver the same route event the desktop host sends. This only selects a view.
  window.dispatchEvent(new MessageEvent("message", {
    data: { type: "navigate-to-route", path: `/local/${threadId}` },
  }));
  return "dispatched";
})
