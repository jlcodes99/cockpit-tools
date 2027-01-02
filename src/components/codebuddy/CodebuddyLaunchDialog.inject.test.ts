import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

/** 用函数身份区分「转圈」与「静态」两种图标状态。 */
const Monitor = () => null;
const RefreshCw = () => null;

/** 递归查找指定类型元素（深度优先，支持数组/嵌套 children）。 */
function find(node: ReactNode, type: unknown, match: (props: any) => boolean = () => true): any {
  if (Array.isArray(node)) {
    for (const child of node) {
      const hit = find(child, type, match);
      if (hit) return hit;
    }
    return undefined;
  }
  if (!isValidElement<{ children?: ReactNode }>(node)) return undefined;
  if (node.type === type && match(node.props)) return node.props;
  return find(Children.toArray(node.props.children), type, match);
}

/** 递归收集元素内的全部文本片段。 */
function textOf(node: ReactNode): string {
  if (typeof node === 'string') return node;
  if (typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(textOf).join('');
  if (!isValidElement<{ children?: ReactNode }>(node)) return '';
  return textOf(Children.toArray(node.props.children));
}

/** 收集注入区里的目标按钮 props（class 含 codebuddy-inject-target）。 */
function injectTargetButtons(view: ReactNode): any[] {
  const buttons: any[] = [];
  const walk = (node: ReactNode) => {
    if (!isValidElement(node)) return;
    const props: any = node.props;
    if (typeof props.className === 'string' && props.className.includes('codebuddy-inject-target')) {
      buttons.push(props);
      return;
    }
    Children.toArray(props.children).forEach(walk);
  };
  walk(view);
  return buttons;
}

/** 收集所有带 aria-pressed 的模式切换按钮 props。 */
function modeButtons(view: ReactNode): any[] {
  const buttons: any[] = [];
  const walk = (node: ReactNode) => {
    if (!isValidElement(node)) return;
    const props: any = node.props;
    if (props && typeof props.onClick === 'function' && props['aria-pressed'] !== undefined) {
      buttons.push(props);
    }
    Children.toArray(props.children).forEach(walk);
  };
  walk(view);
  return buttons;
}

function findErrorMessage(view: ReactNode): string | undefined {
  let found: string | undefined;
  const walk = (node: ReactNode) => {
    if (!isValidElement(node) || found) return;
    const props: any = node.props;
    if (props && typeof props.message === 'string' && props.message) {
      found = props.message;
      return;
    }
    Children.toArray(props.children).forEach(walk);
  };
  walk(view);
  return found;
}

function loadDialog(overrides: {
  rememberedMode?: string;
  persisted?: Array<[string, unknown]>;
  launch?: (...args: unknown[]) => Promise<void>;
} = {}) {
  const dialog = loadHookModule(new URL('./CodebuddyLaunchDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: ReactNode) => view },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/plugin-clipboard-manager': { writeText: async () => {} },
    '@tauri-apps/plugin-dialog': { open: async () => null },
    'lucide-react': { Check: () => null, Copy: () => null, Monitor, RefreshCw, Terminal: () => null, X: () => null },
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    '../../hooks/useLaunchTerminalOptions': {
      useLaunchTerminalOptions: () => ({ terminalOptions: [], selectedTerminal: 'system' }),
    },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => overrides.rememberedMode },
    '../../utils/durableUiSettings': {
      CODEBUDDY_CN_LAUNCH_MODE_STORAGE_KEY: 'launch-mode',
      previewDurableUiSetting: (key: string, value: unknown) => { overrides.persisted?.push([key, value]); },
    },
    '../../utils/appLaunchPath': { readMissingLaunchPathApp: () => undefined },
    '../../utils/windowsOperationDialog': { presentWindowsOperationError: () => {} },
    '../../services/codebuddyCliService': {
      getCodebuddyCliWorkingDir: async () => '/saved/project',
      getCodebuddyCliLaunchCommand: async () => 'cmd',
      launchCodebuddyCli: overrides.launch ?? (async () => {}),
    },
    '../CliLaunchFields': { CliLaunchFields: () => null },
    '../PlatformLaunchPathField': { PlatformLaunchPathField: () => null },
    '../icons/CodebuddyIcon': { CodebuddyIcon: () => null },
    '../icons/T3CodeIcon': { T3CodeIcon: () => null },
    '../icons/CodexIcon': { CodexIcon: () => null },
    '../../utils/platformLabel': { getPlatformLabel: (id: string) => id },
    '../ModalErrorMessage': {
      ModalErrorMessage: (props: { message?: string }) => (props.message ? { props } : null),
    },
    '../ClientInitializationStatus': { ClientInitializationStatus: () => null },
  }, {
    document: { body: {} },
    window: {
      setTimeout,
      clearTimeout,
    },
  });
  return dialog;
}

function renderInject(
  handlers: {
    onInjectVscodeExt?: () => Promise<string>;
    onInjectJetBrains?: () => Promise<string>;
    onInjectCli?: () => Promise<string>;
  } = {},
  overrides: { rememberedMode?: string; persisted?: Array<[string, unknown]> } = {},
) {
  const dialog = loadDialog(overrides);
  const closes: Array<boolean | undefined> = [];
  dialog.render(() => dialog.exports.CodebuddyLaunchDialog({
    account: { region: 'china', accountId: 'account-1' },
    accountLabel: 'test-account',
    plan: 'FREE',
    planClass: 'free',
    // 组件仅在传入 onLaunchDesktop 时才会采用 initialMode（否则强制 cli），
    // 真实调用方总是传它，测试必须与契约一致。
    onLaunchDesktop: async () => {},
    initialMode: 'inject',
    ...handlers,
    onClose: (launched?: boolean) => { closes.push(launched); },
  }));
  return { dialog, closes };
}

function clickConfirmation(view: ReactNode) {
  const button = find(view, 'button', (props) => textOf(props.children) === 'common.confirm');
  assert.ok(button, '应显示二次确认按钮');
  button.onClick();
}

test('inject: 只有被点击的目标按钮转圈，另一个保持静态，两者都禁用', async () => {
  let release: (message: string) => void = () => {};
  const pending = new Promise<string>((resolve) => { release = resolve; });
  const { dialog } = renderInject({
    onInjectVscodeExt: () => pending,
    onInjectJetBrains: async () => '已注入 JetBrains',
  });

  const initial = injectTargetButtons(dialog.flush());
  assert.equal(initial.length, 2, '注入 tab 应有两个目标按钮');
  assert.equal(find(initial[0].children, RefreshCw), undefined, '初始不应转圈');
  assert.notEqual(find(initial[0].children, Monitor), undefined, '初始应为静态图标');
  assert.equal(initial[0].disabled, false);

  initial[0].onClick({ currentTarget: { focus() {} } });
  clickConfirmation(dialog.flush());
  await settlePromises();

  const busy = injectTargetButtons(dialog.flush());
  // 被点的 VS Code：转圈 + 禁用
  assert.notEqual(find(busy[0].children, RefreshCw), undefined, '被点击的目标应转圈');
  assert.equal(busy[0].disabled, true);
  // 未点的 JetBrains：静态图标，但也禁用（防并发注入）
  assert.equal(find(busy[1].children, RefreshCw), undefined, '未点击的目标不应转圈');
  assert.notEqual(find(busy[1].children, Monitor), undefined);
  assert.equal(busy[1].disabled, true, '注入中另一个目标也应禁用');

  release('已注入 VS Code');
  await settlePromises();
});

test('inject: 成功后以 launched=true 关闭弹窗一次，且请求过确认', async () => {
  const { dialog, closes } = renderInject({
    onInjectVscodeExt: async () => '已注入 VS Code',
    onInjectJetBrains: async () => '已注入 JetBrains',
  });
  injectTargetButtons(dialog.flush())[0].onClick({ currentTarget: { focus() {} } });
  clickConfirmation(dialog.flush());
  await settlePromises();
  assert.deepEqual(closes, [true]);

});

test('inject: 失败后 spinner 复位且错误可见（「一直转」「静默失败」回归锁）', async () => {
  const { dialog, closes } = renderInject({
    onInjectVscodeExt: async () => { throw new Error('磁盘只读'); },
    onInjectJetBrains: async () => '已注入 JetBrains',
  });
  injectTargetButtons(dialog.flush())[0].onClick({ currentTarget: { focus() {} } });
  clickConfirmation(dialog.flush());
  await settlePromises();

  const view = dialog.flush();
  const after = injectTargetButtons(view);
  // 关键回归锁：失败后必须退出 loading，否则按钮永久转圈
  assert.equal(find(after[0].children, RefreshCw), undefined, '失败后不应仍在转圈');
  assert.notEqual(find(after[0].children, Monitor), undefined);
  assert.equal(after[0].disabled, false, '失败后应可重试');

  const message = findErrorMessage(view);
  assert.ok(message, '应渲染错误消息');
  assert.match(message, /actionFailed/);
  assert.deepEqual(closes, [], '失败不应关闭弹窗');
});

test('inject: 选择目标和取消二次确认均不发起注入', () => {
  let called = 0;
  const { dialog, closes } = renderInject({
    onInjectVscodeExt: async () => { called += 1; return 'ok'; },
  });
  injectTargetButtons(dialog.flush())[0].onClick({ currentTarget: { focus() {} } });
  const section = find(dialog.flush(), 'section');
  assert.match(textOf(section.children), /codebuddyCn.injectConfirm/);
  assert.equal(called, 0);
  find(section.children, 'button', (props) => textOf(props.children) === 'common.cancel').onClick();
  assert.equal(find(dialog.flush(), 'section'), undefined);
  assert.equal(called, 0);
  assert.deepEqual(closes, []);
});

test('inject: CLI 目标有自己的按钮与独立的确认文案', async () => {
  let cliCalls = 0;
  const { dialog, closes } = renderInject({
    onInjectVscodeExt: async () => '已注入 VS Code',
    onInjectCli: async () => { cliCalls += 1; return '已注入 CLI'; },
  });

  const buttons = injectTargetButtons(dialog.flush());
  assert.equal(buttons.length, 2, '未传 JetBrains 时应只有 VS Code 与 CLI 两个目标按钮');
  assert.match(textOf(buttons[1].children), /codebuddyCn\.injectToCli/);

  buttons[1].onClick({ currentTarget: { focus() {} } });
  const section = find(dialog.flush(), 'section');
  // CLI 写的是全局登录态文件，确认文案必须单独说明，不能沿用编辑器那套。
  assert.match(textOf(section.children), /codebuddyCn\.injectConfirmCli/);

  clickConfirmation(dialog.flush());
  await settlePromises();
  assert.equal(cliCalls, 1, '确认后应调用 CLI 注入');
  assert.deepEqual(closes, [true]);
});

test('inject: 切换到注入模式不会写入 launch_mode（该键只承认 desktop/cli）', async () => {
  const persisted: Array<[string, unknown]> = [];
  const { dialog } = renderInject(
    { onInjectVscodeExt: async () => 'ok' },
    { rememberedMode: 'desktop', persisted },
  );
  const toggle = modeButtons(dialog.flush()).find((props) =>
    textOf(props.children).includes('injectToEditors'),
  );
  assert.ok(toggle, '应存在「注入到编辑器」模式切换按钮');
  toggle.onClick();
  await settlePromises();
  assert.deepEqual(persisted.filter(([, value]) => value === 'inject'), [], 'inject 不应被持久化');
});

test('独立 CLI 默认走终端，另两个入口只进入各自的适配流程，不读写桌面启动偏好', async () => {
  const actions: string[] = [];
  const calls: unknown[][] = [];
  const persisted: Array<[string, unknown]> = [];
  const dialog = loadDialog({ rememberedMode: 'desktop', persisted, launch: async (...args) => { calls.push(args); } });
  dialog.render(() => dialog.exports.CodebuddyLaunchDialog({
    account: { cliLoginId: 'personal' }, accountLabel: 'Demo', plan: 'FREE', planClass: 'free',
    onOpenT3: () => actions.push('t3'), onOpenCodexLaunch: () => actions.push('codex'),
    onClose: () => actions.push('close'),
  }));
  await settlePromises();
  const view = dialog.flush();
  const modes = find(view, 'div', props => props.role === 'group').children;
  assert.deepEqual(Children.toArray(modes).map(textOf), ['nav.codebuddyCli', 't3code', 'nav.codex']);
  assert.equal(modes[0].props['aria-pressed'], 'true');
  assert.doesNotMatch(textOf(view), /followTitle|injectToEditors|launchDesktop|followHint/);
  modes[1].props.onClick();
  modes[2].props.onClick();
  assert.deepEqual(actions, ['t3', 'codex']);
  assert.equal(calls.length, 0);
  const submit = find(view, 'form').onSubmit;
  submit({ preventDefault() {} });
  submit({ preventDefault() {} });
  await settlePromises();
  assert.equal(calls.length, 1);
  const [target, terminal, command] = calls[0];
  assert.deepEqual(JSON.parse(JSON.stringify(target)), {
    kind: 'account', account: { cliLoginId: 'personal' }, workingDir: '/saved/project', rememberWorkingDir: true,
  });
  assert.equal(terminal, 'system');
  assert.equal(command, undefined);
  assert.deepEqual(actions, ['t3', 'codex', 'close']);
  assert.equal(persisted.length, 0);
  dialog.unmount();
});
