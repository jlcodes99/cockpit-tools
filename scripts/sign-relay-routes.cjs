// Only the route manifest is signed. The private key never enters the repository.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const keyPath = process.env.COCKPIT_ROUTE_KEY || path.join(require('node:os').homedir(), '.config/cockpit-tools/relay-signing.pem');
const publicPath = 'src-tauri/src/modules/relay-signing.pub';
if (process.argv.includes('--init')) {
  if (fs.existsSync(publicPath)) throw Error('Signing identity already exists');
  fs.mkdirSync(path.dirname(keyPath), {recursive:true, mode:0o700});
  const {privateKey, publicKey} = crypto.generateKeyPairSync('ed25519');
  fs.writeFileSync(keyPath, privateKey.export({type:'pkcs8',format:'pem'}), {flag:'wx',mode:0o600});
  fs.writeFileSync(publicPath, publicKey.export({format:'der',type:'spki'}).subarray(-32).toString('base64')+'\n',{flag:'wx'});
}
const file = 'remote-config.json';
const raw = fs.readFileSync(file,'utf8');
const {revision,global,mainland} = JSON.parse(raw).apiRelayProviders.apikey_fun;
const origins = [...global,...mainland];
if (!Number.isSafeInteger(revision) || revision < 1 || !global.length || !mainland.length ||
    origins.some(s => !/^https:\/\/[a-z0-9.-]+$/.test(s) || new URL(s).origin !== s) ||
    new Set(origins).size !== origins.length) throw Error('Invalid routes');
const key = crypto.createPrivateKey(fs.readFileSync(keyPath));
if (crypto.createPublicKey(key).export({format:'der',type:'spki'}).subarray(-32).toString('base64') !== fs.readFileSync(publicPath,'utf8').trim()) throw Error('Wrong signing key');
const message = JSON.stringify(['cockpit.apikey_fun.v1',revision,global,mainland]);
const signature = crypto.sign(null,Buffer.from(message),key).toString('base64');
const next = raw.replace(/("routeSignature"\s*:\s*")[^"]*"/, '$1'+signature+'"');
if (JSON.parse(next).apiRelayProviders.apikey_fun.routeSignature !== signature) throw Error('Missing signature field');
fs.writeFileSync(file,next);
