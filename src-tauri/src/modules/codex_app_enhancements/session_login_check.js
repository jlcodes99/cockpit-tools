// Compare only on the local app-server. No token refresh or login change.
(async (withRpc, user, workspace) => {
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html") return "unknown";
  return await withRpc("cockpit_idle_probe", async request => {
    const login = (await request("account/read", { refreshToken: false }))?.result;
    const observed = login?.workspaceRouting?.chatgptAccountId;
    const valid = id => typeof id === "string" && !!id.trim();
    if (valid(login?.account?.type) && login.account.type !== "chatgpt") return "mode_mismatch";
    if (valid(user) && valid(login?.userId) && user !== login.userId) return "user_mismatch";
    if (valid(workspace) && valid(observed) && workspace !== observed) return "workspace_mismatch";
    if (login?.account?.type === "chatgpt" && valid(workspace) && workspace === observed &&
        valid(user) && user === login.userId) return "matched";
    return "unknown";
  }, { coalesce: false });
})
