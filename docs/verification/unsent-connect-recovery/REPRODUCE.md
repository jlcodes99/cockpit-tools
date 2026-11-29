# 连接恢复定向复现

本说明给出实际验收使用的库测试命令和 17 个定向筛选。运行前须建立下述独立环境，不能直接在日常生产应用环境中粘贴执行。最终源码身份、产物摘要、准确计数和通过状态以报告为准。

本地草稿 reproduction.ps1 仅做过 AST/静态检查，尚未经端到端或 mock 成功/失败验证，**不作为公开交付的一部分**。以下命令不依赖该草稿，也不依赖作者的本机路径。

## 隔离前提

使用专用 checkout、专用 Windows 测试账号/虚拟机，或经审查的子进程启动器。构建和测试均须在隔离完成后运行：

- 使用可信的 Windows x64 Rust/MSVC/SDK；明确 cargo.exe、rustc.exe、rustdoc.exe 和 linker 路径，不自动安装工具、不调用 rustup 更新。
- 子进程环境从空集合开始，仅加入 Windows 系统变量、明确工具目录及所需 INCLUDE/LIB/LIBPATH/MSVC/SDK 路径。实际原启动器使用 ProcessStartInfo.Environment.Clear()；未复制父 shell 全部环境。
- USERPROFILE、HOME、APPDATA、LOCALAPPDATA、TEMP、TMP、TMPDIR 指向本次专用目录。每个测试组使用独立 profile/data/temp。
- COCKPIT_TOOLS_TEST_DATA_DIR、COCKPIT_TEST_DATA_DIR、COCKPIT_TOOLS_DATA_DIR 指向对应组的空数据目录，不能指向生产数据。
- CARGO_HOME 使用无 config/config.toml/credentials/credentials.toml 的专用依赖 cache；CARGO_TARGET_DIR 使用独立 target。拒绝 checkout/祖先意外 Cargo 配置或逃出范围的 reparse point。
- 不继承 HTTP_PROXY/HTTPS_PROXY/ALL_PROXY、CODEX、COCKPIT live opt-in、凭据、Git 配置覆盖、RUSTFLAGS 或 RUST_MIN_STACK。设置 NO_PROXY=*。
- 保留 CARGO_BUILD_JOBS=2、CARGO_PROFILE_DEV_DEBUG=0、CARGO_PROFILE_TEST_DEBUG=0。不增大默认线程栈，不放宽生产超时。
- 禁止构建或测试期间编辑源码。对 tracked 和非 ignored untracked 文件前后计算指纹；变化则该运行无效。前后指纹不能证明中途改动后又恢复从未发生。

实际本机验收采用上述清空环境、独立数据与路径检查流程；它是进程/目录隔离，不是 OS 网络或凭据沙箱。可信源码和工具链是前提；需要更强隔离时使用独立虚拟机。公开材料不包含原启动器的本机专用路径。

## 构建

在已隔离的 checkout 工作目录，从明确 Rust 工具链调用：

```powershell
& $cargoExe test --locked --offline -p cockpit-tools --lib --no-run --message-format=json
if ($LASTEXITCODE -ne 0) { throw '库测试构建失败；保留日志。' }
```

$cargoExe 是维护者指定的绝对工具路径，不是从不受信任 PATH 选择的程序。离线 cache 必须满足锁文件；需初次下载依赖时可省略 --offline，但仍使用独立 cache 和无凭据环境。不要静默退回日常 Cargo home 或代理。

保存完整 Cargo JSON stdout、stderr 和退出码。从成功的 compiler-artifact 事件中选择 target.name=antigravity_cockpit_tools_lib 且 profile.test=true 的唯一 executable，确认它位于本次 target 目录，记录其 SHA256/字节数。只运行这一个产物；不要按 glob 选最近 EXE。若复制到测试目录，复制前后 hash 必须一致，并按平台需要保留测试程序 manifest。

**这是库测试 EXE，不能作为应用安装。** 普通库测试不验证生产前端 dist、完整 Tauri Release、WebView 或安装器；本流程不启动 UI、不替换正在运行的程序。

## 17 个定向筛选

在每组对应的空 profile/data/temp 子进程中执行同一已核验测试 EXE。命令模板：

```powershell
& $testExe $filter --nocapture --test-threads=1
$testExitCode = $LASTEXITCODE
if ($testExitCode -ne 0) { throw "测试组失败，exit=$testExitCode；停止后续组并保留日志。" }
```

$testExe 为上述唯一绝对产物路径，$filter 按最终实际批次顺序依次取下表。任何组失败即停止；cooldown 单独预检曾先执行，最终完整批次在最后再次执行它。每组实际 stdout 须有 passed>0、failed=0、ignored=0 的汇总；仅退出码为 0、没有匹配测试也不算通过。

| 顺序 | 精确筛选 |
| --- | --- |
| 1 | modules::codex_native_api::connect_recovery_http_tests:: |
| 2 | modules::codex_native_api::retry::layout_tests:: |
| 3 | modules::codex_native_api::execution::layout_tests:: |
| 4 | modules::codex_native_api::network_recovery::tests:: |
| 5 | modules::codex_native_api::diagnostics::connection_metadata_tests:: |
| 6 | modules::codex_native_api::lifecycle::tests:: |
| 7 | modules::codex_local_access::tests::request_diagnostics_tests::connection_recovery_ |
| 8 | modules::codex_local_access::tests::request_diagnostics_tests::request_diagnostics_ |
| 9 | modules::codex_native_api::connection_error::tests:: |
| 10 | modules::codex_native_api::request_upload::tests:: |
| 11 | modules::codex_native_api::tests::request_upload_http_tests:: |
| 12 | modules::codex_native_api::tests::request_upload_nack_tests:: |
| 13 | modules::codex_native_api::bootstrap::tests:: |
| 14 | modules::codex_native_api::stream_recovery::tests:: |
| 15 | modules::codex_native_api::stream_recovery_http_tests:: |
| 16 | modules::codex_native_api::tls_recovery_http_tests:: |
| 17 | modules::codex_native_api::retry::cooldown_tests:: |

这些是合成/环回定向组，不是全仓测试。不使用 --ignored，不运行 live acceptance、生产账号或 UI。该 17 组为 196 项；另有以下实际 CLI 隔离联测 2 项，合计 198 个不重复测试。发布构建和 WebView 证据仅属于原版本，不由本轮库测试替代。

## 实际 CLI 的两项隔离联测

在 17 组完成后串行运行 modules::codex_native_api::stream_recovery_cli_tests::。这两项通过真实 Codex CLI 进程连接合成环回网关与上游，分别验证关闭客户端重试后一次网关恢复的完成、网络预算耗尽的终止；不访问真实账号、远程推理、生产插件或业务项目。

维护者应先读取该模块的受控 opt-in 和隔离入口，使用明确的 CLI 绝对路径及 SHA256，设置模块要求的专用 CLI/fixture 数据路径；不要只在日常 shell 中开启全局 live opt-in。运行时使用空白 CODEX_HOME、独立 profile/data/temp、合成 API key 和模型、环回 base URL；屏蔽项目指令、插件和真实凭据。无合适 CLI 时明确记为未执行，不能以普通单元测试替代。

本轮 CLI SHA256 为 2A1EC3F1DD463FD30224BE4C0C67D3FE83D3D863A3D7539CCAD366952436D2AA，同一 Build 8 测试 EXE，2 passed / 0 failed / 0 ignored，20.68 秒。源码稳定和脱敏输出见 [CLI 结果](cli-results.json)。首次本机路径拼写错误由启动器提前拒绝，纠正后未改变测试语义。这里只给复现契约，不发布未验收的通用自动启动脚本。

## 记录与验收

每步记录准确源码指纹、测试 EXE SHA256、filter、参数、开始/结束时间、完整 stdout/stderr、真实 child exitCode、实际 passed/failed/ignored、前后源码是否稳定。崩溃可能没有汇总，不能将其写为“0 失败”；源码变化的回执不能接纳，即使 stdout 显示通过。

一组失败即停止。保留首次失败和后续修订原因，不通过加栈、删用例、延长预算或反复重跑直到绿来掩盖问题。统计覆盖时按完整测试名去重，同一测试多次运行不能累计为新覆盖。

原始证据可能含维护者路径和工具输出，应仅留本机；公开前提供脱敏摘要、源码/产物身份和完整失败沿革，不上传 profile、cache、数据库或真实日志。定向通过只证明该源码、产物、机器和筛选；推送后另核对新 head CI 实际 checkout 的 base/head 或 merge-ref SHA。生产安装、真实账号恢复和上游推理须单独验收。
