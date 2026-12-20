// Isolated development check of this repository's status page only. No web
// navigation, user profile, registry writes or permission changes.
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {spawn} = require('node:child_process');
if (process.env.GITHUB_ACTIONS !== 'true' || process.env.RUNNER_ENVIRONMENT !== 'github-hosted' ||
    process.env.GITHUB_REPOSITORY !== 'xydadada/cockpit-tools') throw Error('Run this check on the fork hosted runner only.');
const extension = path.resolve('extensions/edge');
const host = process.env.BUILD_FLAVOR === 'preview' ? 'tools.cockpit.preview' : 'tools.cockpit.edge';
const out = path.join(process.env.RUNNER_TEMP,'edge-receipts');
fs.mkdirSync(out);
const manifest = JSON.parse(fs.readFileSync(path.join(extension,'manifest.json'),'utf8'));
if (manifest.options_page!=='setup.html' || manifest.permissions.join()!=='nativeMessaging,webRequest' ||
    manifest.host_permissions.join()!=='https://chatgpt.com/*,https://auth.openai.com/*' ||
    manifest.content_scripts.length!==1 || manifest.content_scripts[0].matches.join()!=='https://auth.openai.com/*') throw Error('Unexpected preview extension manifest');
const id = createHash('sha256').update(Buffer.from(manifest.key, 'base64')).digest('hex').slice(0,32)
    .replace(/./g, n => String.fromCharCode(97 + parseInt(n,16)));
const expected = 'chrome-extension://'+id+'/setup.html';
const root = fs.mkdtempSync(path.join(process.env.RUNNER_TEMP,'edge-diagnostic-'));
const binary = ['ProgramFiles(x86)','ProgramFiles'].map(name=>path.join(process.env[name], 'Microsoft/Edge/Application/msedge.exe')).find(p=>fs.existsSync(p));
if(!binary) throw Error('Edge stable not installed on this runner');
const child = spawn(binary, [
  '--no-first-run','--disable-background-networking','--disable-sync',
  '--disable-component-update','--disable-default-apps','--host-resolver-rules=MAP * ~NOTFOUND','--no-proxy-server',
  '--remote-debugging-address=127.0.0.1','--remote-debugging-port=0','--user-data-dir='+root,
  '--disable-extensions-except='+extension,'--load-extension='+extension,'about:blank',
],{windowsHide:true,stdio:'ignore'});
const wait = ms => new Promise(r => setTimeout(r,ms));
let ws,send,sequence=0;
const receipt = {scope:'Fresh, offline Edge profile, project connection diagnostic only. No permission changes or account access.',optionsOpened:false};
async function verify(){
  let page, port;
  for(let i=0;i<80;i++){
    await wait(175);
    try{
      port = parseInt(fs.readFileSync(path.join(root,'DevToolsActivePort'),'utf8'));
      if (!Number.isInteger(port) || port<1024 || port>65535) throw Error('Bad isolated endpoint');
      const pages = await (await fetch('http://127.0.0.1:'+port+'/json',{redirect:'error'})).json();
      page = pages.find(p=>p.type==='page' && p.url==='about:blank');
      receipt.workerSeen ||= pages.some(p=>p.type==='service_worker' && p.url==='chrome-extension://'+id+'/auth-worker.mjs');
      if(page && receipt.workerSeen) break;
    }catch{}
  }
  if(!page) throw Error('No isolated blank tab available for the setup diagnostic.');
  if(!page.webSocketDebuggerUrl.startsWith('ws://127.0.0.1:'+port+'/devtools/page/')) throw Error('Unexpected target');
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
  const pending = new Map();
  ws.onmessage = e=>{
    const msg=JSON.parse(e.data), call=pending.get(msg.id);
    if(!call)return;
    pending.delete(msg.id);
    msg.error?call.reject(Error('DevTools request failed')):call.resolve(msg.result);
  };
  send=(method,params={})=>new Promise((resolve,reject)=>{
    const id=++sequence;
    pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));
  });
  await send('Page.navigate',{url:expected});
  receipt.optionsOpened=true;
  const inspect = async () => (await send('Runtime.evaluate',{returnByValue:true,expression:
    '(()=>{if(location.href!=='+JSON.stringify(expected)+')return null;const byId=id=>document.getElementById(id);return {connection:byId("connection").dataset.state,privateAccess:byId("state").dataset.state,setupComplete:!byId("configure").disabled,showsScope:!!byId("scope").textContent,repairVisible:!byId("repair").hidden,extensionContext:!!chrome.runtime?.id,autofill:byId("done").dataset.state,reloadVisible:!byId("reload").hidden};})()'
  })).result.value;
  for(let i=0;i<70;i++){
    // Navigation may replace the blank document while the context is queried.
    const status=await inspect().catch(()=>null);
    if(status?.setupComplete){Object.assign(receipt,status);break;}
    await wait(125);
  }
  if (!receipt.workerSeen || !receipt.setupComplete || !receipt.extensionContext || !receipt.showsScope) throw Error('Setup did not become ready.');
  if(receipt.autofill!=='on'||receipt.reloadVisible)throw Error('Sign-in worker unavailable');
  if(receipt.connection!=='on' || receipt.repairVisible || receipt.privateAccess!=='off')throw Error('No response from isolated native host');
  // Query the provisioned temporary native host from the extension's own
  // status page. Confirm the exact installed version, not only protocol support.
  const expectedVersion=JSON.parse(fs.readFileSync('package.json','utf8')).version;
  if(!/^\d+\.\d+\.\d+$/.test(expectedVersion))throw Error('No expected release version');
  const native=await send('Runtime.evaluate',{returnByValue:true,awaitPromise:true,expression:
    'location.href==='+JSON.stringify(expected)+' ? chrome.runtime.sendNativeMessage('+
      JSON.stringify(host)+', {action:"status"}) : null'});
  const reply=native.result?.value;
  if(reply?.ok!==true||reply.protocol!==2||reply.version!==expectedVersion)throw Error('Installed host version mismatch');
  receipt.nativeVersion=reply.version;
  receipt.nativeProtocol=reply.protocol;
  await send('Emulation.setDeviceMetricsOverride',{width:780,height:740,deviceScaleFactor:1,mobile:false});
  await wait(100);
  const screenshot=await send('Page.captureScreenshot',{format:'png'});
  fs.writeFileSync(path.join(out,'edge-diagnostic.png'),Buffer.from(screenshot.data,'base64'));
  const version=await (await fetch('http://127.0.0.1:'+port+'/json/version',{redirect:'error'})).json();
  receipt.browser=version.Browser;receipt.checked=true;
  // Finish the first desktop launch before testing the next desktop launch.
  await wait(6500);
}
const timer=setTimeout(()=>{child.kill();process.exit(2)},32000);
verify().catch(e=>{receipt.error=e.message;process.exitCode=1}).finally(async()=>{
  if(send) await Promise.race([send('Browser.close').catch(()=>{}),wait(700)]);
  ws?.close();await wait(500);
  if(child.exitCode===null) child.kill();
  clearTimeout(timer);
  fs.writeFileSync(path.join(out,'edge-diagnostic.json'),JSON.stringify(receipt,null,2));
  console.log(JSON.stringify(receipt));
});
