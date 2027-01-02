import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { isPelicanFrameUrl } from './pelicanPreviewDocument';

test('the host only loads bundled scripts and allows the dedicated loopback preview path', () => {
  const root = new URL('../../../../', import.meta.url);
  const config = JSON.parse(readFileSync(new URL('src-tauri/tauri.conf.json', root), 'utf8'));
  const { csp, dangerousDisableAssetCspModification: exceptions } = config.app.security;
  assert.equal(csp['default-src'], "'none'");
  assert.equal(csp['script-src'], "'self'");
  assert.deepEqual(exceptions, ['style-src']);
  assert.equal(csp['frame-src'], 'http://127.0.0.1:*/cockpit-pelican/');
  assert.doesNotMatch(csp['connect-src'], /\*|127\.0\.0\.1/);
  assert.match(csp['connect-src'], /http:\/\/ipc\.localhost/);
  assert.doesNotMatch(readFileSync(new URL('index.html', root), 'utf8'), /\son\w+\s*=/i);
});

test('preview URLs never address the IPC handler, a remote frame or an unrelated local page', () => {
  const url = 'http://127.0.0.1:33111/cockpit-pelican/12345678-1234-1234-1234-123456789012/result.html';
  assert.ok(isPelicanFrameUrl(url));
  for (const input of [
    url + '?extra', url + '#anchor', url.replace('127.0.0.1', 'ipc.localhost'),
    url.replace('127.0.0.1', '127.0.0.1.example.invalid'), url.replace('127.0.0.1', 'user@127.0.0.1'),
    url.replace('cockpit-pelican', 'report'), 'about:blank', 'data:text/plain,example',
  ]) assert.ok(!isPelicanFrameUrl(input));
});
