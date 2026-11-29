# 本轮修订与中间回执

最新测试夹具修订与新源码身份见 [CodeQL 补充](CODEQL-FOLLOWUP.md)：下文完整 198 项结果属于 Build 8；随后仅修改测试 URL，Build 9 重编及受影响 5 项通过，生产逻辑不变。


状态截点：2026-11-29。Build 8 的 17 组最终定向测试共 196 项全部通过；同一产物的实际 CLI 隔离联测另 2 项通过（20.68 秒），合计 198 个不重复测试。固定旧/新各 3 次上传对照全部通过；源码溯源确认 3353 个文件与 Build 8 相符。此前所有失败和无效回执保留，上传偶发超时的确切原因仍未知。独立最终源码审查未发现确定 P1/P2；本文已作为本次 PR 的公开修订记录提交；PR 文件/blob 回读已完成，新 head CI 以 GitHub 当前检查为准。本轮没有 Release 或安装。 所有服务测试使用合成身份及环回端点；实际 CLI 也未执行真实账号推理。

## 1. 组合恢复夹具：首次失败保留

首次 HTTP 筛选为 8 通过、1 失败（49.38 秒）。组合场景连接恢复后只等待 80ms 就切断上游，早于 bootstrap 最多 250ms 发布控制元数据的窗口，未进入目标流恢复阶段。

仅将测试断连等待改为 MAX_HOLD + 150ms，并断言 control-only 元数据、恢复完成及两次请求体一致；该步未改生产恢复逻辑。第二轮稳定产物 HTTP 9/9 通过（50.13 秒），不改写为首次全绿。

## 2. 关闭本地代理：旧产物同例失败

既有 connection-error 筛选 7 通过、1 失败（2.79 秒）：关闭代理用例预期 503，实际 504 upstream_connect_timeout。准确旧产物同例也为 0 通过、1 失败（2.25 秒），不能将该即时状态码假设失败说成本轮独有回归。

测试随后拆为两层：真实 reqwest typed 连接错误分类；完整网关的关闭代理有界恢复、零 inference attempt/业务 POST、不强制刷新凭据、许可释放和停止原因。Build 7 修订后的 connection-error 8/8、连接 HTTP 10/10 通过；原失败保留。

## 3. cooldown 默认栈：保留两阶段失败，Build 8 完整组通过

第二轮稳定产物在 cooldown 模块首个测试栈溢出。旧产物首次对照 stdout 虽为 1/1（0.83 秒），但同时源码变动使 sourceStable=false，wrapper 返回 1 并拒绝验收。随后冻结源码重跑旧产物，准确同例有效 1/1 通过（0.26 秒）。两个对照都保留，只有后者可作为正式基线。

新增未发送连接分支已抽成同步函数直接返回 Box::pin(async move { ... })，主 retry future 不再内嵌该分支的路由准备状态。静态核对保留 typed 准入、预算、许可释放、退避、official fallback、合法候选切换、仅候选耗尽才同 owner 更新、错误传播和成功后计数复位。

第三轮 Build 成功且源码稳定，布局测试 1/1：send_inner=10,784B、send_bounded=408B、helper=8B。**之后 cooldown 模块与准确单例仍分别栈溢出，均 exit=-1073741571、源码稳定。该 boxed helper 未修复崩溃。** 未增大 RUST_MIN_STACK、运行时线程栈或超时；布局阈值不能证明真实调用链安全。后续 Build 5 的 CF2D 候选 execution 布局 1/1，但原准确 cooldown 单例仍崩溃；Build 6 仅测试探针也崩溃，随后已撤回探针，轨迹不能唯一定位栈帧。

Build 7（源码 3C97FC59334D91CCEE9ABC91634544727D0C5279FF0E01DEB237317B31E116D6，测试 EXE D7D4A2D0316685D84E2B23E6472B3FEFD5024F26547E456142E4CC00725E468A）将 cooldown_round 改为同步返回 boxed inner future；inner 业务逻辑不变。原准确 cooldown 单例 1/1 通过（0.26 秒），retry 布局 2/2、execution 布局 1/1；cooldown wrapper=8B、inner=3,128B。

**完整 cooldown 组共 7 项，前 4 项通过，第 5 项 parity22_runtime_compact_cooldown_matches_default_go_conductor 栈溢出，exit=-1073741571，无完整模块汇总。** 旧准确产物同一 compact 单例 1/1 通过（0.60 秒，sourceStable=true）。原单例的进展不能证明整个默认栈问题已经解决。

同一稳定产物通过连接 HTTP 10、network 11、typed metadata 4、lifecycle 33、连接存储 8、原诊断 11、connection-error 8、upload 单元 5/NACK 4、bootstrap 42、stream 单元 5/HTTP 20、TLS 14、实际 CLI 合成联测 2。CLI 两项耗时 27.60 秒，验证恢复和终止路径，不涉及真实账号或远程业务推理。

同一产物 upload HTTP 为 9 passed / 1 failed / 0 ignored（21.09 秒）：未修改的既有 24MiB upload_http_real_gateway_uses_progress_before_first_response 预期 200，实际 504 upstream_connect_timeout。原历史同例失败和本轮失败均保留，根因未知。随后按事先固定的旧/新各 3 次交替 A/B 计划完成六次对照，均通过，期间不并行其他测试或编译；基线为 6.42、6.25、6.10 秒，新产物为 6.22、5.71、6.55 秒。夹具未变。这些通过不能解释此前超时或删除原失败，也不能先验归因为环境抖动。

Build 8 已完成，exitCode=0、sourceStable=true；源码指纹 9CD372888E44469B35642E32B17A318398E8A1C9D4F079FBDA5A865341F7D216，测试 EXE SHA256 532ED167FAB78A398B6D848AB13145CEBB425F1A12911CC5A119DE03C1D058D2，229,306,368 字节。新增 DiagnosticContext.connection_recovery 改为 Option<Box<ConnectionRecoveryDiagnostic>>，使正常 tracker/report 不再内联携带整块冷诊断状态。两个持久化投影以 map(|recovery| *recovery) 移出原值，持久化 detail 仍为原 Option<ConnectionRecoveryDiagnostic>。

独立静态核对未见 typed-only、32 条上限、rollback/latch 守卫、终态优先级或 JSON 外形变化；新增测试覆盖实际字段指针宽度、JSON value 等价、往返和旧字段缺省。同一产物默认栈完整 cooldown 组 7 passed / 0 failed / 0 ignored，5.20 秒，来源及测试前后源码指纹一致；此前原单例与 compact parity 两条崩溃路径均在该完整组中通过。未增大默认线程栈或放宽超时。其后同一源码与产物已完成全部 17 组回归、2 项 CLI 和固定六次上传 A/B；结果见最终矩阵。完整 cooldown 在最终批次再次 7/7 通过（5.14 秒）。这些重复运行不重复计算覆盖。

## 4. 队列诊断补充

新增两项边界测试：内部 companion 不出现在公共事件 JSON，但计入队列编码字节；事件单独低于上限而附加 companion 超限时整体拒绝。Build 7 的连接存储 8/8 已包含并通过这两项，原诊断 11/11 也通过；最终 Build 8 已分别复验 8/8、11/11。

## 5. 中间运行登记

下表列出本次独立读取的已完成回执。运行标识仅用于合成验收证据，不含生产会话、账号、进程或请求标识。完整源码和 EXE 摘要见 REPORT；重复运行不重复计算覆盖。

| 运行标识 | 产物/筛选 | 结果 |
| --- | --- | --- |
| 20261129-141200-build-f7dc493b | 原 head 加 test-only 基线 | Build 0、stable；15m00s；EXE 42C45758… |
| 20261129-143006-run-2d9b651f | 旧行为 red | 0 通过/1 失败，10.44 秒；预期 200、实际恢复耗尽 504 |
| 20261129-144205-build-a26b2170 | 首轮新实现 | Build 0、stable；8m22s；EXE 073B4ABB… |
| 20261129-145056-run-1d3e7ce1 | 首轮连接 HTTP | 8/1/0，49.38 秒；组合夹具时序失败 |
| 20261129-145209-run-99dcbf8e | 首轮 lifecycle | 33/0/0 |
| 20261129-145309-run-254f6ae9 | 首轮连接存储 | 6/0/0 |
| 20261129-145438-build-99ed9017 | 组合夹具修正 | Build 0、stable；2m55s；EXE C9EB7474… |
| 20261129-145748-run-07333564 | 连接 HTTP | 9/0/0，50.13 秒 |
| 20261129-145842-run-3720c351 | network recovery | 11/0/0 |
| 20261129-145907-run-add76170 | typed metadata | 4/0/0 |
| 20261129-145914-run-2f942490 | lifecycle | 33/0/0 |
| 20261129-145918-run-db9cc03e | 连接存储 | 6/0/0 |
| 20261129-145922-run-3af0a31c | 原 request diagnostics | 11/0/0 |
| 20261129-145926-run-897edbba | connection error | 7/1/0；代理用例 504≠503 |
| 20261129-150005-run-39ef8d05 | upload 单元 | 5/0/0 |
| 20261129-150026-run-30909623 | upload HTTP | 10/0/0 |
| 20261129-150050-run-f53fc156 | upload H2 NACK | 4/0/0 |
| 20261129-150114-run-7dfdee3f | bootstrap | 42/0/0 |
| 20261129-150150-run-74c64b64 | 旧产物代理单例 | 0/1/0，2.25 秒；同样 504≠503 |
| 20261129-150331-run-3a80881a | stream 单元 | 5/0/0 |
| 20261129-150336-run-bcc5ee9f | stream HTTP | 20/0/0 |
| 20261129-150403-run-7d5c329d | TLS HTTP | 14/0/0 |
| 20261129-150415-run-1fcafffd | cooldown 模块 | 默认栈崩溃；无完整汇总；exit=-1073741571 |
| 20261129-150448-run-296df6fe | 旧产物 cooldown 单例首次对照 | stdout 1/0/0；sourceStable=false，回执无效 |
| 20261129-150809-build-a6b6a329 | boxed helper | Build 0、stable；3m21s；EXE 382F9C9D… |
| 20261129-150829-run-86227e1d | 旧产物 cooldown 有效复跑 | 1/0/0，0.26 秒；stable |
| 20261129-151145-run-9e463c5d | helper 布局 | 1/0/0；10,784/408/8 字节 |
| 20261129-151151-run-be2eb87d | helper 后 cooldown 模块 | 再次栈崩溃；stable；exit=-1073741571 |
| 20261129-151227-run-d9c99434 | helper 后准确 cooldown 单例 | 再次栈崩溃；stable；exit=-1073741571 |
| 20261129-151513-build-1fd7d3fc | Build 5 CF2D 布局候选 | Build 0、stable；EXE 5CF7A5B5… |
| 20261129-152028-run-33174d3c | CF2D 原准确 cooldown | 默认栈崩溃；stable；exit=-1073741571 |
| 20261129-152039-run-b8018fd1 | CF2D execution 布局 | 1/0/0，0.00 秒 |
| 20261129-152228-build-f4972276 | Build 6 测试探针 | Build 0、stable；EXE 927D75E0… |
| 20261129-152651-run-b9d6bbc7 | 探针原准确 cooldown | 默认栈崩溃；stable；exit=-1073741571 |
| 20261129-153218-build-6b93aafd | Build 7 cooldown inner 装箱 | Build 0、stable；EXE D7D4A2D0… |
| 20261129-153537-run-7e27e8fc | Build 7 原准确 cooldown | 1/0/0，0.26 秒 |
| 20261129-153558-run-9060700b | Build 7 连接 HTTP | 10/0/0，52.61 秒 |
| 20261129-153656-run-d33580c0 | Build 7 retry 布局 | 2/0/0，0.00 秒 |
| 20261129-153702-run-39187806 | Build 7 execution 布局 | 1/0/0，0.00 秒 |
| 20261129-153708-run-73acb4d2 | Build 7 network | 11/0/0，0.35 秒 |
| 20261129-153714-run-9dfc6667 | Build 7 typed metadata | 4/0/0，2.01 秒 |
| 20261129-153722-run-e7142a3e | Build 7 lifecycle | 33/0/0，0.05 秒 |
| 20261129-153727-run-75402888 | Build 7 连接存储 | 8/0/0，0.05 秒 |
| 20261129-153733-run-9b27056c | Build 7 原诊断 | 11/0/0，0.17 秒 |
| 20261129-153738-run-a48b054f | Build 7 connection-error | 8/0/0，4.80 秒 |
| 20261129-153749-run-a4b2119b | Build 7 upload 单元 | 5/0/0，0.52 秒 |
| 20261129-153813-run-56723961 | Build 7 upload HTTP | 9/1/0，21.09 秒；既有 24MiB 上传 504≠200，根因未知 |
| 20261129-153857-cli-ead814bb | Build 7 实际 CLI 合成联测 | 2/0/0，27.60 秒 |
| 20261129-153944-run-ace62d24 | Build 7 upload NACK | 4/0/0，0.68 秒 |
| 20261129-153950-run-bf9a6514 | Build 7 bootstrap | 42/0/0，100.57 秒 |
| 20261129-154135-run-6ca01dc8 | Build 7 stream 单元 | 5/0/0，0.01 秒 |
| 20261129-154200-run-b9bafae8 | Build 7 stream HTTP | 20/0/0，22.23 秒 |
| 20261129-154228-run-ceec4544 | Build 7 TLS HTTP | 14/0/0，7.54 秒 |
| 20261129-154241-run-72ca62b6 | Build 7 cooldown 全组 | 前 4 项通过后 compact parity 栈溢出；无完整汇总；exit=-1073741571 |
| 20261129-154422-run-869dc2ee | 旧产物准确 compact parity | 1/0/0，0.60 秒 |
| 20261129-154412-build-820eb666 | Build 8 冷诊断字段装箱 | Build 0、stable；EXE 532ED167… |
| 20261129-155050-run-d8bd7ac0 | Build 8 默认栈完整 cooldown | 7/0/0，5.20 秒；stable |

计数格式为 passed/failed/ignored。除显式标为无效的首次旧产物 cooldown 对照外，上述完成回执 sourceStable=true；进程崩溃不能记作完整模块“0 失败”。

Build 8 的 Build 与完整 cooldown 终态回执均已核验，源码指纹 9CD372888E44469B35642E32B17A318398E8A1C9D4F079FBDA5A865341F7D216；测试 EXE 532ED167FAB78A398B6D848AB13145CEBB425F1A12911CC5A119DE03C1D058D2。其他中间身份仍见报告。

## 6. 最终验证与剩余提交工作

Build 8 同一冻结源码/唯一 EXE 已完成最终 17 组 196 项，另完成实际 CLI 2 项（20.68 秒）。最终聚合按完整函数名去重为 198 个通过、0 失败、0 忽略；22 个匹配回执包含 208 次执行，重复不增加覆盖。准确最终矩阵、源码/EXE 摘要与 3353 文件溯源见 REPORT 第 7.1 节。

既有 24MiB 夹具未变，固定旧/新交替各 3 次全部通过；最终完整上传 HTTP 另 10/10 通过。首次超时根因依旧未知，不由这些成功推断已永久消除。最终完整 cooldown 7/7、5.14 秒，覆盖此前两个栈崩溃路径；没有增大线程栈、改动原 cooldown 测试或保留探针。

最终 CLI 启动命令曾因本机可执行文件路径拼写错误在启动前被拒绝，纠正路径并核验同一 SHA256 后两例通过。该启动检查失败不算产品测试失败，也不省略为从未发生。

独立最终代码审查未发现确定 P1/P2。公开材料/隐私终检、原 PR 普通追加提交及线上 head/内容回读已完成；新 CI 是否通过仍以 GitHub 当前实际 checkout SHA 的状态为准。没有新 Release、生产安装或真实账号恢复验收；原安装与本轮测试必须分开表述。
