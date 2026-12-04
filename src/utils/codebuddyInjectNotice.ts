import type { TFunction } from 'i18next';

/**
 * 后端只回结构化字段（target / reloadHintCode），用户可见文案在这里拼。
 *
 * 与 pelican.error.* / codex.builtinPolicy.* 同一范式：稳定代码在 UI 边界翻译。
 * 未知 code 一律走 unknown 兜底——后端新增取值时宁可显示保守文案，
 * 也不要把原始代码直接丢给用户。
 *
 * 每个 key 都是字面量：scripts/locale_references.cjs 靠扫描 t('字面量') 保证
 * 18 个语言包都补齐，模板字符串拼 key 会绕过那道门禁。
 */
export interface InjectOutcomeLike {
  accountLabel: string;
  target: string;
  reloadHintCode: string;
}

function reloadHint(code: string, t: TFunction): string {
  switch (code) {
    case 'restart_vscode_24h':
      return t('codebuddyCn.injectReloadHint.restartVscode24h');
    case 'restart_ide':
      return t('codebuddyCn.injectReloadHint.restartIde');
    case 'restart_cli':
      return t('codebuddyCn.injectReloadHint.restartCli');
    default:
      return t('codebuddyCn.injectReloadHint.unknown');
  }
}

/** 把注入结果渲染成一句人话；函数本身不含任何语言文本。 */
export function formatInjectNotice(outcome: InjectOutcomeLike, t: TFunction): string {
  const values = { account: outcome.accountLabel, hint: reloadHint(outcome.reloadHintCode, t) };
  switch (outcome.target) {
    case 'vscode_ext':
      return t('codebuddyCn.injectResult.vscodeExt', values);
    case 'jetbrains':
      return t('codebuddyCn.injectResult.jetbrains', values);
    case 'cli':
      return t('codebuddyCn.injectResult.cli', values);
    default:
      return t('codebuddyCn.injectResult.unknown', values);
  }
}
