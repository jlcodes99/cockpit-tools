// A disposable identity provider for development only. Never receive form
// values, never log request URLs. Only the fixture may advance its own pages.
'use strict';
const assert = require('node:assert/strict');
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const env = process.env;
assert.equal(process.platform,'win32');
assert.equal(env.GITHUB_REPOSITORY,'xydadada/cockpit-tools');
assert.equal(env.RUNNER_ENVIRONMENT,'github-hosted');
assert.equal(env.GITHUB_REF,'refs/heads/codex/preview-flow-3be947fe');
assert.equal(env.GITHUB_EVENT_NAME,'push');
assert(['cockpit','edge'].includes(env.PREVIEW_WINDOW));
assert(['normal','rollover'].includes(env.PREVIEW_TIMING));
assert(['plain','autofocus','landing','delayed','missing','hinted','paste'].includes(env.PREVIEW_FORM));
const hinted = ['hinted','paste'].includes(env.PREVIEW_FORM);
const late = env.PREVIEW_TIMING === 'rollover';
let presented, confirmed = false;
const receipt=path.join(env.RUNNER_TEMP,'local-flow.txt');
assert(!fs.existsSync(receipt));
const mark = label => fs.appendFileSync(receipt,label+'\n');
const auth='http://127.0.0.1:18762';
const email='birch-ui@example.invalid';
const form=fs.readFileSync(path.join(__dirname,'webview-flow/form.html'),'utf8')
  .replace('local+flow@example.invalid',email).replace('offline-only-中文!','offline-second-qa')
  .replace('Offline WebView2 form','Cockpit offline integration check')
  .replace('}, 400);','}, 1100);');
assert(form.includes(email) && form.includes('offline-second-qa') && form.includes('currentCode()'));
const challenge=crypto.randomBytes(32).toString('hex');
const code=crypto.randomBytes(24).toString('hex');
const wrap=payload=>Buffer.from(JSON.stringify(payload)).toString('base64url');
const address='<p>'+email+'</p>';
const steps=[
  ['/log-in','<input type="email" name="email" autocomplete="username">','email'],
  ['/log-in/password',address+'<input type="password" autocomplete="current-password">','password'],
  ['/mfa-challenge/totp',address+'<p>Authenticator app</p><input name="totp" inputmode="numeric" autocomplete="one-time-code">','totp'],
];
let cursor=-1, launch, redirect, callback;
const servers=[];
const trace=label=>fs.appendFileSync(path.join(env.RUNNER_TEMP,'offline-ui-events.txt'),label+'\n');
function fail(error) {
  const line=String(error?.stack || '').match(/loopback-provider\.cjs:(\d+):/)?.[1] || 'timeout';
  trace('provider-'+line+'-stage-'+cursor);
  mark('failed'); process.exit(3);
}
function server(port, handle) {
  return new Promise((ready,reject)=>{
    const s=http.createServer((req,res)=>{
      try {
        assert.equal(req.socket.remoteAddress,'127.0.0.1');
        assert.equal(req.headers.host,'127.0.0.1:'+port);
        res.setHeader('Cache-Control','no-store');
        res.setHeader('Referrer-Policy','no-referrer');
        res.setHeader('X-Content-Type-Options','nosniff');
        if(req.url==='/favicon.ico') {res.writeHead(204).end();return;}
        Promise.resolve(handle(req,res)).catch(fail);
      } catch { fail(); }
    });
    servers.push(s);
    s.on('error',reject);
    s.listen(port,'127.0.0.1',ready);
  });
}
const timer=setTimeout(fail,240000);
if(env.PREVIEW_FORM==='missing'){
  const done=setInterval(()=>{
    if(!fs.existsSync(path.join(env.RUNNER_TEMP,'checked-disconnected-ui')))return;
    assert.equal(cursor,1);
    assert.equal(fs.readFileSync(receipt,'utf8').trim(),'ready\nselected\nshow-email');
    clearInterval(done);
    clearTimeout(timer);
    for(const server of servers){server.close();server.closeAllConnections();}
  },250);
}
Promise.all([
  server(18761,async(req,res)=>{
    assert.equal(cursor,-1);
    assert.equal(req.method,'GET');
    const url=new URL(req.url,'http://127.0.0.1:18761');
    assert.equal(url.pathname,'/codex/desktop-auth');
    assert.equal(url.searchParams.getAll('authorize_url').length,1);
    const inner=new URL(url.searchParams.get('authorize_url'));
    assert.equal(inner.origin,auth);
    assert.equal(inner.pathname,'/oauth/authorize');
    launch=inner.searchParams;
    for(const name of ['redirect_uri','state','client_id','code_challenge','login_hint']){
      assert.equal(launch.getAll(name).length,1);
      assert(launch.get(name));
    }
    assert.equal(launch.get('login_hint'),email);
    assert.equal(launch.get('code_challenge_method'),'S256');
    assert.equal(launch.get('response_type'),'code');
    redirect=launch.get('redirect_uri');
    assert(/^http:\/\/localhost:(1455|1457)\/auth\/callback$/.test(redirect));
    callback=new URL(redirect);
    callback.searchParams.set('state',launch.get('state'));
    callback.searchParams.set('code',code);
    mark('selected');
    cursor=hinted ? 1 : 0;
    if(env.PREVIEW_FORM==='landing'){
      const to=auth+steps[0][0]+'?local='+challenge;
      res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Content-Security-Policy':"default-src 'none'; frame-ancestors 'none'; base-uri 'none'; script-src 'unsafe-inline'"})
        .end('<!doctype html><title>Offline local provider</title><button type="button">Offline QA continue start</button><script>document.querySelector("button").onclick=e=>{if(e.isTrusted&&document.hasFocus())location.assign('+JSON.stringify(to)+')}</script>');
      setTimeout(()=>mark('continue-start'),3500);
      return;
    }
    if (env.PREVIEW_FORM==='delayed') await new Promise(resolve=>setTimeout(resolve,2200));
    res.writeHead(302,{Location:auth+steps[cursor][0]+'?local='+challenge}).end();
  }),
  server(18762,async(req,res)=>{
    const worker=/^\/worker-event\/(start|revoked|focus-none|focus-other|tab-changed|pending-navigation|inactive-tab|inactive-window|inactive-context|watching|acknowledged|requested|mismatch|sequence|native-ready|native-unavailable|content-stop|tab-url)$/.exec(req.url);
    if(worker && req.method==='GET'){
      trace('worker-'+worker[1]);
      res.writeHead(204).end();
      return;
    }
    if (req.url === '/verified-paste' && req.method==='GET' && env.PREVIEW_FORM==='paste' && cursor===2) {
      mark('verified-paste');res.writeHead(204).end();return;
    }
    const event = /^\/test-state\/(email|password|totp)-(focused|blurred|hidden|wrong|events|error|submitted|expired|ready)-(filled|blank)$/.exec(req.url);
    if(event && req.method==='GET'){
      trace(event.slice(1).join('-'));
      if (event[2]==='ready') {
        assert.equal(event[1],steps[cursor-1][2]);
        assert.equal(event[3],'filled');
        mark('continue-'+event[1]);
      }
      res.writeHead(204).end();
      return;
    }
    if (late && cursor === 3 && req.url === '/observed-next-period?local='+challenge) {
      assert.equal(req.method,'GET');
      assert(!confirmed && Math.floor(Date.now()/30000) === presented + 1);
      confirmed = true;
      mark('fresh-period');
      res.writeHead(204).end();
      return;
    }
    if(cursor>=0 && cursor<steps.length) {
      const [route,field,label]=steps[cursor];
      assert.equal(req.method,'GET');
      assert.equal(req.url,route+'?local='+challenge);
      if(cursor && !(hinted && cursor===1)) mark('matched-'+steps[cursor-1][2]);
      mark('show-'+label);
      cursor++;
      const next=cursor===steps.length?'/fixture-finished?local='+challenge:steps[cursor][0]+'?local='+challenge;
      if(label==='totp'){
        const phase=Date.now()%30000;
        // Deliver a real document at the requested time. Do not replace any clock.
        if(late || phase>20000){
          const when=late ? 27700 : 450;
          await new Promise(resolve=>setTimeout(resolve,(when+30000-phase)%30000));
        }
        if(late){
          const now=Date.now();
          assert(now%30000>=27500 && now%30000<28750);
          presented=Math.floor(now/30000);
          mark('late-presented');
        }
      }
      const page=form.replace('__FIELD__',hinted && label==='password' ?
        '<h3>输入密码</h3><div id="account">电子邮件地址 <button type="button">编辑</button></div><label>密码<input type="password" autocomplete="current-password" name="password"></label>' : field)
        .replace('__HINTED__',JSON.stringify(hinted && label==='password'))
        .replace('__PASTE__',JSON.stringify(env.PREVIEW_FORM==='paste' && label==='password')).replace('__NEXT__',JSON.stringify(next))
        .replace('__AUTOFOCUS__', JSON.stringify(['autofocus','delayed','hinted','paste'].includes(env.PREVIEW_FORM)))
        .replace('__LATE_PERIOD__', JSON.stringify(presented ?? null))
        .replace('__OBSERVED__', JSON.stringify('/observed-next-period?local='+challenge));
      res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Content-Security-Policy':"default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'"}).end(page);
      return;
    }
    if(cursor===3) {
      assert.equal(req.method,'GET');
      assert.equal(req.url,'/fixture-finished?local='+challenge);
      if(late) assert(confirmed);
      mark('matched-totp');
      cursor++;
      res.writeHead(302,{Location:callback.href}).end();
      return;
    }
    assert.equal(cursor,4);
    assert.equal(req.url,'/oauth/token');
    assert.equal(req.method,'POST');
    cursor++;
    let body='';
    for await(const chunk of req){ body+=chunk; assert(body.length<4096); }
    const data=new URLSearchParams(body);
    assert.equal(data.get('grant_type'),'authorization_code');
    assert.equal(data.get('code'),code);
    assert.equal(data.get('client_id'),launch.get('client_id'));
    assert.equal(data.get('redirect_uri'),redirect);
    assert.equal(crypto.createHash('sha256').update(data.get('code_verifier')).digest('base64url'),launch.get('code_challenge'));
    const claims={email,'https://api.openai.com/auth':{chatgpt_user_id:'offline-birch',account_id:'offline-workspace',organization_id:'local-org'}};
    res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify({
      id_token:'fixture.'+wrap(claims)+'.unused',access_token:'offline-noncredential-fixture'
    }),()=>{
      mark('local-exchange');
      clearTimeout(timer);
      // Edge can keep speculative TCP connections open without sending a request.
      // The token response has finished. Stop accepting requests and close these
      // disposable listeners' remaining sockets before reporting a clean exit.
      for(const s of servers){ s.close();s.closeAllConnections(); }
    });
  })
]).then(()=>mark('ready')).catch(fail);
