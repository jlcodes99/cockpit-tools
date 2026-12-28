(async (action, withRpc) => {
  if (location.protocol !== 'app:' || location.hostname !== '-' || location.pathname !== '/index.html' ||
      window.top !== window) return null;
  const exhausted = turn => {
    if (turn?.status !== 'failed') return false;
    const info = turn.error?.codexErrorInfo;
    return info === 'usageLimitExceeded' || info?.usageLimitExceeded != null ||
      ['usage_limit_reached','insufficient_quota','quota_exceeded'].includes(turn.error?.code);
  };
  if (!action.thread) {
    const key = '__cockpitQuotaStops';
    let state = window[key];
    if (state && state.owner !== action.owner) {
      window.removeEventListener('message', state.listener);
      delete window[key];
      state = null;
    }
    if (!action.owner) return [];
    if (!state) {
      const events = new Map();
      const listener = ({data}) => {
        if (data?.hostId !== 'local' || data.type !== 'mcp-notification') return;
        const {threadId, turn} = data.params ?? {};
        if (typeof threadId !== 'string') return;
        if (data.method === 'turn/started') events.delete(threadId);
        if (data.method === 'turn/completed' && exhausted(turn) && typeof turn.id === 'string') {
          events.set(threadId, {thread:threadId, turn:turn.id, time:Date.now()});
        }
      };
      window.addEventListener('message', listener);
      window[key] = state = {owner:action.owner, listener, events};
    }
    const stops = Array.from(state.events.values());
    state.events.clear();
    return stops;
  }
  const {thread, turn, prompt} = action;
  return await withRpc('cockpit_resume', async (request, native, latestTurn) => {
    const check = async () => {
      const last = await latestTurn(thread);
      return last?.turn === turn && exhausted(last.latest);
    };
    if (!await check()) return 'changed';
    const current = (await request('thread/read', {threadId:thread, includeTurns:false}))?.result?.thread;
    if (current?.id !== thread || current.archived || current.parentThreadId || current.source?.subAgent ||
        current.status?.type !== 'idle' || current.status?.activeFlags?.length) return 'blocked';
    if (!prompt || !await check()) return 'changed';
    const model = typeof current.model === 'string' && current.model.trim();
    const effort = model && typeof current.reasoningEffort === 'string' && current.reasoningEffort.trim();
    // No retransmission on a missing response. Acknowledgement may have been lost.
    const reply = await request('turn/start', {threadId:thread, input:[{type:'text',text:prompt,text_elements:[]}],
      ...(model ? {model} : {}), ...(effort ? {effort} : {}),
      turnTrigger:'cockpit_resume'});
    return reply?.result?.turn?.id ? 'submitted' : 'uncertain';
  });
})
