// Offline ACP peer used by the gateway test. No network, login or shell.
const fs = require('node:fs');
const path = require('node:path');
const readline = require('node:readline');
const assert = require('node:assert/strict');
const home = process.env.HOME;
const flag = name => process.argv[process.argv.indexOf(name) + 1];
const model = process.argv.includes('--model') ? flag('--model') : 'deepseek-v4.1-flash';
const sessionId = 'isolated-' + model;
if (process.platform === 'win32') assert.equal(process.env.CODEBUDDY_DISABLE_COMPILE_CACHE, '1');
assert.equal(process.env.CODEBUDDY_AUTH_TOKEN, undefined);
assert.equal(process.env.CODEBUDDY_API_KEY, undefined);
assert.equal(process.env.ELECTRON_RUN_AS_NODE, undefined);
assert.equal(flag('--tools'), 'DelegateTool');
assert.equal(flag('--permission-mode'), 'dontAsk');
assert.equal(flag('--setting-sources'), 'none');
assert.equal(process.env.CODEBUDDY_CONFIG_DIR, path.join(home, '.codebuddy'));
assert.ok(process.argv.includes('--strict-mcp-config'));
const emit = data => process.stdout.write(JSON.stringify({jsonrpc: '2.0', ...data}) + '\n');
const reply = (id, result) => emit({id, result});
const update = fields => emit({method:'session/update', params:{sessionId, update: fields}});
let turns = 0;
let marker;
let registered = false;
let verified = false;
readline.createInterface({input: process.stdin}).on('line', async line => {
  const {method, params, id} = JSON.parse(line);
  assert.ok(method, 'no desktop credential preamble allowed');
  switch (method) {
    case 'initialize':
      return reply(id, {protocolVersion:1, agentCapabilities:{
        delegateToolsSupport:true, loadSession:true, promptCapabilities:{image:true, embeddedContext:true},
      }});
    case '_codebuddy.ai/getUserInfo':
      verified = !fs.existsSync(path.join(home, 'account-changed'));
      const identityFile = path.join(home, 'fixture-user');
      const userId = fs.existsSync(identityFile) ? fs.readFileSync(identityFile, 'utf8') : 'test-member';
      return reply(id, {userInfo:{userId:verified ? userId : 'someone-else'}});
    case 'session/new':
      assert.ok(verified);
      assert.equal(path.resolve(params.cwd).toLowerCase(), process.cwd().toLowerCase());
      return reply(id, {sessionId, models:{currentModelId:model, availableModels:[
        {modelId:model,_meta:{effortOptions:['low','high']}},
      ]}, configOptions:[
        {id:'model',category:'model',currentValue:model,options:[{value:model}]},
        {id:'thought_level',category:'thought_level',currentValue:'low',options:[{value:'low'}]},
      ]});
    case '_codebuddy.ai/delegateToolsChanged':
      assert.ok(params.tools.length);
      registered = true;
      return reply(id,{});
    case 'session/prompt': {
      assert.ok(registered && verified);
      verified = false;
      assert.equal(params.sessionId,sessionId);
      const prompt = JSON.stringify(params.prompt);
      if (!turns) marker = prompt.match(/[AB]-[a-f0-9]{8}/)?.[0];
      assert.ok(marker);
      if (!fs.existsSync(path.join(home, 'fixture-user'))) {
        assert.equal(marker.startsWith('A-'),model.startsWith('deepseek'));
      }
      fs.appendFileSync(path.join(home,'prompts'), model + '\n');
      turns += 1;
      await new Promise(resolve => setTimeout(resolve,160));
      update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:marker}});
      update({sessionUpdate:'usage_update',size:65536,used:50,cost:{currency:'credits',amount:0.23}});
      return reply(id,{stopReason:'end_turn',usage:{inputTokens:50,outputTokens:10,totalTokens:60}});
    }
    case 'session/cancel':
      return;
    default:
      return emit({id,error:{code:-32601,message:'unexpected ACP method'}});
  }
});
