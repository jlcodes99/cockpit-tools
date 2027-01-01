import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import * as presentation from '../../utils/codexProxyPresentation';
import type { ProxySourceDraft } from './CodexProxyResourceForm';

test('Verge install links are subscription inputs and HTTP proxy credentials still stay local', () => {
  for (const input of [
    'clash://install-config?url=https://sub.invalid/?a=b&c=d',
    ' CLASH-VERGE://install-config?name=Lab&url=https%253A%252F%252Fsub.invalid ',
    'https://sub.invalid:8443/config&target=clash',
    'https://sub.invalid/?token=x',
  ]) assert.equal(presentation.detectProxyInputKind(input), 'subscription');
  for (const input of [
    'https://user:pass@localhost:7890',
    'http://127.0.0.1:8080',
    'socks5://localhost:7890',
    'https://first.invalid/\nhttps://second.invalid/',
    'proxy-providers:\n  remote: {type: http, url: https://sub.invalid/s}',
  ]) assert.equal(presentation.detectProxyInputKind(input), 'manual');
});

function flatten(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(flatten);
  if (!node?.props) return [];
  return [node, ...flatten(node.props.children)];
}

function form() {
  const submissions: ProxySourceDraft[] = [];
  const previews: string[] = [];
  const ignore = () => {};
  class MockFileReader {
    result?: string;
    onloadend: () => void = ignore;
    readAsText(file: { text: string }) { this.result = file.text; this.onloadend(); }
  }
  const dropdown = () => null;
  const app = loadHookModule(new URL('./CodexProxyResourceForm.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    'react-dom': { createPortal: (tree: unknown) => tree },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => 'socks5' },
    '../../utils/durableUiSettings': { previewDurableUiSetting: ignore },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: ignore },
    '../../hooks/useModalScrollLock': { useModalScrollLock: ignore },
    '../../hooks/useEscClose': { useEscCloseTopmost: ignore },
    '../SingleSelectDropdown': { SingleSelectDropdown: dropdown },
    '../../utils/codexProxyPresentation': presentation,
    '../../services/codexProxyCatalogService': {
      previewProxyImport: async (input: string) => {
        previews.push(input);
        return { nativeProfile: true, structured: true, valid: 0, invalid: 0, duplicates: 0, rows: [] };
      },
    },
  }, { document: { body: {} }, URL, FileReader: MockFileReader });
  app.render(() => app.exports.CodexProxyResourceForm({
    busy: false, error: '', onEdit: ignore, onClose: ignore, onSubmit: (draft: ProxySourceDraft) => submissions.push(draft),
  }));
  const control = (match: (node: any) => boolean) => {
    const element = flatten(app.flush()).find(match);
    assert.ok(element);
    return element.props;
  };
  return {
    submissions, previews, unmount: app.unmount,
    paste: (value: string) => control(n => n.type === 'textarea').onChange({ target: { value } }),
    file: (name: string, text: string, size = text.length) => control(n => n.props.type === 'file').onChange({ target: { files: [{ name, text, size }] } }),
    downloadMode: (mode: string) => control(n => n.type === dropdown && n.props.options.some((item: any) => item.value === 'direct')).onChange(mode),
    field: (placeholder: string, value: string) => control(n => n.props.placeholder === placeholder).onChange({ target: { value } }),
    alert: () => control(n => n.props.role === 'alert').children,
    submit: () => control(n => n.type === 'button' && n.props.className === 'btn btn-primary'),
  };
}

test('download options apply only to subscription requests and an empty custom proxy never submits', () => {
  const ui = form();
  const input = 'clash://install-config?url=https://private.invalid/?q=a+b&token=x';
  ui.paste(input);
  ui.downloadMode('custom');
  ui.field('Clash Verge', 'test-agent/1');
  ui.submit().onClick();
  assert.equal(ui.submissions.length, 0);
  assert.equal(ui.alert(), 'codex.proxy.invalidUrl');
  ui.field('http://127.0.0.1:7890', 'https://example.invalid/sub?token=private');
  ui.submit().onClick();
  assert.equal(ui.alert(), 'codex.proxy.invalidUrl');
  assert.equal(ui.submissions.length, 0);
  ui.field('http://127.0.0.1:7890', 'http://localhost:7777');
  ui.submit().onClick();
  assert.equal(ui.submissions[0].kind, 'subscription');
  assert.equal(ui.submissions[0].input, input);
  assert.equal(ui.submissions[0].options.subscription?.userAgent, 'test-agent/1');
  assert.equal(ui.submissions[0].options.subscription?.proxy, 'http://localhost:7777');
  ui.downloadMode('direct');
  ui.submit().onClick();
  assert.equal(ui.submissions[1].options.subscription?.direct, true);
  assert.equal(ui.submissions[1].options.subscription?.proxy, '');
  assert.deepEqual(ui.previews, []);
  ui.unmount();
});

test('a selected Clash file is previewed, named and imported in full without subscription request options', async () => {
  const ui = form();
  ui.file('too-large.yaml', '', presentation.PROXY_IMPORT_MAX_BYTES + 1);
  assert.equal(ui.alert(), 'codex.proxy.catalog.tooLarge');
  assert.equal(ui.submit().disabled, true);
  ui.file('empty.yaml', '  ');
  assert.equal(ui.alert(), 'codex.proxy.catalog.invalidInput');
  const config = 'proxy-providers: {}\n#' + 'x'.repeat(2 * 1024 * 1024);
  ui.file('Office.YML', config);
  assert.equal(ui.submit().disabled, true);
  await new Promise(resolve => setTimeout(resolve, 330));
  assert.equal(ui.submit().disabled, false);
  ui.submit().onClick();
  assert.equal(ui.previews[0], config);
  assert.equal(ui.submissions[0].kind, 'manual');
  assert.equal(ui.submissions[0].input, config);
  assert.equal(ui.submissions[0].options.fallbackName, 'Office');
  assert.equal(ui.submissions[0].options.subscription, undefined);
  ui.unmount();
});
