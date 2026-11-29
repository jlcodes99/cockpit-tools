# 未发送连接恢复：实现与验证报告

最新测试夹具修订与新源码身份见 [CodeQL 补充](CODEQL-FOLLOWUP.md)：下文完整 198 项结果属于 Build 8；随后仅修改测试 URL，Build 9 重编及受影响 5 项通过，生产逻辑不变。


状态截点：2026-11-29。Build 8 的 17 组最终定向测试共 196 项全部通过；同一产物的实际 CLI 隔离联测另 2 项通过（20.68 秒），合计 198 个不重复测试。固定旧/新各 3 次上传对照全部通过；源码溯源确认 3353 个文件与 Build 8 相符。此前所有失败和无效回执保留，上传偶发超时的确切原因仍未知。独立最终源码审查未发现确定 P1/P2；本文已作为本次 PR 的公开验证报告提交；PR 文件/blob 回读已完成，新 head 的 CI 状态以 GitHub 当前检查为准。本轮没有 Release 或安装。

## 1. 来源与分支关系

本轮延续 [PR #3361](https://github.com/jlcodes99/cockpit-tools/pull/3361)，原准确 head 为 8291d86aad242dd8eff3f1bd9c4bdf453bdfd882，原功能提交为 b84475620c0a89497fba4591a029fa00e8f0ce24。

2026-11-29 15:17 +08 刷新时 PR 为 OPEN、非 draft、未合并、mergeable/clean；head 仍为原提交，main 仍为 0bf3578b4c708a5dbeb4043cd613fc51d19164a0；领先 5 个提交、落后 9 个提交，共同祖先为 a243d9415da9a45a61dc9f98451c615bfad4ffcd。上游新增差异未触及本轮修改文件，普通追加同一 PR 仍适用；clean 和旧 11 success/1 neutral 不是本轮 CI 通过证明。

原 head 相比实编 ce26ba83dc6f90f1864f25b9cd7d678c61dbfd3f 仅增加/修改验证文档，不改变生产代码。此次普通追加到同一 PR，保留原 5 提交，不重写历史。

检查时正式最新 release 为 [v1.5.3](https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.3)。v1.5.4 tag 指向 a34b0a9cd09c3d048dcc99756203eb00854040fe，实际早于 v1.5.3 的 64fa4518780f4dad618ae13235ff371816004528；不能仅按版本数字推断发布顺序。以上为 2026-11-29 检查快照；版本信息仅用于说明当时的基线。

## 2. 两个不同阶段的问题

### 2.1 已有控制事件后流恢复

原修复针对 response.created 等控制事件已到、尚无业务输出时的 TLS/HTTP 读流错误。bootstrap 首事件窗口已结束，客户端 request/stream retries 为 0/0，因此在网关内提供同账号、原请求字节、单请求最多一次恢复。

原安全边界继续保留：

- 仅允许明确支持的客户端 function/custom/namespace 工具。
- 文本、推理、工具事件、partial 或未知帧、hosted/未知工具、opaque continuation、非原生适配路径不获得此恢复权限。
- native namespace 转换前 RawProof 防止转换隐藏业务事件或不完整帧。
- 额外发送不重入通用重试循环；网络、过载、总预算、取消、真实额度和身份限制继续有效。
- 这不是断点续传，仍可能重复计算或计费。

### 2.2 本轮首发送前连接失败

连接失败证明 HTTP 业务请求未发送时，旧逻辑会回滚 dispatch_count 和 attempt 记录，但该失败仍消耗通用网络恢复 4 次上限。因此快速失败可在总时限用尽前终止。

本轮目标是把“严格确认未发送”的连接恢复单独计数并保留有限时间，而不是放开所有错误重试。旧流恢复不能被说成覆盖了这个阶段；本轮也不扩大业务输出后的重放权限。

## 3. 真实历史证据与因果限制

### 3.1 原 PR 的脱敏观察

| 样本 | 已记录事实 | 不能推出 |
| --- | --- | --- |
| 442 条记录 | 371 成功、67 取消、3 读流 502、1 恢复耗尽 504 | 全部网络故障同因 |
| 一次 typed TLS/stream_read | 49.532 秒失败；首响 19.258 秒；1 attempt；HTTP/2 | 本地 timeout 配置错误 |
| 同类请求体 | 约 0.14MB、11.09MB、101.76MB；邻近同体积成功 | 固定图片体积阈值 |
| 主任务及 3 子任务关联 212 条 | 198 成功、12 取消、2 读流失败；生命周期峰值 5 并发 | 并发上限或无线故障的唯一因果 |

故障早于 1.5.3 发布出现；缺少历史完整 SSE 与能力声明，不能断定每条历史请求都满足原恢复准入。200M/10 秒是处理时间讨论的容量举例，不是这里的实测。

### 3.2 本轮连接失败观察

历史拒绝路径有 4 条约 20.774–21.344 秒的 network_recovery_exhausted 记录，但未保存 thread/session、逐次 typed 连接原因和完整次数详情。它们只能作为时间候选，不能全部归给一个目标，也不能混淆“4 条请求记录”和“一条请求 4 次失败”。

拒绝记录 timestamp 为上下文开始时间。latency 来自更早创建的单调时钟 tracker，因此相加仅近似终止时间。约 21 秒不意味着 20 秒配置；源码已有 max(120 秒, open_timeout) 的恢复时间和更早可触发的次数限制。

原修复 EXE 已安装，后续摘要仍一致，不能认定修复被更新覆盖。代理、无线、路径与上游的具体历史责任仍未锁定。

新诊断只改善未来记录，不能补造过去缺失的关联或逐次错误；新受控测试只证明恢复策略，不替代历史网络根因证据。

## 4. 本轮行为契约（Build 8 定向验收通过）

| 条件 | 最终实现与已验证边界 |
| --- | --- |
| 准入 | typed is_connect=true、is_builder=false，另须 timeout 或明确临时 IO 类型；拒绝证书/TLS、proxy 407 及未知错误的扩展准入。未发送回滚成功且无既往已发送 attempt |
| 流恢复 latch | typed 首次连接失败、rollback 成功、dispatch_count=0 且 earlier_attempt_accounts 为空时才归还；builder、重复 rollback 和已有发送历史不重置 |
| 次数 | 已落盘：连接阶段独立有界，上限 32 次 |
| 时限 | 共享既有 request/network deadline，切路由与刷新不能重置 |
| 退避 | 500ms、1s、2s、4s、随后至多 5s，受剩余预算及取消限制 |
| 备用 | 优先合法备用，不跳过权限、额度、身份或 permit 检查 |
| 无备用 | 同 owner transport 刷新，force_refresh=false，不刷新凭据 |
| 并发许可 | 失败回滚后退避前释放；恢复发送前重新获取 |
| 发送不确定/已有发送 | 继续原 4 次保护和原重放规则，不进入新增预算 |
| 输出已开始 | 不把它转成“未发送连接失败” |

上述边界已由 Build 8 连接 HTTP、预算、生命周期、存储和默认栈回归验证。恢复 helper 和 cooldown inner 装箱保留调用顺序；Build 7 的两条栈崩溃路径及随后修正完整保留在第 6 节，最终完整 cooldown 组已通过。

## 5. 诊断与持久化契约（Build 8 定向验收通过）

connection_recovery 与 inference attempts 分离。条目只包含序号、起止时间、耗时、typed 布尔/错误种类、可选 OS 整数码；最多 32 项，同时保存 total/dropped 和停止原因。

零发送结束和取消要求：

- dispatch_count、inference attempts、token、cost 和账号用量不增加。
- 不向账号健康或额度反馈未发送请求结果。
- 最小 detail 只投影允许的关联和连接字段，丢弃 payload、headers、URL、错误原文和账号身份。
- 拒绝行和最小诊断同事务；内部 companion 不从侧车 JSON 接受，也不作为普通用量字段导出。
- 采用既有有界队列与显式失败，不为每次失败新增无限持久化任务。
- 沿用清理 epoch、时间界线、保留期和查询权限；clear 后不能由迟到事件复活。
- 旧列缺失与损坏内容应区分；新 nullable 列兼容旧库。
- 连接恢复的停止原因独立于后续业务结果，避免连接已恢复却被后续业务错误覆盖。

Build 7 的连接存储 8 项、原诊断 11 项已通过，覆盖投影、零费用/汇总、共享 thread 调用方隔离、旧 schema、坏 JSON、stale epoch、事务回滚、终态合并及两项队列 companion 字节核算/越界测试。最终 Build 8 已分别重跑连接存储 8/8、原诊断 11/11，未沿用中间产物结果。

## 6. 已实测 red：旧生产逻辑无法跨过第 4 次连接失败

### 6.1 基线身份

基线 HEAD：8291d86aad242dd8eff3f1bd9c4bdf453bdfd882。

只增加：

- src-tauri/src/modules/codex_native_api/connect_recovery_http_tests.rs
- mod.rs 中相应测试模块注册

生产恢复逻辑未修改。冻结测试源码 SHA256：

    E0C99E97319F81E2145B4BDD41CEA4BF424975CB7CB3BAF06AF36177968D6D67

准确测试产物 SHA256：

    42C45758CE12B44F7C363339DA77588AE8AE3D22FFC7F30A6B83EBA4B7695FEB

产物长度 228,446,720 字节。Build 返回 0、耗时 15m00s；Build 和 Run 的前后源码指纹均稳定且相互一致。运行副本 hash 与 Build 回执一致。

### 6.2 真实夹具

绑定一个环回 TCP socket 但不 listen，从而保持端口所有权并产生真实连接拒绝。预检同一端点，要求 reqwest is_connect 且非 is_builder。5 个合成路由共用该端点；第 4 次 transport 失效回调后等待 50ms 才启用服务。

测试名：

    modules::codex_native_api::connect_recovery_http_tests::unsent_connect_failures_recover_after_four_failures_without_client_replay

目标是同一个客户端请求等到恢复并返回 200，而不是让客户端重新发起。

### 6.3 结果

| 观察 | 实测 |
| --- | --- |
| 结果 | 0 passed / 1 failed / 0 ignored |
| 测试耗时 | 10.44 秒 |
| 退出码 | 101 |
| 预期状态 | 200 |
| 实际状态 | 504 |
| code | network_recovery_exhausted |
| last_error_code | upstream_unavailable |
| retryable | false |
| transport_failures | 4 |

失败点准确为 HTTP 状态断言，而非编译、端口或类型预检。计数器观察的是 transport invalidation 回调，不声称抓取了每个 TCP 包。

### 6.4 收尾与证明边界

冻结源码在状态断言前执行并返回了网关 shutdown，随后 abort/await 上游夹具。实际失败点位于这些操作之后。该运行的准确测试进程已退出；隔离 data 目录为空。没有另一个独立“所有端口已释放”回执，不扩大为全局无后台。

red 在状态断言即失败，后续客户端次数/上游 POST 次数/许可断言没有完成。不能引用这些未执行的断言作为 red 已验证结果；它们须在 green 实际通过。

本用例没有证明单 owner 回退、32 次耗尽、120 秒生产窗口、许可释放或持久化；这些是下一节独立验收项。

### 6.5 中间构建身份

下表已完成 Build 均 exitCode=0、sourceStable=true，但都不是已验收的最终产物。阶段编号把 test-only 基线计为 Build 1；摘要由完成回执读取。Build 8 的最终运行验收现已完成，见第 7 节；中间产物结果不转记为最终结果。

| 中间版本 | 源码指纹 SHA256 | 测试 EXE SHA256 | 字节数／编译时间 |
| --- | --- | --- | --- |
| 首轮实现 | 8AEEEC7B1AF0104C83217C753982E0F616D90502642626AF546B5D1B76016BA7 | 073B4ABB14C5FD6B36C30082316066D38C5A8989A7B02B8D98F2EE1ABA880C41 | 229,227,520／8m22s |
| 组合夹具时序修正 | 2BB7A70FFC63092FC99DA8FB0734E02E97028D8B29F4C778A9AB44C62BFF6626 | C9EB7474B3292A96263305433FC7BAA581646142A195FECBB747D2BDF4369CF0 | 229,232,128／2m55s |
| 新连接分支 boxed helper | 71362349E5CC2977FCA27CAED96288300DD213EA053A8A4E4C4F2E2E7DAD8F5E | 382F9C9D6C6937CE2916A9613DFF25E4627D907B78769948917B36831FBDFFE0 | 229,286,912／3m21s |
| Build 5 后续布局候选 | CF2D9944C01179DE193AD4188A17598A12651B5FCADD564F61E804D8B552E7AF | 5CF7A5B5623718AB1C234571BCD266925549C6DE677CAD0963F94F5A3F72E586 | 229,291,520／4m20s |
| Build 6 仅测试探针 | 92E4E3F07AF12A7C5EE519FBBC456DE5B53038B69DDC127FB69146C3A19AD345 | 927D75E0F50C02A34348A37FE7E6AE9CA62227AB7BA5D0E3E291E5E7AA214180 | 229,290,496／4m16s |
| Build 7 cooldown inner 装箱 | 3C97FC59334D91CCEE9ABC91634544727D0C5279FF0E01DEB237317B31E116D6 | D7D4A2D0316685D84E2B23E6472B3FEFD5024F26547E456142E4CC00725E468A | 229,288,448／3m06s |

Build 8：源码指纹 9CD372888E44469B35642E32B17A318398E8A1C9D4F079FBDA5A865341F7D216；测试 EXE 532ED167FAB78A398B6D848AB13145CEBB425F1A12911CC5A119DE03C1D058D2，229,306,368 字节；完成回执 exitCode=0、sourceStable=true。

### 6.6 中间失败与后续结果

首轮 HTTP 为 8 passed / 1 failed / 0 ignored（49.38 秒）。唯一失败组合夹具在 80ms 断流，早于 bootstrap 250ms 的控制元数据发布窗口，没有进入它要验证的既有流恢复路径。仅将测试等待调整为 `MAX_HOLD + 150ms` 并增加 control-only 断言，没有在这一步改生产逻辑。第二轮 HTTP 9/9 通过（50.13 秒）；首轮失败仍保留，不将其改写为首次全绿。

第二轮 connection-error 模块为 7 通过、1 失败（2.79 秒）：关闭代理用例预期 503、实际 504 `upstream_connect_timeout`。准确旧产物同例也 0 通过、1 失败（2.25 秒），说明该即时状态码假设并非本轮独有。拆分真实 typed 错误分类与完整网关有界恢复后，Build 7 的 connection-error 8/8、连接 HTTP 10/10 通过，原失败保留。

第二轮 cooldown 模块的首个测试发生默认线程栈溢出，进程 exit=-1073741571；没有完整测试汇总。旧产物首次对照 stdout 为 1/1 通过（0.83 秒），但源码检查 `sourceStable=false`，wrapper 明确拒绝该回执，不能用于正式对照。冻结源码后的相同旧产物再次运行 1/1 通过（0.26 秒），回执稳定有效。

新增连接分支随后移入同步函数，直接返回 `Box::pin(async move { ... })`，以缩小主 retry future。第三轮布局测试 1/1 通过：send_inner=10,784B、send_bounded=408B、helper=8B。**第三轮 cooldown 模块及准确单例仍分别栈溢出，均 exit=-1073741571、源码稳定；boxed helper 尚未修复崩溃。** 没有增大线程栈或超时；布局通过不能替代默认栈真实回归。

Build 5（CF2D）完成，execution 布局 1/1，原准确 cooldown 单例仍栈溢出。Build 6 仅测试探针记录首次 upstream handler 成功、第二次故障后进入 host cooldown，再次 preferred 路由后在下一次 handler 之前崩溃；这不能唯一定位具体栈帧。探针随后撤回。两次运行均 sourceStable=true、exit=-1073741571。

Build 7（源码 3C97FC59334D91CCEE9ABC91634544727D0C5279FF0E01DEB237317B31E116D6，测试 EXE D7D4A2D0316685D84E2B23E6472B3FEFD5024F26547E456142E4CC00725E468A）将 cooldown_round 改为同步返回 boxed inner future；inner 业务逻辑不变。原准确 cooldown 单例 1/1 通过（0.26 秒），retry 布局 2/2、execution 布局 1/1；cooldown wrapper=8B、inner=3,128B。

**完整 cooldown 组共 7 项，前 4 项通过，第 5 项 parity22_runtime_compact_cooldown_matches_default_go_conductor 栈溢出，exit=-1073741571，无完整模块汇总。** 旧准确产物同一 compact 单例 1/1 通过（0.60 秒，sourceStable=true）。原单例的进展不能证明整个默认栈问题已经解决。

同一稳定产物通过连接 HTTP 10、network 11、typed metadata 4、lifecycle 33、连接存储 8、原诊断 11、connection-error 8、upload 单元 5/NACK 4、bootstrap 42、stream 单元 5/HTTP 20、TLS 14、实际 CLI 合成联测 2。CLI 两项耗时 27.60 秒，验证恢复和终止路径，不涉及真实账号或远程业务推理。

同一产物 upload HTTP 为 9 passed / 1 failed / 0 ignored（21.09 秒）：未修改的既有 24MiB upload_http_real_gateway_uses_progress_before_first_response 预期 200，实际 504 upstream_connect_timeout。原历史同例失败和本轮失败均保留，根因未知。随后按事先固定的旧/新各 3 次交替 A/B 计划完成六次对照，均通过，期间不并行其他测试或编译；基线为 6.42、6.25、6.10 秒，新产物为 6.22、5.71、6.55 秒。夹具未变。这些通过不能解释此前超时或删除原失败，也不能先验归因为环境抖动。

Build 8 已完成，exitCode=0、sourceStable=true；源码指纹 9CD372888E44469B35642E32B17A318398E8A1C9D4F079FBDA5A865341F7D216，测试 EXE SHA256 532ED167FAB78A398B6D848AB13145CEBB425F1A12911CC5A119DE03C1D058D2，229,306,368 字节。新增 DiagnosticContext.connection_recovery 改为 Option<Box<ConnectionRecoveryDiagnostic>>，使正常 tracker/report 不再内联携带整块冷诊断状态。两个持久化投影以 map(|recovery| *recovery) 移出原值，持久化 detail 仍为原 Option<ConnectionRecoveryDiagnostic>。

独立静态核对未见 typed-only、32 条上限、rollback/latch 守卫、终态优先级或 JSON 外形变化；新增测试覆盖实际字段指针宽度、JSON value 等价、往返和旧字段缺省。同一产物默认栈完整 cooldown 组 7 passed / 0 failed / 0 ignored，5.20 秒，来源及测试前后源码指纹一致；此前原单例与 compact parity 两条崩溃路径均在该完整组中通过。未增大默认线程栈或放宽超时。其后同一源码与产物已完成全部 17 组回归、2 项 CLI 和固定六次上传 A/B；结果见最终矩阵。完整 cooldown 在最终批次再次 7/7 通过（5.14 秒）。这些重复运行不重复计算覆盖。

## 7. Build 7 回归矩阵与未解项

以下均来自源码 3C97FC59…、EXE D7D4A2D0… 的稳定回执，不是 Build 8 的结果，也不是全仓测试。

| 验收目标 | Build 7 结果 |
| --- | --- |
| 连接 HTTP | 10/10，52.61 秒 |
| retry / execution 布局 | 2/2、1/1 |
| 恢复预算 / typed metadata | 11/11、4/4 |
| 生命周期 | 33/33 |
| 存储与查询 | 连接专项 8/8、原诊断 11/11；含新增队列两项 |
| 关闭代理 typed 分类 | connection-error 8/8；原失败保留 |
| 上传单元 / H2 NACK | 5/5、4/4 |
| 上传 HTTP | 9/10；旧 24MiB 用例失败，根因未知；固定六次 A/B 后续全部通过 |
| 原流恢复 | bootstrap 42/42、stream 单元 5/5、HTTP 20/20、TLS 14/14 |
| 实际 CLI + 合成网关/上游 | 2/2，27.60 秒；非真实账号推理 |
| 默认栈 cooldown | 原单例 1/1；全组前 4 通过后 compact parity 栈溢出；旧产物该单例 1/1 |
| Build 8 | 稳定构建；17 组 196 项、CLI 2 项及固定 A/B 均完成，详见下表 |

不把重复运行次数计为新测试覆盖。崩溃没有完整汇总，不能写作模块“0 失败”；构建、布局和单例通过不能替代完整默认栈回归。

### 7.1 最终 Build 8 矩阵与源码身份

以下 17 组按表中顺序串行执行，全部来自源码指纹 9CD372888E44469B35642E32B17A318398E8A1C9D4F079FBDA5A865341F7D216、测试 EXE SHA256 532ED167FAB78A398B6D848AB13145CEBB425F1A12911CC5A119DE03C1D058D2。每组 child exitCode=0、failed=0、ignored=0，源码前后稳定；该表不是全仓测试。

| 筛选 | 通过/总数 | 秒 |
| --- | --- | --- |
| 连接 HTTP / 边界 | 10/10 | 56.00 |
| retry 布局 | 2/2 | 0.00 |
| execution 布局 | 1/1 | 0.00 |
| 网络恢复预算 | 11/11 | 0.37 |
| 类型化诊断 / JSON 兼容 | 5/5 | 2.05 |
| 生命周期 | 33/33 | 0.06 |
| 连接诊断存储 | 8/8 | 0.04 |
| 既有诊断存储 | 11/11 | 0.15 |
| 连接错误映射 | 8/8 | 4.74 |
| 上传单元 | 5/5 | 0.52 |
| 上传 HTTP | 10/10 | 23.42 |
| H2 NACK | 4/4 | 0.68 |
| bootstrap | 42/42 | 130.77 |
| stream 单元 | 5/5 | 0.01 |
| stream HTTP | 20/20 | 22.15 |
| TLS HTTP | 14/14 | 7.76 |
| 默认栈 cooldown | 7/7 | 5.14 |
| 实际 CLI（完成上述 17 组后） | 2/2 | 20.68 |

17 组合计 196 个测试，加实际 CLI 2 个，按完整函数名去重为 **198 个通过、0 失败、0 忽略**。最终产物聚合包含 22 个稳定回执、208 次完成的测试执行；多出的执行来自单独 cooldown 及固定 A/B 当前产物重复，不能说成 208 项新增覆盖。旧 red、中间失败和源码不稳定回执按各自产物保留，不混入最终通过数，也未被删除。

CLI 使用准确验证的 codex.exe（SHA256 2A1EC3F1DD463FD30224BE4C0C67D3FE83D3D863A3D7539CCAD366952436D2AA）、合成 API key 与模型、隔离 CODEX_HOME/用户目录和环回网关，不读取真实账户。验证客户端关闭重试后的恢复完成及预算耗尽终止，不等于真实账号、原业务聊天或远程上游推理验收。首次启动命令有一次本机路径拼写错误，被启动器在运行 CLI 前拒绝；纠正后哈希与原核验 CLI 一致，未改源码或测试参数。

固定上传对照为旧基线与 Build 8 交替各 3 次，全部通过：旧 6.42/6.25/6.10 秒，新 6.22/5.71/6.55 秒。完整最终上传 HTTP 模块另 10/10 通过（23.42 秒）。Build 7 和原 PR 中的超时失败保留，确切成因仍未证明；六次对照不是充分的稳定性或性能基准。

源码溯源在添加本轮文档前完成，3353 个 tracked/non-ignored 文件的原始摘要与 Build 指纹完全相符，capture 前后稳定；归一化指纹为 B26F53AE72CED6DD4FB9070D2238D70C686DC9DB1D134D0E3E8CDBF02C92B736。此清单包含源码、构建输入与既有文档，不表示每个文件都参与编译。新增文档会改变整体指纹；提交时应按清单核验源码和构建文件 blob 未变，不能把后续未经测试的代码变更称为已覆盖。

独立最终审查未发现确定 P1/P2，核对了 typed 准入、回滚、先前发送历史、latch、许可、同 owner、诊断事务/清理/查询范围及公开证据结构；此静态结论不等于全仓运行或生产验收。

本轮公开证据： [逐项运行与失败沿革](runtime-results.json)、[源码身份](source-files.json)、[上传对照](upload-comparison.json)、[实际 CLI](cli-results.json)、[修订记录](REVISION-NOTES.md)、[复现说明](REPRODUCE.md)。这些相对链接以最终同目录交付为准。

## 8. 原 PR 验证记录的保留

原首次准确源码 145 个不重复定向测试为 144 通过、1 个原有 24MiB 上传用例失败。之后准确 base 与修复各 3 轮完整上传模块均 10/10 通过，范围 19.63–19.74 秒。首次失败原因未确证；其记录保留，不改写成全绿或官方故障已证。frontend guard 另 6 项通过。

原测试覆盖包括 HTTP 16、TLS 14（其中一函数 8 组合）、准入/布局 5、decoder 4、实际 CLI 2、bootstrap 42 及相关项。8MiB 合成 data URL 字节一致；3 并发上游 POST 次数 2/1/1、3 个 permit 归还，不是生产 5 并发/大型请求压测。

实际 CLI 0.171.0-alpha.13.2 连接本分支网关和合成上游：恢复为 1 客户端 POST/2 上游 POST、两个 created ID、正确答案及 turn.completed；预算耗尽为 1/1、turn.failed。合成模型 metadata fallback 提示保留。早期公共 async 栈压力和 CLI 压缩 wire 解码问题已修正，未扩大线程栈或超时。

原 CodeQL 测试夹具告警通过 16KiB 限制、三种精确合成标识、未知/歧义拒绝加固，生产流恢复代码不变，受影响 HTTP 20 项通过。原 head CI 检查快照为 11 success/1 neutral；不能推断本轮新代码已通过 CI，或私有告警已经关闭。

原 1.5.3 Release EXE 为 175,255,552 字节，SHA256 0468F8AA3EF52FD71AB22893C980F9B641E28B34FC437113E7E18443AA63894D；173 个前端文件、EXE+21 资源共 22 项验证。相同 EXE 的隔离 WebView 内外层通过，3 次稳定 DOM/2 秒、无致命或资源错误、正常退出；早期辅助统计失败与路径误判保留。隔离 stages 未出现 react_mounted，不虚构；前端引用 Google Fonts，不称零外网。

原构建后来已完成本人安装及基本启动验收。旧快照“未部署”仅适用于当时，不作为当前状态。本轮没有新的 Release、生产安装或真实账号恢复验收。

资料入口：

- [原诊断与实现报告](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/REPORT.md)
- [原复现](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/REPRODUCE.md)
- [原逐项结果](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/runtime-results.json)
- [原 CLI 结果](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/cli-results.json)
- [原上传对照](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/upload-comparison.json)
- [原加固说明](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/FOLLOWUP.md)
- [原加固结果](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/followup-results.json)
- [原当前源码清单](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/source-files-current.json)
- [原发布结果](https://github.com/jlcodes99/cockpit-tools/blob/8291d86aad242dd8eff3f1bd9c4bdf453bdfd882/docs/verification/bounded-stream-recovery/release-results.json)

## 9. 隔离复现

源码与测试需处于独立 checkout。使用合成测试目录、独立 user profile/AppData/temp、清理后的子进程环境、明确 Rust/MSVC/SDK 和锁定离线依赖；不读取生产配置/凭据或继承代理/live opt-in。

最低构建入口：

    cargo test --locked --offline -p cockpit-tools --lib --no-run --message-format=json

新增 HTTP 回归：

    cargo test --locked --offline -p cockpit-tools --lib modules::codex_native_api::connect_recovery_http_tests:: -- --test-threads=1

严格 red/green 对照须使用同一冻结测试语义、准确基线和修复源码身份。若夹具必须加固，分别保留旧源码及原因，不把修改过的用例伪称逐字相同。

Build 和 Run 前后均计算 tracked+untracked 非 ignored 源码指纹，稳定后核对准确库测试 EXE hash；一次只启动一个同 target 编译。运行时所有合成 HTTP 都在环回；环境隔离不是 OS 网络沙箱。

普通库测试不启用生产 UI 嵌入路径，无 dist 不代表构建了完整发布软件。不能安装这个测试产物。准确最终筛选与隔离前提见 [复现说明](REPRODUCE.md)，逐项结果见 [运行结果](runtime-results.json)。本轮未执行全仓、Go、Release 或实际 WebView 验收。

## 10. 最终交付检查表

- 已完成：Build 8 稳定构建，17 组 196 项和实际 CLI 2 项全部通过；源码及测试产物身份已绑定。
- 已完成：固定六次上传 A/B 全部通过；保留首次失败、栈崩溃、无效基线回执及原因未知的上传超时。
- 已完成：源码溯源 3353 文件与 Build 一致；最终规范化 manifest 供提交前后 blob 核对。独立最终源代码审查未发现确定 P1/P2。
- 已完成：公共文件完整性与隐私终检、同一 PR 普通追加、线上正文/文件/blob 回读；新 head CI 不以旧 head checks 代替，需以 GitHub 当前实际 checkout SHA 的状态为准。
- 未执行：本轮 Release、WebView、安装、服务停启或真实业务续发。本轮没有可安装产物，不能使用库测试 EXE 替换应用。

内部诊断为按会话及调用方查询保留必要关联，不能声称内部“没有任何标识”。公开交付仅包含源码、合成测试和脱敏量化，不包含真实账号、凭据、用户会话/请求标识、业务内容、数据库、媒体、绝对本机路径、进程标识或原始生产日志。不能宣称永久修复任意代理、无线或上游故障，也不能突破真实额度或速率限制。
