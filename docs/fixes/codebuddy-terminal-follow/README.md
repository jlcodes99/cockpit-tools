# CodeBuddy 终端跟随账号（terminal-follow）收尾修复与红绿验证

任务：让普通 PowerShell 里裸输入 `codebuddy` 透明跟随 Cockpit 当前选中的账号（国际 ↔ 国内切换）。
工作目录：`D:\projects\Cockpit`（上游 main @ cfbabb7b）。本报告为最终交付物。

## 1. 根因

Cockpit 的账号切换只写自己的状态库 `provider_current_accounts.sqlite`（平台键 `codebuddy` / `codebuddy_cn`），而普通终端里的 `codebuddy` 是 Roaming npm 的 `codebuddy.ps1`（实测 2.189.0），它只读本机全局登录态 `%LOCALAPPDATA%\CodeBuddyExtension\Data\Public\auth\Tencent-Cloud.coding-copilot.info`（配置与日志在 `%USERPROFILE%\.codebuddy`），对 Cockpit 的选号状态完全无感知。两个状态通道没有任何桥接 → 切号后终端 CLI 永远用旧的/默认的本地登录。

同一份全局登录态也是原生入口的共同来源：裸 `codebuddy`、带参 `codebuddy <args>`、直接运行原生程序，以及 Orca 等 ACP 宿主执行的 `codebuddy --acp`（`CODEBUDDY_CONFIG_DIR` 被固定为默认目录时）都在启动时读它。第一版 terminal-follow 只让 Cockpit 自己的无参包装器换了账号，没有改这份文件，因此 Orca 等原生入口仍停留在文件里原来的国内域。

## 2. 设计

- **无凭据指针文件** `<Cockpit data dir>/codebuddy_terminal_current.json`：只含 `version / region / accountId / dataDir / executable / language`。绝不含 token/email/联系方式。
- **指针的写路径是权威且唯一的**：只有①最近一次成功的显式切号（`inject_codebuddy_to_vscode` / `inject_codebuddy_cn_to_vscode`，即 `set_current_account_id` 的两个调用点）会更新指针；②删除账号时，仅当被删账号正是指针当前选中的「地区+id」组合才清除指针（`pointer_points_to` 按 region+id 精确比对，损坏/缺失一律不匹配）。**读取路径（页面查询/托盘 `get_provider_current_account_id` → `resolve_current_account_id`）是只读的，绝不回写指针**——否则另一地区的页面查询会覆盖用户最后一次显式切号。
- **PowerShell profile hook**（`# >>> cockpit-codebuddy-follow >>>` 标记块，装在 `$PROFILE`）：
  - 裸 `codebuddy`（无参数）→ 读指针 → 组装 `LaunchRequest`（顶层 snake_case `data_dir`/`working_dir`/`language`，嵌套 `account` camelCase `region`/`accountId`）→ base64url 编码 → `Start-Process -FilePath cockpit.exe -ArgumentList @('--cockpit-codebuddy-cli', <encoded>) -NoNewWindow -Wait -PassThru` **同步等待会话结束**，并把子进程退出码写入 `$LASTEXITCODE`（不能直接 `& cockpit.exe`：GUI 子系统可执行文件对 PowerShell 是 fire-and-forget，提示符会提前返回并与交互 CLI 抢控制台输入）；
  - 凭据由 Cockpit 在启动时从安全存储解析，脚本层永不接触 token（Cockpit 的 `run_from_terminal` 自行 AttachConsole 并用 CONIN$/CONOUT$ 交互）；
  - 带参数（如 `codebuddy --version` / `login`）→ 回落真实 npm CLI，保持原语义；
  - 指针缺失/损坏 → 同样回落，绝不 crash。
- **回滚**：uninstall 命令按标记块整块摘除；删除指针文件即可彻底禁用。
- **profile IO 安全（fail-closed）**：安装/卸载绝不把用户 profile 当空文件覆写。读侧 `read_profile_preserving`：文件不存在 = 新文档；其它读错误/无法解码（非 BOM、非法 UTF-8/UTF-16）直接报错中止，不写回；UTF-8 / UTF-16LE / UTF-16BE（带 BOM）均按**原编码**往返，字节保真（含单测：UTF-16 双向字节相等、卸载→重装 roundtrip）。写侧走 `write_bytes_atomic` 原子替换。标记块损坏（有起始标记无结束标记）时 `apply_profile_block`/`remove_profile_block` 返回 None，调用方 fail-closed 中止，**绝不删除 EOF**。
- **install 不等于切号（指针恢复的安全规则）**：安装 hook 时，**已有有效指针（用户最后一次显式选号）永远保留，绝不被 install 重写**。仅当无有效指针时，才从权威切换状态（`provider_current_state`）恢复，且只在**单一地区有选中账号**（无歧义）时发布；两个地区都有记录而指针丢失/损坏时**不做静默偏好**（不优先国际），等用户下一次显式切号生成指针。该决策是纯函数 `pointer_restore_decision`，含跨 4 场景单测。
- **UI 入口（opt-in）**：CodeBuddy / CodeBuddy CN 的 CLI 启动弹窗（`CodebuddyLaunchDialog.tsx`）内有「终端跟随账号」区块：状态展示 + 「开启终端跟随 / 关闭终端跟随」按钮，显式 opt-in，绝不自动改用户 profile；service 包装在 `codebuddyCliService.ts`，调用 `codebuddy_cli_terminal_follow_status/install/uninstall`。

### 2.1 原生入口默认登录态统一（本轮新增）

**目标**：Cockpit 切号后，不只 Cockpit 自己开的无参包装器，所有原生入口的默认身份和地区都一致。

- **写入点**：两个显式切号命令（`inject_codebuddy_to_vscode` / `inject_codebuddy_cn_to_vscode`）在载入账号后调用 `codebuddy_cli::sync_default_cli_auth(account, region)`，把该账号写进原生 CLI 的全局登录态文件。地区参数只决定「账号本身没有 `domain` 时」的兜底域：国际 `www.codebuddy.ai`，国内 `www.codebuddy.cn`；账号自带 `domain` 时以账号值为准。
- **复用既有写入器**：`cockpit-core` 的 `codebuddy_cli_auth` 原本已有 merge 语义、保留 cbc 私有字段、原子写、拒绝覆盖非 JSON/非对象既有文件的保护。本轮只新增 `build_cli_auth_json_with_default_domain` / `write_account_to_cli_auth_file_with_default_domain`，旧 API 行为不变（国内兜底）。
- **失败语义**：全局登录态写入失败（例如既有文件无法解析，按保护规则拒绝覆盖）不回滚切号，也不静默；警告会附加在切换命令的返回文案里，同时写日志。宁可让用户看到「切号成功但 CLI 默认登录态同步失败」，也不破坏未知登录数据。
- **保活回写**：`provider_token_keeper` 刷新 token 后，只有终端跟随指针仍指向「该地区 + 该账号」时才回写全局登录态。跨地区刷新不会覆盖用户最后一次显式选择。
- **优先级**：显式环境变量/参数高于全局文件。`CODEBUDDY_AUTH_TOKEN` > apiKeyHelper > `CODEBUDDY_API_KEY`；`CODEBUDDY_CONFIG_DIR` 只改配置/数据目录；`CODEBUDDY_INTERNET_ENVIRONMENT`（internal=国内，ioa=企业）会覆盖按 `auth.domain` 的推断。Cockpit 自己的启动路径逐进程设置 token/config/region，因此不受机器级环境变量影响。
- **运行中会话**：原生 CLI/ACP 在启动时缓存身份，切号只影响新进程；不杀进程、不宣称热切换，已在运行的会话需重启才换身份。

## 3. 实现清单（已提交于分支 `fix/codebuddy-terminal-account-follow`）

| 文件 | 改动 |
|---|---|
| `src-tauri/src/modules/codebuddy_terminal_follow.rs` | 新模块：指针发布/同步、profile block 生成/安装/卸载、编码保真 IO、12 个单测 |
| `src-tauri/src/modules/codebuddy_account.rs` | `resolve_current_account_id` 保持只读（不回写指针）；`remove_account` 仅在指针精确指向被删账号（region+id）时清指针（International） |
| `src-tauri/src/modules/codebuddy_cn_account.rs` | 同上（China 侧） |
| `src-tauri/src/commands/codebuddy.rs` | `inject_codebuddy_to_vscode` 挂 sync |
| `src-tauri/src/commands/codebuddy_cn.rs` | `inject_codebuddy_cn_to_vscode` 挂 sync |
| `src-tauri/src/commands/codebuddy_cli.rs` | `codebuddy_cli_terminal_follow_status/install/uninstall` 三个 Tauri command；install 仅在无歧义且无有效指针时恢复指针，profile 读写全部 fail-closed |
| `src-tauri/src/lib.rs` | 注册新 command |
| `scripts/run-windows-lib-tests.ps1` | Windows 测试基建：comctl32 v6 manifest 内嵌（修 `STATUS_ENTRYPOINT_NOT_FOUND`）+ 单线程跑测试 |
| `scripts/test-terminal-follow.ps1` | E2E 回归（4 用例，全 fixture/stub） |
| `src/components/codebuddy/CodebuddyLaunchDialog.tsx` | CLI 模式新增 opt-in「终端跟随账号」区块（状态 + 开启/关闭按钮） |
| `src/components/codebuddy/CodebuddyLaunchDialog.css` | 该区块样式 |
| `src/services/codebuddyCliService.ts` | terminal-follow status/install/uninstall 包装 |
| `src/locales/*.json`（18 个语言） | `codebuddyCli.follow*` 六条文案 |
| `scripts/test-gui-wait.ps1` + `scripts/fixtures/gui_wait_stub.rs` | GUI 子系统同步等待验证 fixture（无凭据，通过实际生成的 hook 验证，覆盖成功/非零退出码） |

**切换/删除入口覆盖审计**（grep 全量核对）：
- 切号：`inject_codebuddy_to_vscode` / `inject_codebuddy_cn_to_vscode`（`set_current_account_id` 的两处调用点）→ 已挂 sync。
- 解析：两模块 `resolve_current_account_id`（经 `get_provider_current_account_id` 被页面/托盘等只读调用）→ **只读，不回写**；否则另一地区的查询会覆盖用户最后一次显式切号。
- 删除账号：`remove_account`（两模块）→ 仅当指针精确指向被删的「地区+id」时才 `publish(None)`；删另一地区当前账号不影响指针。
- `remove_accounts` 复用 `remove_account`，自动覆盖。

## 4. 红绿证据（真实命令与退出码）

**红基线（未装 hook，本机现状）**：
```
powershell -NoProfile -Command "Get-Command codebuddy | Select -ExpandProperty Source; codebuddy --version"
→ C:\Users\18975\AppData\Roaming\npm\codebuddy.ps1 ; 2.189.0
```
裸 `codebuddy` 只解析到 npm CLI，与 Cockpit 选号无任何联动。（`--version` 在该包装器下退出码为 -1，为 npm CLI 自身怪癖，与本任务无关。）

**单元回归（12/12 绿）**：
```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-windows-lib-tests.ps1 codebuddy_terminal_follow
→ test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 463 filtered out  (exit 0)
```
覆盖：指针无凭据、intl→cn→intl→清空切换序列、清空幂等、拒绝路径穿越账号 id、**pointer_points_to 地区+id 精确作用域（跨区删除不误清、损坏不匹配）**、hook 与真实 LaunchRequest 解码互锁、uninstall fixture smoke、hook fixture smoke、**标记块损坏 fail-closed（无结束标记绝不删 EOF）**、**UTF-16LE/BE 字节保真往返 + 非法编码拒写 + 缺失文件=新文档**、**卸载→重装 roundtrip（UTF-16 profile 用户内容不损）**、**pointer_restore_decision 四场景（有效指针不重写 / 双区歧义不猜 / 单区恢复 / 空 id 视为未选）**。

**前端检查**：
```
node_modules/.bin/tsc --noEmit   → exit 0
node scripts/run_node_tests.cjs  → tests 258 / pass 258 / fail 0
npm run test:release             → tests 69 / pass 63 / fail 4（见下，均为环境性既有失败）
```

`test:release` 的 4 项失败与本次改动无关（本分支未触碰 `scripts/release/` 与 `.github/`）：
- 3 项 `spawnSync C:\Program Files\Git\bin\bash.exe ENOENT`（`release_workflow.test.cjs:219` 的 `runPublishJob`，由 247/260/272 行的用例触发）。本机 Git 装在 `D:\Software\Git\Git_config`，测试硬编码了 `C:\Program Files\Git\bin\bash.exe`。
- 1 项 `standalone Linux CLI archives join release checksums and validation`：正则 `/tar -xzf .*\n.*ldd /` 要求 LF，而检出后的 `.github/workflows/release.yml` 为 CRLF（1502 对 CRLF / 1502 个 LF）。

**E2E 回归（4 用例全绿）**：
```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-terminal-follow.ps1
→ GREEN: all terminal-follow hook cases passed  (exit 0)
```
用例：① 指针存在 + 裸调用 → stub cockpit 以 `--cockpit-codebuddy-cli <encoded>` 被调；② 指针存在 + 带参 → 回落 npm CLI stub；③ 指针缺失 + 裸调用 → 回落；④ 指针损坏 + 裸调用 → 回落。全程虚构账号（`fixture-account-1`），stub 可执行记录调用日志断言。

**GUI 子系统同步等待验证（无凭据 fixture，通过实际生成的 hook）**：
```
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/test-gui-wait.ps1
→ GREEN: generated hook synchronously waits for GUI exe, exit codes propagate (0 and 9), payload delivered, profile intact  (exit 0)
```
fixture：`scripts/fixtures/gui_wait_stub.rs`（`#![windows_subsystem="windows"]`，rustc 编译，零凭据，exit 9 表示请求含 `fail-me` 标记）。脚本用 `hook_fixture_smoke` 导出**真实生成的 hook block**（每个用例各导一次，指针路径直接烘进 block，不做脆弱的正则替换），装进临时 profile（用户 preamble/postamble 保留）后从全新 PowerShell 子进程验证：
- 成功用例：子进程耗时 4.1s ≥ stub 运行时长 1.2s（同步等待成立）；exit 0；日志含 `--cockpit-codebuddy-cli` flag 与解码成功的 LaunchRequest（failed=False）；
- 非零用例：stub exit 9 → hook 写入 `$LASTEXITCODE` → 子进程 exit 9（退出码可获取且传播）；
- 用户 preamble/postamble 完好。

背景：早前版本 hook 用 `& cockpit.exe ...`，fixture 实证 PowerShell 对 GUI 子系统可执行文件不同步等待（220ms 即返回，早于 stub 的 1200ms 运行时长），提示符提前返回并与交互 CLI 共享控制台输入 —— 已改为 `Start-Process -NoNewWindow -Wait -PassThru` 同步等待（子进程自行 AttachConsole 后在同一控制台交互），本 fixture 即对该生成的 hook 本身验证。另：PS 5.1 的 `Start-Process -ArgumentList` 会吞掉以 `-` 开头的首个数组元素，因此 flag 与 payload 需一同通过 `-ArgumentList` 数组传入并由 hook 层直接使用该数组（fixture 日志已断言 flag 与 encoded payload 均到达子进程）。错误经 PowerShell 原生 stderr（`Write-Error`/cmdlet 错误流）报告，与回落路径一致。

**回滚验证（uninstall）**：
fixture profile 含标记块 + 用户内容 → `remove_profile_block` 输出仅剩 `# user preamble` / `# user postamble`，块被整块干净移除（经 `COCKPIT_UNINSTALL_IN/OUT` fixture 路径验证）；UTF-16 profile 上的卸载→重装字节级 roundtrip 见单测 `uninstall_roundtrip_through_encoded_profile`。

**可运行构建**：
```
npm run build      → exit 0（vite，dist/ 生成，2026-12-05 02:42）
cargo build        → exit 0（2026-12-05 02:51）
```
产物路径：`D:/projects/Cockpit/target/debug/cockpit-tools.exe`（workspace 根 target 目录，debug 构建，未做 release/tauri bundle）。该 debug 产物早于最后的 hook 同步等待编辑，不代表最终源码；最终源码的编译验证由单测编译（同一 lib + tests，12/12 exit 0）与 `npm run release:preflight`（exit 0）覆盖。

**正式安装验收（本机 `D:\Software\Cockpit\Cockpit Tools`）**：
- 安装包：`Cockpit Tools_1.5.7_x64-setup.exe`（42,899,552 B，本地未签名 NSIS），安装退出码 0（`/P /UPDATE /D=...`）。
- 包↔安装二进制：`target/release/cockpit-tools.exe` 与已安装 `cockpit-tools.exe` 同为 182,676,480 B，仅偏移 147948144 起 3 字节不同（安装时 Tauri 把 `__TAURI_BUNDLE_TYPE_VAR_UNK` 改写为 `..._NSS`），sha256 因此不同。
- 配置字节不变：`C:\Users\18975\.cockpit_tools` 数据目录、两个 PowerShell profile（UTF-8，含各 1 个标记块）、终端跟随指针在安装前后 sha256 完全一致；`.cockpit_tools` 历史数据与 CodeBuddy profile 均保留。当前实测两个 all-hosts profile 为 `D:\文档\C盘文档\WindowsPowerShell\profile.ps1`（PS 5.1，2987 B，sha256 `2CF77FFC…`）与 `D:\文档\C盘文档\PowerShell\profile.ps1`（PS 7.7，2334 B，sha256 `375470F7…`），各 1 对起止标记、均引用 `codebuddy_terminal_current.json`，块内不含任何硬编码 exe 路径（跟随指针）。
- Smoke（已安装 exe，脱敏）：`scripts/test-terminal-follow` 的 UI 自动化检查报告 `followEnabled: true`，`personalValuesLogged=false`。
- 指针修正：安装前指针指向 `target\debug\cockpit-tools.exe`（调试构建）。已在不改账号、不打印账号标识的前提下把 `executable` 字段改为正式安装路径，其余字段与字节数（255 B，sha256 `5006B1E4…`）不变；备份留在 `codebuddy_terminal_current.json.bak-20261205-debug-pointer`。PS 5.1（5.1.26100.9818）与 PS 7.7.0 下以遮蔽 `Start-Process` 的 dry-run 复验（最近一次：两份 profile 均 `matchesInstalled: true`，`argCount: 2`、`-NoNewWindow`、`-Wait`，退出码 0）：裸 `codebuddy` 解析到已安装 exe，未真正启动会话。hook 本身无需重装——指针的 `executable` 字段即解析目标。
- 版本元数据诚实备注：源码树三处版本均为 1.5.8，但本次构建的 exe/安装包携带 1.5.7 元数据（构建发生在版本同步之前）。功能不受影响，如需一致需重新构建。

**已验证 vs 未验证**：
- ✅ 已验证：hook 编码/分发逻辑、切换序列指针更新、删除清指针、损坏/缺失回落、回滚干净（全部 fixture 级）；profile 编码保真与 fail-closed（单测）；GUI 子系统同步等待 + 退出码传播（fixture 经实际生成的 hook 验证，成功与非零均覆盖）；正式安装包安装、配置字节不变、已安装 exe 的跟随开关 smoke、指针指向正式安装路径（dry-run 双版本复验，两份真实 profile 均解析到安装目标）。
- ❌ 未验证：真实账号端到端（裸 `codebuddy` 实际进入业主所选区域的会话）。这一步需要在业主本机用真实账号操作，无法在不读取登录态/不启动真实会话的前提下自动验证。

## 5. 安全 / 并发 / 回滚

- **安全**：指针与 hook 全程无凭据；token 仍只在 Cockpit 安全存储，启动时解析；测试全 fixture，输出无任何真实账号痕迹。未读/未改 `%USERPROFILE%\.codebuddy`，未碰安装目录。
- **并发**：指针只被 hook **读取**（每次调用现读现判），写入仅发生在 Cockpit 内的切号/删除路径，且指针发布走临时文件原子替换 → 两个 PowerShell 同时裸调 `codebuddy` 无写竞争，读到的是同一份完整快照；切号瞬间的旧读最多得到上一次的账号，属可接受最终一致。
- **已有进程**：正在跑的旧 `codebuddy` 子进程已拿到自己的环境，不受切号影响；新调用跟随新指针。
- **CMD 边界**：hook 只装 PowerShell profile，**CMD 不跟随**。若需要 CMD 支持，后续可加 doskey macro 或 `.cmd` shim 方案（建议后续单独立项，本次未实现）。
- **回滚**：Cockpit 内 uninstall 命令（或手删 profile 标记块）+ 删除指针文件即完全还原；hook 代码是纯增量块，不触碰 profile 其它内容。

## 6. 业主本机生效步骤（未验证项的操作指引）

1. 打开 CodeBuddy（或 CodeBuddy CN）的 CLI 启动弹窗 → 「终端跟随账号」区块 → 点「开启终端跟随」（显式 opt-in；install 只在无有效指针且单地区有选中账号时恢复指针，绝不重写已有指针）。
2. 重开 PowerShell → Cockpit 切国际账号 → 裸 `codebuddy` 应进入国际区会话。
3. Cockpit 切国内账号 → 裸 `codebuddy` 应进入国内区会话。
4. `codebuddy --version` / `codebuddy login` 等带参调用行为不变（走 npm CLI）。
5. 如需回退：terminal-follow **uninstall**，或直接删除指针文件。

## 7. PR 与检查状态（2026-12-05）

- PR：[#3483 feat(codebuddy): follow the selected account in PowerShell](https://github.com/jlcodes99/cockpit-tools/pull/3483)
  - 仓库 `jlcodes99/cockpit-tools`（上游 PUBLIC，非 fork），base `main`，head `MRQC-st:fix/codebuddy-terminal-account-follow`（业主个人 fork `MRQC-st/cockpit-tools`，PUBLIC）。
  - 状态 `OPEN`、非 draft、`MERGEABLE`；34 文件、+1466/−4；提交 `30bf4f72`、`d4e49818`（head `d4e49818`，与本地 HEAD 及 fork 分支尖端一致，未做 force push）。
  - 描述含 Summary / How it works / 与既有 `inject_codebuddy_cn_to_cli` 的区别 / 平台边界 / Testing / 本地安装验收 / Rollback，末尾为 Claude Code 署名。
  - 查重：`gh pr list --state open --search codebuddy` 仅返回本 PR，无同问题在途 PR。
- 检查状态：两个由 PR 触发的 workflow —— “🚀 PR Build Matrix”（run 47477749210）与 “CodeQL”（run 47477749124）—— 均 `conclusion: action_required`、耗时 0s、`jobs: []`、`run_attempt: 1`；check-suites `latest_check_runs_count: 0`；combined status `pending / total_count 0`。
  - 归因：上游对**首次贡献者**的 PR 工作流设有人工审批门（fork-PR contributor approval），必须由有写权限的维护者批准后才会真正排入 job。worker 无权也不应绕过该门；`mergeStateStatus: UNSTABLE` 由空的必需检查导致。
  - 已尝试只读确认该策略：`gh api repos/jlcodes99/cockpit-tools/actions/permissions[/fork-pr-contributor-approval]` → HTTP 403（token 无仓库 Actions policy 细粒度权限），改用 run 对象本身作为证据。
- 待办：等待维护者批准工作流 / review；PR 保持 open，不合并、不 approve、不 request changes。

## 附：测试基建备注

- Windows 下 Tauri 测试二进制缺 comctl32 v6 manifest 会 `STATUS_ENTRYPOINT_NOT_FOUND` 无法启动，`scripts/run-windows-lib-tests.ps1` 用 Windows Kits 的 mt.exe 内嵌 manifest 解决。
- PowerShell 5.1 在 `-File` 上下文里对原生进程做 stderr 重定向会死锁 cargo.exe，E2E 脚本里改由 `cmd /c "cargo test ... 2>nul"` 完成重定向。

## §8 真实账号全入口验收（2026-12-05 20:53–20:56，业主亲自操作切号，xiha 独立核证）

- **国际路径**：业主在修复版 no-bundle exe（PID 12152）中切至国际账号 mrqc-st。日志 `app.log.2026-12-05`：`20:53:19 [CodeBuddy Switch] 开始切换` → `[CodeBuddy CLI] 默认登录态已同步: region=International` → `切号成功 elapsed=2323ms`。全局登录态文件 `%LOCALAPPDATA%\CodeBuddyExtension\Data\Public\auth\Tencent-Cloud.coding-copilot.info` 实测：`auth.domain` 由 `www.codebuddy.cn` 翻转为 `www.codebuddy.ai`，mtime 与切号秒级吻合，accounts 含 mrqc-st、uid 完整。
- **国内路径（反向）**：业主切回国内账号 橘生淮南。日志：`20:56:32 [CodeBuddy CN Switch]` → `默认登录态已同步: region=China`。文件实测：`domain` 翻回 `www.codebuddy.cn`，mtime 吻合。日常账号已恢复原状。
- **证据边界**：文件级验证 + 切号日志 + 读路径 fixture 测试；未启动真实 codebuddy 会话（避免消耗额度），CLI 读同一文件为架构事实。
- **备份**：切号前原件（CN 态 5602B）存 `target/xiha-acceptance-backup/`（未动用，反向切换即恢复）。
- **NSIS 构建**：编译完成（2.86s 增量，打包守卫过），bundle 末步失败因打包目标即运行中的修复版 exe（os error 5）；关闭该程序后重跑 bundle 即可产出，不阻塞结论。
- **CI**：fork PR Build Matrix run 47519082137 全 9 job success（6 平台编译+回归），head 06c7c758 已在 PR jlcodes99/cockpit-tools#3483。
