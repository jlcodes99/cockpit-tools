import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL('../../src-tauri/src/modules/codex_app_enhancements/quota_resume.js',import.meta.url),'utf8');
const failure = { id: 'last', status: 'failed', error: { codexErrorInfo: 'usageLimitExceeded' } };
function setup() {
  const window = new EventTarget();
  Object.assign(window, {top: window});
  const invoke = runInNewContext(source, {window, location:{ protocol:'app:', hostname:'-', pathname:'/index.html' }});
  return {invoke,window};
}

test('track only local quota failures and discard turns already resumed', async () => {
  const {invoke,window} = setup();
  await invoke({owner:'app'});
  for (const [threadId,turn] of [['quota',failure],['other',{...failure,error:{code:'rate_limit_exceeded'}}]]) {
    window.dispatchEvent(new MessageEvent('message',{data:{type:'mcp-notification',method:'turn/completed',hostId:'local',params:{threadId,turn}}}));
  }
  const events = await invoke({owner:'app'});
  assert.equal(events.length,1);
  assert.equal(events[0].thread,'quota');
  assert.equal((await invoke({owner:'app'})).length,0);
  await invoke({owner:null});
});

test('resume only a matching idle failed turn; missing reply does not trigger retry',async () => {
  for(const scenario of ['ready','active','approval','changed','completed','uncertain','archived']) {
    const {invoke} = setup();
    let sends=0,reads=0;
    const result = await invoke({thread:'t',turn:'last',prompt:'go'}, (_:unknown,run:Function) =>
      run(async (method:string,params:any)=>{
        if(method==='thread/read')return {result:{thread:{id:'t',archived:scenario==='archived',
          model:scenario==='ready'?'configured-model':null,reasoningEffort:'medium',
          status:{type:scenario==='active'?'active':'idle',activeFlags:scenario==='approval'?['waitingOnApproval']:[]}}}};
        assert.equal(method,'turn/start');
        assert.equal(params.threadId,'t');
        assert.equal(params.input[0].text,'go');
        assert.equal(params.model,scenario==='ready'?'configured-model':undefined);
        assert.equal(params.effort,scenario==='ready'?'medium':undefined);
        sends++;
        return scenario==='uncertain'?null:{result:{turn:{id:'sent'}}};
      },true,async()=>({turn:++reads===2 && scenario==='changed'?'next':'last',
        latest: scenario==='completed'?{status:'completed'}:failure})));
    assert.equal(sends, ['ready','uncertain'].includes(scenario)?1:0,scenario);
    if(scenario==='uncertain')assert.equal(result,'uncertain');
  }
});
