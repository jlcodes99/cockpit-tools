import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const snapshot = {
  ws_enabled: true, ws_port: 19800, actual_port: 19802, default_port: 19528,
  report_enabled: true, report_allow_lan: false, report_port: 18500, report_actual_port: 18500, report_default_port: 18081,
  report_token: 'sample&active',
};

function nodes(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return tree?.props ? [tree, ...nodes(tree.props.children)] : [];
}

function renderPanel(invoke: (name: string, args?: Record<string, unknown>) => Promise<unknown>) {
  const h = loadHookModule(new URL('./SettingsNetworkPanel.tsx', import.meta.url), {
    '@tauri-apps/api/core': { invoke },
    '../../components/ui/Switch': { Switch: 'Switch' },
    '../../utils/proxyManagementNavigation': { openProxyManagement() {} },
  });
  const links: string[] = [];
  let activeTab = 'network';
  h.render(() => h.exports.SettingsNetworkPanel({
    activeTab, generalLoaded: true,
    openLink: (url: string) => links.push(url),
    t: (key: string, params?: Record<string, unknown>) => params ? key + ' ' + JSON.stringify(params) : key,
  }));
  const controls = () => nodes(h.flush());
  const byId = (id: string) => controls().find(el => el.props.id === id);
  const submit = async () => {
    controls().find(node => node.type === 'form').props.onSubmit({ preventDefault() {} });
    await settlePromises();
  };
  return {
    controls, byId, submit, links,
    navigate(tab: string) { activeTab = tab; h.flush(); },
    editToken(value: string) { byId('settings-report-token').props.onChange({ target: { value } }); },
    openReport() {
      const list = controls().find(node => node.props.className === 'settings-service-links');
      nodes(list).find(node => node.type === 'button').props.onClick();
    },
    unmount: h.unmount,
  };
}

test('service edits keep the live port and link until save, then use the applied token and restart hint', async () => {
  const requests: unknown[] = [];
  const result = deferred<unknown>();
  const panel = renderPanel(async (name, args) => {
    if (name === 'get_network_config') return snapshot;
    assert.equal(name, 'save_network_config');
    requests.push(args);
    return result.promise;
  });
  await settlePromises();
  const port = panel.controls().find(node => node.props.value === '19800');
  port.props.onChange({ target: { value: '20800' } });
  const lan = panel.controls().find(node => node.props['aria-label'] === 'settings.network.reportAllowLan');
  assert.equal(lan.props.checked, false);
  lan.props.onChange({ target: { checked: true } });
  panel.editToken(' demo/new ');
  const conflict = panel.controls().find(node => node.props.className === 'settings-endpoint-fallback');
  assert.match(conflict.props.children, /"configured":19800,"actual":19802/);
  panel.openReport();
  assert.equal(panel.links[0], 'http://127.0.0.1:18500/report?token=sample%26active');
  panel.navigate('data');
  panel.navigate('network');
  assert.equal(panel.byId('settings-report-token').props.value, ' demo/new ');
  assert.equal(panel.byId('settings-report-token').props.type, 'password');
  await panel.submit();
  assert.equal(panel.controls().find(node => node.props.type === 'submit').props.disabled, true);
  await panel.submit();
  assert.deepEqual(JSON.parse(JSON.stringify(requests)), [{
    wsEnabled: true, wsPort: 20800, reportEnabled: true, reportAllowLan: true, reportPort: 18500, reportToken: 'demo/new',
  }]);
  result.resolve({ needsRestart: true, reportActualPort: 18504, reportError: null });
  await settlePromises();
  panel.openReport();
  assert.equal(panel.links[1], 'http://127.0.0.1:18504/report?token=demo%2Fnew');
  assert.ok(panel.controls().some(node => node.props.className === 'settings-restart-hint'));
  assert.equal(panel.controls().filter(node => node.props.className === 'settings-endpoint-fallback').length, 1);
  panel.unmount();
});

test('a failed read offers retry without a fabricated service form or blocking unrelated settings', async () => {
  let attempts = 0;
  const panel = renderPanel(async () => {
    if (!attempts++) throw Error('cannot read services');
    return snapshot;
  });
  await settlePromises();
  assert.ok(!panel.controls().some(node => node.type === 'form'));
  assert.equal(panel.byId('settings-webdav-hosts').props.disabled, false);
  panel.controls().find(node => node.props.children === 'common.retry').props.onClick();
  panel.controls();
  await settlePromises();
  assert.equal(panel.byId('settings-report-token').props.value, snapshot.report_token);
  assert.ok(!panel.controls().some(node => node.props.role === 'alert'));
  panel.unmount();
});

test('a token is required only with HTTP enabled and a failed save leaves the draft editable', async () => {
  let writes = 0;
  const panel = renderPanel(async (name) => {
    if (name === 'get_network_config') return snapshot;
    if (!writes++) throw 'test write failed';
    return { needsRestart: false, reportActualPort: null, reportError: null };
  });
  await settlePromises();
  panel.editToken(' change-this-token ');
  await panel.submit();
  assert.equal(writes, 0);
  panel.editToken(' ');
  await panel.submit();
  assert.equal(writes, 0);
  assert.equal(panel.byId('settings-report-token').props['aria-invalid'], true);
  panel.controls().find(node => node.props['aria-label'] === 'settings.network.reportService')
    .props.onChange({ target: { checked: false } });
  await panel.submit();
  assert.match(panel.controls().find(node => node.props.role === 'alert').props.children, /test write failed/);
  assert.equal(panel.controls().find(node => node.props.type === 'submit').props.disabled, false);
  await panel.submit();
  assert.equal(writes, 2);
  assert.ok(panel.controls().some(node => node.props.children === 'settings.network.saveSuccess'));
  panel.unmount();
});
