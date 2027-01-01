// Runs in each desktop document. Only the state string leaves the window.
((installOnly = false) => {
  if (location.protocol !== "app:" || location.hostname !== "-") return "unavailable";
  const scope = "[data-codex-composer-root], [data-composer-surface-variant]";
  const editor = '.ProseMirror[contenteditable="true"], textarea, [role="textbox"][contenteditable="true"]';
  const key = Symbol.for("cockpit.composer.ime");
  if (!document[key]) {
    const state = { target: null };
    document[key] = state;
    const composing = event => {
      const input = event.target?.closest?.(editor);
      if (input?.closest(scope)) state.target = input;
    };
    document.addEventListener("compositionstart", composing, true);
    // Enabling auto-switch while the IME is already open can miss its start.
    document.addEventListener("compositionupdate", composing, true);
    document.addEventListener("compositionend", event => {
      if (event.target?.closest?.(editor) === state.target) state.target = null;
    }, true);
  }
  if (installOnly) return;
  if (document.readyState === "loading") return "unavailable";
  if (document[key].target?.isConnected) return "draft";
  for (const root of document.querySelectorAll(scope)) {
    if (root.querySelector("[data-composer-attachment-pill], [data-attachment-thumbnail-source], [data-appshot-attachment], [data-dictation-view]")) {
      return "draft";
    }
    for (const input of root.matches?.(editor) ? [root] : root.querySelectorAll(editor)) {
      // ProseMirror can render inert hint text and a separator image even in
      // an empty background composer. Never modify the live editor.
      const decoration = 'span.ProseMirror-widget[data-cumberbatch][inert][aria-hidden="true"][contenteditable="false"], img.ProseMirror-separator';
      let content = input;
      if (input.matches?.('.ProseMirror') && input.querySelector(decoration)) {
        content = input.cloneNode(true);
        content.querySelectorAll(decoration).forEach(node => node.remove());
      }
      if (String(input.value ?? content.textContent ?? "").trim()
        || content.querySelector('[contenteditable="false"], img, audio, video, pre')) return "draft";
    }
  }
  return "clear";
})
