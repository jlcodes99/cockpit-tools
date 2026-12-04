/** CodeBuddy CN 注入结果（后端 InjectOutcome 序列化后的统一形状）。 */
export interface InjectOutcome {
  ok: boolean;
  /** 机器可读目标：vscode_ext | jetbrains | cli。 */
  target: 'vscode_ext' | 'jetbrains' | 'cli';
  /** 写入目标数量。 */
  count: number;
  /** 实际写入位置（数据库路径或 IDE 配置目录）。 */
  written: string[];
  /** 账号展示名。 */
  accountLabel: string;
  /**
   * 用户需要执行什么才能让新账号生效（稳定代码，不是文案）。
   * 文案由 src/utils/codebuddyInjectNotice.ts 用 i18n 渲染。
   */
  reloadHintCode: 'restart_vscode_24h' | 'restart_ide' | 'restart_cli';
}
