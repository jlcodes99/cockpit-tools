import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

// Guard the "Auto Import" toolbar entry: it must stay on the account overview
// toolbar next to the import/sort icon, not hidden inside the add-account tabs.
const panelPath = new URL('./CodexAccountsOverviewPanel.tsx', import.meta.url);
const dialogPath = new URL('./CodexAddAccountDialog.tsx', import.meta.url);
const panelSource = readFileSync(panelPath, 'utf8');
const dialogSource = readFileSync(dialogPath, 'utf8');

function parse(source: string, name: string) {
  return ts.createSourceFile(name, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
}

function findButton(src: ts.SourceFile): ts.JsxElement {
  let found: ts.JsxElement | undefined;
  const visit = (node: ts.Node) => {
    if (ts.isJsxElement(node)) {
      const className = node.openingElement.attributes.properties.find(
        (prop): prop is ts.JsxAttribute =>
          ts.isJsxAttribute(prop) && prop.name.getText(src) === 'className',
      );
      if (className && className.initializer &&
          className.initializer.getText(src).includes('codex-auto-import-btn')) {
        found = node;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(src);
  assert.ok(found, 'toolbar auto-import button is missing');
  return found;
}

test('auto-import button lives in the overview toolbar and opens the autoLogin flow', () => {
  const src = parse(panelSource, 'CodexAccountsOverviewPanel.tsx');
  const button = findButton(src);
  const text = button.getText(src);

  // The button itself must be a top-level toolbar control.
  assert.match(text, /className="btn btn-secondary codex-auto-import-btn"/);
  assert.match(text, /openCodexAddModal\("autoLogin"\)/);
  assert.match(text, /t\(\s*"codex\.autoLogin\.toolbar",\s*"自动导入"\s*\)/);
  assert.match(text, /codex\.autoLogin\.toolbarHint/);

  // Busy-state guards must not be dropped.
  assert.match(text, /props\.importing/);
  assert.match(text, /props\.tempLoginRunning/);
  assert.match(text, /batchImportBusy/);

  // Walk up the JSX tree: it must be inside AccountOverviewToolbar ...
  let node: ts.Node | undefined = button.parent;
  let inToolbar = false;
  let inTabs = false;
  while (node) {
    if (ts.isJsxElement(node)) {
      const tag = node.openingElement.tagName.getText(src);
      if (tag === 'AccountOverviewToolbar') inToolbar = true;
      const className = node.openingElement.attributes.properties.find(
        (prop): prop is ts.JsxAttribute =>
          ts.isJsxAttribute(prop) && prop.name.getText(src) === 'className',
      );
      if (className?.initializer?.getText(src).includes('modal-tabs')) inTabs = true;
    }
    node = node.parent;
  }
  assert.ok(inToolbar, 'auto-import button must be inside AccountOverviewToolbar');
  assert.ok(!inTabs, 'auto-import button must NOT be inside the add-account modal tabs');

  // ... and it must be positioned after the filter/sort disclosure and before the "+" button.
  const toolbarText = src.text.slice(src.text.indexOf('<AccountOverviewToolbar>'));
  const autoIndex = toolbarText.indexOf('codex-auto-import-btn');
  const responsiveEnd = toolbarText.indexOf('</ResponsiveDisclosure>');
  const addIndex = toolbarText.indexOf('data-guide-add');
  assert.ok(autoIndex > responsiveEnd, 'auto-import button must follow the import/sort icon group');
  assert.ok(autoIndex < addIndex, 'auto-import button must sit to the left of the add-account button');
});

test('auto-import entry is not duplicated inside the add-account dialog', () => {
  assert.ok(!dialogSource.includes('codex-auto-import-btn'));
  // The existing tab stays as a secondary path, wired to the same autoLogin flow.
  assert.match(dialogSource, /addTab === "autoLogin" && <CodexAutoLoginBatch/);
});

test('every locale exposes the toolbar label and hint', () => {
  const dir = new URL('../locales/', import.meta.url);
  const files = readdirSync(dir).filter((name) => name.endsWith('.json'));
  assert.ok(files.length >= 18, 'locale files are missing');
  for (const name of files) {
    const locale = JSON.parse(readFileSync(new URL(name, dir), 'utf8'));
    const autoLogin = locale?.codex?.autoLogin;
    assert.ok(autoLogin, `${name}: codex.autoLogin missing`);
    assert.ok(typeof autoLogin.toolbar === 'string' && autoLogin.toolbar.length > 0,
      `${name}: codex.autoLogin.toolbar missing`);
    assert.ok(typeof autoLogin.toolbarHint === 'string' && autoLogin.toolbarHint.length > 0,
      `${name}: codex.autoLogin.toolbarHint missing`);
  }
});
