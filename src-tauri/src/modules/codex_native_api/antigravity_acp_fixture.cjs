const fs = require('node:fs');
const path = require('node:path');
const readline = require('node:readline');
const workbuddy = Boolean(process.env.COCKPIT_WORKBUDDY_FIXTURE);
const profile = process.env.COCKPIT_WORKBUDDY_FIXTURE || process.env.GEMINI_HOME;
const state = path.join(profile, 'fixture-session.json');
const failureFile = path.join(profile, 'fixture-rpc-error.json');
const rpcFailure = fs.existsSync(failureFile) ? JSON.parse(fs.readFileSync(failureFile, 'utf8')) : null;
const acpLog = path.join(profile, 'antigravity-acp', 'log');
const sessionId = 'fixture-session';
const fetchPlan = path.join(profile, 'fixture-catalog.json');
const fetchEvents = path.join(profile, 'fixture-catalog-events');
const simulateFetch = workbuddy && fs.existsSync(fetchPlan);
let delegatedTools = [];
let receivedImage = false;
let waitingForImage;
const pendingCalls = new Map();
let toolSequence = 0;
let selectedModel = 'fixture-model';
let fullAccess = process.argv.includes('--dangerously-skip-permissions');
let sessionCwd;
let selectedEffort = 'low';

function settings() {
  const models = ['fixture-model', 'fixture-second'];
  const efforts = ['low', 'high'];
  return {
    sessionId,
    models: {
      currentModelId: selectedModel,
      availableModels: models.map((modelId) => ({ modelId, _meta: { effortOptions: efforts } })),
    },
    configOptions: [
      { id: 'model', category: 'model', currentValue: selectedModel, options: models.map((value) => ({ value })) },
      { id: 'thought_level', category: 'thought_level', currentValue: selectedEffort, options: efforts.map((value) => ({ value })) },
    ],
  };
}

function send(frame) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...frame }) + '\n');
}

function notify(sessionUpdate, fields) {
  send({ method: 'session/update', params: { sessionId, update: { sessionUpdate, ...fields } } });
}

function answer(id, result) {
  send({ id, result });
}

function readState() {
  return JSON.parse(fs.readFileSync(state, 'utf8'));
}

function writeState(value) {
  fs.writeFileSync(state, JSON.stringify(value));
}

function clientRpc(method, args) {
  return new Promise(resolve => {
    const id = 'fixture-delegate-' + ++toolSequence;
    pendingCalls.set(id, resolve);
    send({ id, method, params: {sessionId, ...args} });
  });
}

async function callCodexTool(name, input) {
  const isTool = (title) => title === name || title.endsWith('.' + name);
  if (workbuddy) {
    const tool = delegatedTools.find((item) => isTool(item.name));
    const result = await new Promise((resolve) => {
      const id = 'fixture-delegate-' + ++toolSequence;
      pendingCalls.set(id, resolve);
      send({
        id,
        method: '_codebuddy.ai/delegateTool',
        params: { sessionId, toolId: tool.id, input },
      });
    });
    if (result.status === 'error') throw new Error(result.error.message);
    return result.output;
  }
  const { mcpServers: { cockpit } } = JSON.parse(fs.readFileSync(path.join(profile, 'config', 'mcp_config.json'), 'utf8'));
  async function rpc(method, params) {
    const response = await fetch(cockpit.serverUrl, {
      method: 'POST',
      headers: { ...cockpit.headers, 'content-type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
    });
    return (await response.json()).result;
  }
  const catalog = await rpc('tools/list', {});
  const tool = catalog.tools.find((item) => isTool(item.title));
  const result = await rpc('tools/call', { name: tool.name, arguments: input });
  if (result.isError) throw new Error(result.content[0].text);
  return result.content.length === 1 && result.content[0].type === 'text'
    ? result.content[0].text : result.content;
}

readline.createInterface({ input: process.stdin }).on('line', async (line) => {
  const message = JSON.parse(line);
  const { id, method, params, result } = message;
  if (workbuddy && !method && !id) {
    fullAccess = message.fullAccess === true;
    if (simulateFetch && message.accessToken === 'fixture-rotated-on-recheck') {
      fs.appendFileSync(fetchEvents, 'updated-credential\n');
    }
  }
  if (rpcFailure && rpcFailure.method === method) return send({ id, error: rpcFailure.error });
  if (typeof id === 'string' && id.startsWith('fixture-delegate-') && !method) {
    pendingCalls.get(id)(result);
    pendingCalls.delete(id);
    return;
  }
  switch (method) {
    case 'initialize': {
      const resume = process.env.COCKPIT_FIXTURE_ACCOUNT !== 'no-resume';
      return answer(id, { agentCapabilities: { mcpCapabilities: { http: true }, sessionCapabilities: resume ? { resume: {} } : {}, promptCapabilities: { image: true, embeddedContext: true }, loadSession: workbuddy && resume, delegateToolsSupport: workbuddy } });
    }
    case 'session/cancel':
      if (waitingForImage && params.sessionId === sessionId) {
        answer(waitingForImage, {stopReason:'cancelled'});
        waitingForImage = undefined;
      }
      return;
    case 'session/steer':
      receivedImage = workbuddy && params.sessionId === sessionId
        && params.contentBlocks[1]?.type === 'image' && params.contentBlocks[1]?.data === 'YQ==';
      return answer(id, {steered: receivedImage});
    case '_codebuddy.ai/delegateToolsChanged':
      // The wrapper roundtrip must still work if an incremental update is declined.
      if (params.tools.some(t => t.name === 'fixture.inspect')) {
        return send({ id, error: { code: -32602, message: 'Fixture declined incremental registration' } });
      }
      for (const tool of params.tools) {
        delegatedTools = delegatedTools.filter(t => t.id !== tool.id);
        delegatedTools.push(tool);
      }
      return answer(id, {});
    case 'session/new':
    case 'session/load':
    case 'session/resume': {
      sessionCwd = params.cwd;
      if (simulateFetch) {
        fs.appendFileSync(fetchEvents, method + '\n');
        const plan = JSON.parse(fs.readFileSync(fetchPlan, 'utf8'));
        if (plan.failures > 0) {
          plan.failures--;
          fs.writeFileSync(fetchPlan, JSON.stringify(plan));
          fs.writeFileSync(path.join(profile, 'config-fetch-cooldown.json'),
            JSON.stringify({ failedAt: Date.now() - plan.ageMs }));
          const partial = settings();
          partial.models.availableModels = [];
          return answer(id, partial);
        }
      }
      if (method === 'session/new') writeState({ turns: 0, compactions: 0, toolCalls: 0 });
      if (method !== 'session/new' && (params.sessionId !== sessionId || !fs.existsSync(state))) {
        return send({ id, error: { code: -32002, message: 'Unknown session' } });
      }
      fs.mkdirSync(acpLog, { recursive: true });
      fs.writeFileSync(path.join(acpLog, `acp-fixture-${process.pid}.log`), 'composite_token_storage.go: Using file-based token storage\nserver_oauth.go: applyAuthResult: email=fixture@example.invalid\n');
      notify('available_commands_update', { availableCommands: [{ name: 'compact', description: 'Compact fixture context' }] });
      return answer(id, settings());
    }
    case 'session/set_config_option':
      if (params.configId === 'model') selectedModel = params.value;
      if (params.configId === 'thought_level') selectedEffort = params.value;
      notify('config_option_update', { configOptions: settings().configOptions });
      return answer(id, settings());
    case 'session/prompt': {
      if (simulateFetch) fs.appendFileSync(fetchEvents, method + '\n');
      const stored = readState();
      const text = params.prompt[0].text;
      if (text.includes('legacy-tool-sentinel')) throw new Error('Recovered duplicate tool commentary');
      const prompt = text.split('End of historical conversation.\n\n').at(-1);
      if (simulateFetch && prompt.includes('verify selected settings') && !prompt.includes('first instruction')) {
        throw new Error('Catalog retry dropped the first instruction or moved it to history');
      }
      if (prompt.includes('ordinary question fixture') || prompt.includes('scheduled probe')) {
        const manual = prompt.includes('ordinary question fixture');
        const expected = manual
          ? prompt.includes('time fixture') && !prompt.includes('scheduled probe') && !prompt.includes('schedule fixture rules')
          : prompt.includes('role user') && prompt.includes('<heartbeat>') && prompt.includes('schedule fixture rules');
        const reply = manual ? 'received current question' : 'received scheduled instruction';
        notify('agent_message_chunk',{content:{type:'text',text:expected ? reply : 'wrong scope'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (text.includes('queued-attachment-note')) {
        const parts = JSON.stringify(params.prompt);
        const ok = parts.split('checked-once').length === 2 && parts.split('queued-attachment-note').length === 2
          && params.prompt.filter(p => p.type === 'image' && p.data === 'Yg==').length === 1;
        notify('agent_message_chunk',{content:{type:'text',text:ok?'attachment received once':'lost or duplicate receipt'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('pending command with later input')) {
        waitingForImage = id;
        await callCodexTool('exec_command', {cmd:'printf checked'});
        if (!waitingForImage) return;
        notify('agent_message_chunk',{content:{type:'text',text:'attachment missing'}});
        return answer(id,{stopReason:'end_turn'});
      }
      const idleProbe = prompt.match(/acp idle probe ([a-z-]+)/)?.[1];
      if (idleProbe) {
        if (idleProbe === 'exit') return process.exit(17);
        if (idleProbe === 'streamed') notify('agent_message_chunk', {content:{type:'text',text:'started'}});
        for (let i = 0; i < 6; i++) {
          await new Promise(resolve => setTimeout(resolve, 450));
          if (idleProbe.endsWith('plan')) notify('plan', { entries: [{
            content: idleProbe === 'repeat-plan' ? 'same' : 'step ' + i, status: 'in_progress'
          }] });
          if (idleProbe === 'arguments') notify('tool_call_content_chunk', {
            toolCallId: 'probe', content: { type: 'text', text: 'part-' + i }
          });
        }
        notify('agent_message_chunk', {content:{type:'text',text:'finished'}});
        return answer(id, {stopReason:'end_turn'});
      }
      if (prompt.includes('search oversized catalog')) {
        const page = JSON.parse(await callCodexTool('tool_search', {query:'inventory.lookup_308'}));
        const tool = page.tools.find(item => item.name === 'inventory.lookup_308');
        const result = await callCodexTool('call_discovered_tool', {toolId:tool.id,input:{id:42}});
        notify('agent_message_chunk', {content:{type:'text',text:'inventory reply: '+result}});
        return answer(id, {stopReason:'end_turn'});
      }
      if (prompt.includes('check permission mode')) {
        const settings = workbuddy ? null : JSON.parse(fs.readFileSync(path.join(profile, 'antigravity-acp', 'settings.json')));
        if (settings && settings.allowNonWorkspaceAccess !== fullAccess) throw Error('profile mode mismatch');
        const project = path.basename(sessionCwd) === 'probe-project';
        if (!workbuddy && (!process.argv.includes('--sandbox') || project || fullAccess)) {
          throw Error('workspace operations must run in the Codex client');
        }
        if (!workbuddy && prompt.includes('check client records')) {
          const read = await callCodexTool('exec_command', {cmd:'cat client-visible.txt'});
          const ran = await callCodexTool('exec_command', {cmd:"printf 'client-command'"});
          if (!JSON.stringify(read).includes('client-file') || !JSON.stringify(ran).includes('client-command')) {
            throw Error('missing client results');
          }
        }
        notify('agent_message_chunk', {content:{type:'text',text:JSON.stringify({fullAccess, project, pid:process.pid})}});
        return answer(id, {stopReason:'end_turn'});
      }
      if (prompt.includes('empty end fixture')) {
        stored.noAnswer = prompt.includes('twice');
        writeState(stored);
        notify('agent_thought_chunk', {content:{type:'text',text:'pending'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('Your last step ended without a final answer')) {
        if (!stored.noAnswer) notify('agent_message_chunk',{content:{type:'text',text:'continued from earlier results'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('native edit probe')) {
        if (workbuddy) {
          const read = await clientRpc('fs/read_text_file',{path:'sample.txt'});
          if (!read?.content?.includes('file-marker')) throw Error('no read baseline');
          const response = await clientRpc('fs/write_text_file',{path:'sample.txt',content:'updated-marker\n'});
          notify('agent_message_chunk',{content:{type:'text',text:response ? 'edited via client' : 'edit failed'}});
        } else {
          const perm = await clientRpc('session/request_permission',{
            toolCall:{name:'replace_file_content',kind:'edit',rawInput:{TargetFile:'sample.txt'},toolCallId:'edit',
              content:[{type:'diff',path:'sample.txt',oldText:'ignore\nfile-marker\n',newText:'updated-marker\n'}]},
            options:[{kind:'allow_once',optionId:'yes'},{kind:'reject_once',optionId:'no'}]
          });
          if (perm.outcome.outcome !== 'cancelled') throw Error('expected client handoff');
        }
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('native file probe')) {
        if (workbuddy) {
          const read = await clientRpc('fs/read_text_file',{path:'sample.txt',line:2,limit:3});
          notify('agent_message_chunk',{content:{type:'text',text:read.content.trim()}});
        } else {
          const rawInput = {Path:'sample.txt',StartLine:2,EndLine:4};
          const perm = await clientRpc('session/request_permission',{
            toolCall:{name:'read_file',kind:'read',rawInput,toolCallId:'original-read'},
            options:[{kind:'allow_once',optionId:'yes'},{kind:'reject_once',optionId:'no'}]
          });
          if (perm.outcome.outcome !== 'cancelled') throw Error('expected client handoff');
        }
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('Codex handled the last native operation')) {
        if (prompt.includes('Process exited with code 3') && prompt.includes('hello')) {
          notify('agent_message_chunk',{content:{type:'text',text:'3 hello'}});
          return answer(id,{stopReason:'end_turn'});
        }
        const edited = prompt.includes('Success. Updated the following files:');
        if (!edited && !prompt.includes('file-marker')) throw Error('missing native operation receipt');
        notify('agent_message_chunk',{content:{type:'text',text:edited?'edited via client':'file-marker'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('native shell probe')) {
        if (!workbuddy) {
          const perm = await clientRpc('session/request_permission', {
            toolCall:{name:'run_command',kind:'execute',toolCallId:'original-cmd',
              rawInput:{CommandLine:'printf hello'}},
            options:[{kind:'allow_once',optionId:'yes'},{kind:'reject_once',optionId:'no'}]
          });
          if (perm.outcome.outcome !== 'cancelled') throw Error('command was not handed to Codex');
          return answer(id,{stopReason:'end_turn'});
        }
        const {terminalId} = await clientRpc('terminal/create',{command:'printf hello'});
        const status = await clientRpc('terminal/wait_for_exit',{terminalId});
        const {output} = await clientRpc('terminal/output',{terminalId});
        await clientRpc('terminal/release',{terminalId});
        notify('agent_message_chunk',{content:{type:'text',text:status.exitCode + ' ' + output.trim()}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('midturn-handoff-complete')) {
        notify('agent_message_chunk', { content: { type: 'text', text: 'finished after midturn summary' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('midturn-cli-test')) {
        await callCodexTool('exec_command', { cmd: "printf 'midturn-receipt'" });
        return send({ id, error: {code:-32603, message:'the old tool loop received the compaction request'} });
      }
      if (prompt.includes('official handoff probe')) {
        const threadId = prompt.match(/codex:\/\/threads\/([\da-f-]+)/)?.[1];
        if (!threadId || !prompt.includes('codex_app read_thread') || /(?:turnLimit|itemLimit|maxOutputCharsPerItem)=\d/.test(prompt) ||
            !prompt.includes('mcp__codex_app__read_thread') || !prompt.includes('Only if more detail is needed') ||
            text.split('original client request').length !== 2 || prompt.includes('original client request') ||
            !text.includes('turn 1 after 0 compactions') ||
            !prompt.includes('smaller pages') || !prompt.includes('itemCursor')) {
          throw Error('missing official lookup instruction');
        }
        const tools = JSON.parse(await callCodexTool('tool_search', { query: 'codex_app read_thread' }));
        const reader = tools.tools.find(t => t.name === 'mcp__codex_app.read_thread');
        const result = await callCodexTool('call_discovered_tool', { toolId: reader.id, input: { threadId } });
        const page = JSON.parse(typeof result === 'string' ? result : result[0].text);
        const answerText = page.items[0].text === '前'.repeat(4800) && page.nextItemCursor === 'next-page'
          ? page.items[1].text : 'incomplete';
        notify('agent_message_chunk', { content: { type: 'text', text: answerText } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('executor fixture')) {
        for (const text of ['agent executor error: generating and executing: ',
            'unknown model key MODEL_PLACEHOLDER_M535: model not found',
            ...(prompt.includes('executor fixture example') ? ['. This is an example.'] : [])]) {
          notify('agent_message_chunk', { content: { type: 'text', text } });
          await new Promise(resolve => setTimeout(resolve, 65));
        }
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('split notice') && process.env.COCKPIT_FIXTURE_ACCOUNT === 'fixture-account') {
        for (const text of [' ⚠ Individual quota ', 'reached. Please upgrade your subscription to increase your limits. ', 'Resets in 22h23m5s. ']) {
          notify('agent_message_chunk', { content: { type: 'text', text } });
          await new Promise(resolve => setTimeout(resolve, 60));
        }
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('switch pool member')) {
        if (process.env.COCKPIT_FIXTURE_ACCOUNT === 'fixture-account') {
          return send({ id, error: { code: 429, message: 'HTTP 429 RESOURCE_EXHAUSTED' } });
        }
        const kept = stored.poolGoal && stored.turns === 1 && !text.includes('first pool request')
          && !prompt.includes('mcp__codex_app__read_thread');
        notify('agent_message_chunk', { content: { type: 'text', text: kept ? 'continued on secondary' : 'lost prior messages' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('probe handoff')) {
        const summary = ['alpha-token', 'beta-token', 'gamma-token'].filter(v =>
          text.includes(v + ' probe handoff'));
        const result = 'loaded=' + stored.turns + ' history=' + summary.join(',');
        stored.turns++;
        writeState(stored);
        notify('agent_message_chunk', { content: { type: 'text', text: result } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('inspect pool replay')) {
        const combined = (stored.receipt || '') + text;
        const matches = combined.includes('pool secret') && combined.split('fixture command exited with exit code 1').length === 2;
        notify('agent_message_chunk', { content: { type: 'text', text: matches ? 'prior context and one tool result' : 'incorrect context' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('inspect runtime identity')) {
        const notes = [...prompt.matchAll(/<runtime_info>(.*?)<\/runtime_info>/gs)];
        const result = notes.length ? notes.map(match => match[1]).join('\n') : 'no runtime info';
        notify('agent_message_chunk', { content: { type: 'text', text: result } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('report filling window')) {
        notify('usage_update', { used: 9200, size: 10000 });
        notify('agent_message_chunk', { content: { type: 'text', text: 'near limit' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('accounting handoff fixture')) {
        for (const [message, input] of [['first', 10], ['second', 15]]) {
          const step = { _meta: { 'codebuddy.ai/messageId': message,
            usage: { prompt_tokens: input, completion_tokens: 2 } } };
          notify('usage_update', step);
          notify('usage_update', step);
          await callCodexTool('exec_command', { cmd: message });
        }
        notify('usage_update', { _meta: { 'codebuddy.ai/messageId': 'final',
          usage: { prompt_tokens: 18, completion_tokens: 3 } } });
        notify('agent_message_chunk', { content: { type: 'text', text: 'accounted' } });
        return answer(id, { stopReason: 'end_turn', usage: { input_tokens: 43, output_tokens: 7 } });
      }
      if (prompt.includes('many delegated calls')) {
        for (let index = 0; index < 300; index++) {
          const result = await callCodexTool('exec_command', { cmd: 'fixture step ' + index });
          if (!result.includes('receipt ' + index)) throw new Error('missing receipt ' + index);
        }
        notify('agent_message_chunk', { content: { type: 'text', text: '300 receipts' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('preserved the receipt') && prompt.includes('poll to collect 70375')) {
        notify('agent_message_chunk', { content: { type: 'text', text: 'received summary and session update' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('compaction fixture')) {
        if (!text.includes('fixture command exited with exit code 1') || !text.includes('text-only handoff') ||
            delegatedTools.length) throw new Error('Summary lost its receipt or exposed tools');
        if (!prompt.includes('return empty')) notify('agent_message_chunk', {
          content: { type: 'text', text: 'preserved the receipt' }
        });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('CONTEXT CHECKPOINT COMPACTION')) {
        if (text.includes('midturn-receipt')) {
          if (!text.includes('text-only handoff')) throw Error('summary was not identified');
          notify('agent_message_chunk', { content: { type: 'text', text: 'midturn-handoff-complete' } });
          return answer(id, { stopReason: 'end_turn' });
        }
        const retained = stored.turns >= 2 || stored.remembered;
        notify('agent_message_chunk', { content: { type: 'text', text: retained ?
          'Fixture goal remembered. The command already completed.' : 'Missing goal.' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (/continue after (first|second) summary/.test(prompt)) {
        stored.remembered = text.includes('Fixture goal remembered. The command already completed.');
        writeState(stored);
        notify('agent_message_chunk', { content: { type: 'text',
          text: stored.remembered ? 'verified compacted history' : 'missing summary' } });
        return answer(id, { stopReason: 'end_turn', usage: { input_tokens: 75, output_tokens: 11 } });
      }
      if (prompt.includes('hosted image fixture')) {
        const receipt = await callCodexTool('codex_generate_image', { prompt: 'fixture image only' });
        notify('agent_message_chunk', { content: { type: 'text', text: receipt.includes('delivered') ? 'image delivered' : 'no receipt' } });
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('protocol roundtrip fixture')) {
        const response = JSON.parse(await callCodexTool('tool_search', { query: 'inspect' }));
        const found = response.tools.find(t => t.name === 'fixture.inspect');
        if (!workbuddy) waitingForImage = id;
        const parts = await callCodexTool('call_discovered_tool', { toolId: found.id, input: { scene: 'test' } });
        if (!workbuddy) {
          if (waitingForImage || typeof parts !== 'string' || !parts.includes('Codex completed')) {
            throw Error('expected bounded end of the pending MCP step before its receipt');
          }
          return;
        }
        if (parts[0].text !== 'screen' || parts[1]?.type !== 'text' ||
            JSON.stringify(parts).includes('base64')) throw Error('image serialized as tool text');
      }
      if (prompt.includes('protocol roundtrip fixture') || prompt.startsWith('These are the pending tool images')) {
        if (!workbuddy) receivedImage = params.prompt[1]?.text === 'screen' &&
          params.prompt[2]?.type === 'image' && params.prompt[2]?.data === 'YQ==';
        if (!receivedImage) throw Error('lost image');
        receivedImage = false;
        notify('plan', {entries:[{content:'Check screen',status:'completed'}]});
        notify('tool_call', {toolCallId:'search',title:workbuddy?'WebSearch':'Running search_web',rawInput:{query:'fixture only'}});
        notify('tool_call_update', {toolCallId:'search',status:'completed'});
        notify('usage_update', {used:875,size:10000, _meta:{'codebuddy.ai/requestId':'req','codebuddy.ai/messageId':'msg',
          'codebuddy.ai/requestCredits':{req:1.25},usage:{prompt_tokens:27,completion_tokens:8,total_tokens:35}}});
        notify('agent_message_chunk', {content:{type:'text',text:'::browser-com'}});
        await new Promise(resolve=>setTimeout(resolve,60));
        notify('agent_message_chunk', {content:{type:'text',text:'plete{title="已核对页面"}\n\nscreen checked'}});
        writeState(stored);
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('collaboration loopback fixture')) {
        // Address only this isolated Codex CLI's own root. No child or remote model is needed.
        const message = 'review fixture: compare main with origin/main\n保留未提交的文件';
        const result = await callCodexTool('collaboration.send_message', {target: '/root', message});
        const delivered = typeof result === 'string' && result.includes('Message Type: MESSAGE')
          && result.split(message).length === 2;
        notify('agent_message_chunk', {content: {type: 'text', text: delivered ? 'received task once' : 'missing or repeated task'}});
        return answer(id, {stopReason: 'end_turn'});
      }
      if (prompt.includes('discovered agents fixture')) {
        const page = JSON.parse(await callCodexTool('tool_search', { query: 'spawn_agent' }));
        const tool = page.tools.find(t => t.name === 'multi_agent_v1.spawn_agent');
        const replies = await Promise.all([1, 2, 3, 4].map(async i => {
          const input = {message: 'task ' + i};
          if (!workbuddy) input.toolSummary = 'start agent ' + i;
          // WorkBuddy drops outer options between the permission and execution RPCs.
          const rawInput = {toolId:tool.id, input};
          if (i === 4) (workbuddy ? rawInput : input).model = 'alternate';
          const toolCall = workbuddy
            ? {_meta:{'codebuddy.ai/toolName':'DelegateTool'},rawInput}
            : {kind:'other',title:'Run mcp_cockpit_' + tool.id,rawInput:input};
          const perm = await clientRpc('session/request_permission', {
            toolCall, options:[{kind:'allow_once',optionId:'yes'},{kind:'reject_once',optionId:'no'}]
          });
          if (perm.outcome.optionId !== 'yes') throw Error('discovered tool was denied');
          return callCodexTool(tool.name, input);
        }));
        notify('agent_message_chunk',{content:{type:'text',text:replies.join(',')}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('parallel fixture')) {
        const results = await Promise.all([1,2].map(i=>callCodexTool('exec_command',{cmd:'part '+i})));
        notify('agent_message_chunk',{content:{type:'text',text:results.join(',')}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('check recovered media')) {
        const valid = ['previous user goal','developer rule','system rule'].every(x=>text.includes(x))
          && !text.includes('data:image') && params.prompt.map(p=>p.type).join(',')==='text,image,resource';
        notify('agent_message_chunk',{content:{type:'text',text:valid?'recovered media':'missing context'}});
        return answer(id,{stopReason:'end_turn'});
      }
      if (prompt.includes('Continue the interrupted Codex task')) {
        if (!text.includes('fixture command exited with exit code 1') && !text.includes('cockpit fixture proof')) {
          throw new Error('Missing completed tool result');
        }
        if (text.includes('cockpit fixture proof')) {
          notify('plan', { entries: [{ content: 'Verify command result', status: 'completed' }] });
          await new Promise(resolve => setTimeout(resolve, 65));
          notify('usage_update', { used: 152, size: 2000, _meta: { usage: {input_tokens:75,output_tokens:11} } });
          notify('agent_message_chunk', { content: { type: 'text', text: '::browser-comp' } });
          await new Promise(resolve => setTimeout(resolve, 65));
          notify('agent_message_chunk', { content: { type: 'text', text: 'lete{title="Checked command result"}\n\n' } });
        }
        notify('agent_message_chunk', { content: { type: 'text', text: 'resumed from tool output' } });
        stored.receipt = text;
        stored.turns = 1;
        writeState(stored);
        return answer(id, { stopReason: 'end_turn' });
      }
      if (prompt.includes('fixture refusal') || prompt.includes('fixture cancelled')) {
        notify('agent_thought_chunk', { content: { type: 'text', text: 'fixture progress' } });
        await new Promise((resolve) => setTimeout(resolve, 80));
        return answer(id, { stopReason: prompt.includes('fixture refusal') ? 'refusal' : 'cancelled', _meta: {
          'codebuddy.ai/errorMessage': 'fixture denied token=fixture-private-value'
        } });
      }
      if (prompt.includes('fail before output') || (prompt.includes('fallback fixture') && process.env.COCKPIT_FIXTURE_ACCOUNT === 'fixture-account')) {
        return send({ id, error: { code: 429, message: 'HTTP 429 RESOURCE_EXHAUSTED' } });
      }
      if (prompt.includes('fail after output')) {
        notify('agent_message_chunk', { content: { type: 'text', text: 'partial response' } });
        return send({ id, error: { code: 429, message: 'HTTP 429 RESOURCE_EXHAUSTED' } });
      }
      if (prompt === '/compact') {
        stored.compactions += 1;
      } else {
        if (prompt.includes('first pool request')) stored.poolGoal = true;
        stored.turns += 1;
        if (prompt.includes('live Codex fixture')) {
          notify('agent_thought_chunk', { content: { type: 'text', text: 'Fixture progress summary' } });
          await new Promise((resolve) => setTimeout(resolve, 80));
        }
        if (prompt.includes('verify attachments')) {
          notify('agent_message_chunk', { content: { type: 'text', text: params.prompt.map((p) => p.type).join(',') } });
          writeState(stored);
          return answer(id, { stopReason: 'end_turn' });
        }
        if (prompt.includes('stream fixture')) {
          notify('agent_thought_chunk', { messageId: 'plan', content: { type: 'text', text: 'fixture summary' } });
          await new Promise((resolve) => setTimeout(resolve, 100));
          notify('tool_call', { toolCallId: 'status', title: 'DelegateTool', status: 'in_progress' });
          for (const part of ['{"toolId":"codex_fixture",', '"input":{"cmd":"fixture-args"}}']) {
            notify('tool_call_update', {
              toolCallId: 'status', rawInput: { toolId: 'codex_fixture' },
              content: [{ type: 'content', content: { type: 'text', text: part } }],
            });
          }
          notify('tool_call_content_chunk', { toolCallId: 'status', content: { type: 'text', text: 'fixture-chunk' } });
          notify('tool_call_update', {
            toolCallId: 'status', status: 'completed', rawOutput: { content: 'fixture-result' },
            content: [{ type: 'content', content: { type: 'text', text: '{"content":"fixture-result"}' } }],
          });
          notify('agent_message_chunk', { messageId: 'reply', content: { type: 'text', text: 'first' } });
          notify('agent_message_chunk', { messageId: 'reply', content: { type: 'text', text: ' second' } });
          await new Promise((resolve) => setTimeout(resolve, 120));
          notify('agent_message', { messageId: 'reply', content: [{ type: 'text', text: 'first second final' }] });
          writeState(stored);
          return answer(id, { stopReason: 'end_turn' });
        }
        if (prompt.includes('verify selected settings')) {
          notify('agent_message_chunk', { content: { type: 'text', text: selectedModel + '/' + selectedEffort } });
          writeState(stored);
          return answer(id, { stopReason: 'end_turn' });
        }
        if (prompt.includes('verify JSON format') && prompt.includes('Match this JSON Schema exactly.')) {
          notify('agent_message_chunk', { content: { type: 'text', text: '{"title":"fixture title"}' } });
          writeState(stored);
          return answer(id, { stopReason: 'end_turn' });
        }
        notify('agent_message_chunk', { content: { type: 'text', text: 'early ' } });
        if (prompt.includes('wait for cancellation')) return;
        if (prompt.includes('use a tool')) {
          const live = prompt.includes('live Codex fixture');
          const command = live
            ? { cmd: "sleep 1; printf 'cockpit fixture proof'; exit 1", yield_time_ms: 100, timeout_ms: 120000 }
            : { cmd: 'fixture only' };
          if (prompt.includes('correct bad tools')) {
            let feedback = '';
            try { await callCodexTool('exec_command', { cmd: 123 }); }
            catch (e) { feedback = e.message; }
            if (!feedback.includes('cmd')) throw new Error('No actionable argument feedback');
            Object.assign(command, { timeout_ms: 120000, yield_time_ms: 60000 });
          }
          notify('tool_call', { toolCallId: 'fixture-process', title: 'DelegateTool', status: 'in_progress' });
          notify('tool_call_update', { toolCallId: 'fixture-process', rawInput: command,
            content: [{ type: 'content', content: { type: 'text', text: '{"toolId":"codex_fixture"}' } }] });
          let output = await callCodexTool('exec_command', command);
          if (live) {
            const running = /running with session ID (\d+)/i.exec(output);
            if (!running) throw new Error('Expected a background command session');
            output = await callCodexTool('write_stdin', {
              session_id: Number(running[1]), chars: '', yield_time_ms: 3000,
            });
          }
          if (!/exit(?:ed)? (?:with )?(?:code|status) 1/i.test(output)) throw new Error('Original tool result was lost');
          notify('tool_call_update', { toolCallId: 'fixture-process', status: 'completed',
            content: [{ type: 'content', content: { type: 'text', text: '{"content":"fixture-tool-output"}' } }] });
          stored.toolCalls += 1;
          if (prompt.includes('interrupt after tool')) {
            writeState(stored);
            if (live) {
              notify('agent_thought_chunk', { content: { type: 'text', text: 'Checking the returned result' } });
              await new Promise((resolve) => setTimeout(resolve, 100));
            }
            return send({ id, error: { code: -32603, message: 'fixture connection lost' } });
          }
        }
        if (text.includes('Historical Codex conversation as JSON lines.')
            && text.includes('fixture command exited with exit code 1')) {
          notify('agent_message_chunk', { content: { type: 'text', text: 'recovered tool context ' } });
        }
        notify('agent_message_chunk', { content: { type: 'text', text: `turn ${stored.turns} after ${stored.compactions} compactions` } });
      }
      writeState(stored);
      return answer(id, { stopReason: 'end_turn' });
    }
    default:
      if (id) send({ id, error: { code: -32601, message: 'Unexpected fixture method' } });
  }
});
