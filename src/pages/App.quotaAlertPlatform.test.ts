import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import ts from 'typescript';

const FUNCTION_NAMES = new Set([
  'normalizeQuotaAlertPlatform',
  'assertNeverQuotaAlertPlatform',
  'getQuotaAlertPlatformLabel',
  'getQuotaAlertTargetPage',
  'getQuotaAlertQuickSettingsType',
]);

type ExtractedQuotaAlertApi = {
  normalizeQuotaAlertPlatform: (platform: string | undefined) => string;
  getQuotaAlertPlatformLabel: (
    platform: string,
    t: (key: string, defaultValue: string) => string,
  ) => string;
  getQuotaAlertTargetPage: (platform: string) => string;
  getQuotaAlertQuickSettingsType: (platform: string) => string | null;
};

function extractQuotaAlertApi(source: ts.SourceFile): ExtractedQuotaAlertApi {
  const selected = source.statements.filter(
    (node): node is ts.FunctionDeclaration =>
      ts.isFunctionDeclaration(node) && !!node.name && FUNCTION_NAMES.has(node.name.text),
  );
  assert.equal(
    selected.length,
    FUNCTION_NAMES.size,
    'Expected every quota-alert helper to be declared as a top-level function',
  );
  const script = ts.transpileModule(
    `${selected.map((node) => node.getText(source)).join('\n')}
({
  normalizeQuotaAlertPlatform,
  getQuotaAlertPlatformLabel,
  getQuotaAlertTargetPage,
  getQuotaAlertQuickSettingsType,
});`,
    { compilerOptions: { target: ts.ScriptTarget.ES2022 } },
  ).outputText;
  return vm.runInNewContext(script) as ExtractedQuotaAlertApi;
}

function extractQuotaAlertPlatformValues(source: ts.SourceFile): string[] {
  const declaration = source.statements.find(
    (node): node is ts.TypeAliasDeclaration =>
      ts.isTypeAliasDeclaration(node) && node.name.text === 'QuotaAlertPlatform',
  );
  assert.ok(declaration, 'QuotaAlertPlatform type alias must exist');
  assert.ok(
    ts.isUnionTypeNode(declaration.type),
    'QuotaAlertPlatform must be a string literal union',
  );
  return declaration.type.types.map((member) => {
    assert.ok(
      ts.isLiteralTypeNode(member) && ts.isStringLiteral(member.literal),
      'QuotaAlertPlatform members must be string literals',
    );
    return member.literal.text;
  });
}

const EXPECTED_NORMALIZED: Record<string, string> = {
  antigravity: 'antigravity',
  codex: 'codex',
  claude: 'claude',
  github_copilot: 'github_copilot',
  windsurf: 'windsurf',
  kiro: 'kiro',
  cursor: 'cursor',
  grok: 'grok',
  codebuddy: 'codebuddy',
  codebuddy_cn: 'codebuddy_cn',
  qoder: 'qoder',
  qoder_cn: 'qoder_cn',
  trae: 'trae',
  workbuddy: 'workbuddy',
  minimaxcode: 'minimaxcode',
  zed: 'zed',
};

const EXPECTED_TARGET_PAGE: Record<string, string> = {
  antigravity: 'overview',
  codex: 'codex',
  claude: 'claude',
  github_copilot: 'github-copilot',
  windsurf: 'windsurf',
  kiro: 'kiro',
  cursor: 'cursor',
  grok: 'grok',
  codebuddy: 'codebuddy',
  codebuddy_cn: 'codebuddy-cn',
  qoder: 'qoder',
  qoder_cn: 'qoder-cn',
  trae: 'trae',
  workbuddy: 'workbuddy',
  minimaxcode: 'minimaxcode',
  zed: 'zed',
};

const EXPECTED_QUICK_SETTINGS: Record<string, string | null> = {
  antigravity: 'antigravity',
  codex: 'codex',
  claude: 'claude',
  github_copilot: 'github_copilot',
  windsurf: 'windsurf',
  kiro: 'kiro',
  cursor: 'cursor',
  grok: 'grok',
  codebuddy: 'codebuddy',
  codebuddy_cn: 'codebuddy_cn',
  qoder: 'qoder',
  qoder_cn: 'qoder_cn',
  trae: 'trae',
  workbuddy: 'workbuddy',
  minimaxcode: 'minimaxcode',
  zed: 'zed',
};

function sorted(values: Iterable<string>): string[] {
  return [...values].sort();
}

test('quota alert platform tables stay exhaustive for every QuotaAlertPlatform value', () => {
  const source = ts.createSourceFile(
    'App.tsx',
    readFileSync(new URL('../App.tsx', import.meta.url), 'utf8'),
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TSX,
  );
  const api = extractQuotaAlertApi(source);
  const platforms = extractQuotaAlertPlatformValues(source);
  const translate = (_key: string, defaultValue: string) => defaultValue;

  assert.deepEqual(sorted(platforms), sorted(Object.keys(EXPECTED_NORMALIZED)));
  assert.deepEqual(sorted(platforms), sorted(Object.keys(EXPECTED_TARGET_PAGE)));
  assert.deepEqual(sorted(platforms), sorted(Object.keys(EXPECTED_QUICK_SETTINGS)));

  for (const platform of platforms) {
    assert.equal(
      api.normalizeQuotaAlertPlatform(platform),
      EXPECTED_NORMALIZED[platform],
      `normalizeQuotaAlertPlatform(${platform})`,
    );
    assert.equal(
      api.getQuotaAlertTargetPage(platform),
      EXPECTED_TARGET_PAGE[platform],
      `getQuotaAlertTargetPage(${platform})`,
    );
    assert.equal(
      api.getQuotaAlertQuickSettingsType(platform),
      EXPECTED_QUICK_SETTINGS[platform],
      `getQuotaAlertQuickSettingsType(${platform})`,
    );
    if (platform !== 'antigravity') {
      assert.notEqual(
        api.getQuotaAlertQuickSettingsType(platform),
        'antigravity',
        `${platform} must not fall through to the Antigravity quick-settings panel`,
      );
    }
    assert.ok(
      api.getQuotaAlertPlatformLabel(platform, translate).trim().length > 0,
      `getQuotaAlertPlatformLabel(${platform}) must not be empty`,
    );
  }
});

test('normalizeQuotaAlertPlatform keeps the existing alias handling', () => {
  const source = ts.createSourceFile(
    'App.tsx',
    readFileSync(new URL('../App.tsx', import.meta.url), 'utf8'),
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TSX,
  );
  const api = extractQuotaAlertApi(source);

  assert.equal(api.normalizeQuotaAlertPlatform('claude-cli'), 'claude');
  assert.equal(api.normalizeQuotaAlertPlatform('trae-solo'), 'trae');
  assert.equal(api.normalizeQuotaAlertPlatform('trae_solo_cn'), 'trae');
  assert.equal(api.normalizeQuotaAlertPlatform(undefined), 'antigravity');
  assert.equal(api.normalizeQuotaAlertPlatform('unknown-platform'), 'antigravity');
});