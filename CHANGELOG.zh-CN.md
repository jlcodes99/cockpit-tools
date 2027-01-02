# 更新日志

简体中文 · [English](CHANGELOG.md)

本文件记录 Cockpit Tools 的所有重要变更。

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.0.0/)。

---

## [1.7.3] - 2027-01-03

### 新增

- Codex 原生 API 服务可单独指定自动压缩和 `/compact` 使用的模型，默认跟随对话模型。启动预览和模型规则页共享设置，对该服务的所有密钥生效。普通对话继续使用原模型。 [#4301](https://github.com/jlcodes99/cockpit-tools/pull/4301)
- Codex API 账号池的成员详情可查看已获取的 ChatGPT Skydive 额度和重置时间。 [#4276](https://github.com/jlcodes99/cockpit-tools/pull/4276)
- Codex 测智支持按账号定时检查模型指纹，默认连续 3 次有效异常后提醒。可分别开启自动切号排除和暂停 API 派发，原有绑定和保底设置保留，排除可手动解除。 [#4193](https://github.com/jlcodes99/cockpit-tools/issues/4193) [#4208](https://github.com/jlcodes99/cockpit-tools/pull/4208)
- Codex API 账号卡片可分别查看 Kimi Code 的 5 小时、周、会员月度和 Code 月度额度。账号池成员还可查看本地网关用量和按额度采样时点折算的整窗估值。 [#4222](https://github.com/jlcodes99/cockpit-tools/pull/4222) [#4221](https://github.com/jlcodes99/cockpit-tools/issues/4221)
- WorkBuddy 与 CodeBuddy CN 可分别回看最近一次模型探测。按批保存已完成状态和结构化诊断，未完成项和过期结果会标明，历史中不保留模型回复。 [#4032](https://github.com/jlcodes99/cockpit-tools/pull/4032)
- 新增独立的 **CodeBuddy CLI** 平台，支持微信登录国内站个人账号、查看积分和按账号启动终端。启动弹框默认选中 CLI，也可选择 T3 Code 或 Codex。两者改用独立 CLI 授权，已有 CLI 登录和会话保留。T3 Code 的旧默认提供方名称会同步更新为 CodeBuddy CLI，自定义名称保持不变。只登录过桌面端的用户请在此添加账号并新建对话，无需加入共享 API 账号池。 [#4190](https://github.com/jlcodes99/cockpit-tools/pull/4190)
- CodeBuddy CLI 支持按项目多开终端、按账号查找并继续本机会话。原工作目录不可用时，支持选择新目录并从副本续聊。账号总览新增管理说明、分组、标签、备注和回收站。积分可独立设置刷新间隔，点「积分明细」可查看最近 5 笔消耗。
- Codex 可对选中的待授权或授权失效账号排队登录，支持官方临时客户端和浏览器 OAuth。逐个核对登录归属，可暂停、继续、跳过、取消或只重试失败项，身份验证仍由本人完成。 [#3783](https://github.com/jlcodes99/cockpit-tools/issues/3783)
- Codex 设备码授权可沿用账号出口或指定代理。粘贴 Token、JSON 或读取本机凭据时可预先选择 OAuth 代理，凭据交换和首次查额沿用该代理。网页会话不支持绑定，启用此选项后跳过导入后的即时查额。 [#4145](https://github.com/jlcodes99/cockpit-tools/issues/4145)
- Codex 原生 API 服务新增默认关闭的 Chat 历史兼容选项。转发时可省略旧轮次的加密推理，保留公开对话、成对工具记录和原始历史。压缩状态需继续使用原供应商。 [#4195](https://github.com/jlcodes99/cockpit-tools/issues/4195)
- Antigravity 卡片、列表和紧凑视图在 AI 积分旁显示本机 Token 用量。悬停或点击可查看各模型 5h 和周窗口的用量及轮次。默认显示周用量，仅有 5h 数据时单独标明，不重复累计。 [#4207](https://github.com/jlcodes99/cockpit-tools/issues/4207)
- 工作台账号库默认优先显示当前账号，也可按平台、创建时间、最近使用或名称排序。本地账号库支持跨平台移动账号并记住顺序，筛选和翻页不会改变其他账号的位置。 [#4189](https://github.com/jlcodes99/cockpit-tools/issues/4189) [#4252](https://github.com/jlcodes99/cockpit-tools/pull/4252)
- Codex 测智可按分组、标签、显示名与备注筛选，批量勾选仅作用于筛选结果。隐私模式会遮盖敏感信息。模型预设支持按名称或 ID 搜索。停用刷新时会提示手动测试。基准测试和指纹检测可分别记住或固定模型与思考强度。 [#4198](https://github.com/jlcodes99/cockpit-tools/issues/4198) [#4246](https://github.com/jlcodes99/cockpit-tools/pull/4246)
- Codex 账号卡片和批量操作支持直接调整分组，可保留其他分组或只留目标组。添加成员时只更改本次选择，不会覆盖同时从 CLI 加入的账号。 [#4199](https://github.com/jlcodes99/cockpit-tools/issues/4199)
- 可从 CLI 将本机文件离线导入 Codex。导入结果按记录列出，部分资料未保存时仍会报告已写入的账号，便于只重试失败项。 [#4201](https://github.com/jlcodes99/cockpit-tools/pull/4201) [#4148](https://github.com/jlcodes99/cockpit-tools/issues/4148)
- WorkBuddy Code CN 登录失效后可在原账号上重新授权。登录时核对账号和企业身份，并保留已有的签到记录。 [#4217](https://github.com/jlcodes99/cockpit-tools/pull/4217)
- 工作台切换账号时，以及账号库的折叠行中，已知重置时间的额度旁会显示倒计时。 [#4155](https://github.com/jlcodes99/cockpit-tools/pull/4155)
- Codex 账号总览新增「未分组」。分组选人时可查看剩余额度、入池状态、标签和备注，也可按显示名、邮箱、分组、标签或备注搜索。 [#4187](https://github.com/jlcodes99/cockpit-tools/issues/4187)
- 可在通用设置和 Codex 快捷设置中关闭每小时的订阅状态查询。停用 Codex 平台也会暂停查询。手动刷新和额度刷新设置保持独立。 [#4254](https://github.com/jlcodes99/cockpit-tools/issues/4254) [#4255](https://github.com/jlcodes99/cockpit-tools/pull/4255)

### 优化

- Codex 测智把指纹匹配与置信度作为主判据，速度、推理用量和有效输出数量分列在辅助观察中。可展开样本查看实际回复。 [#4270](https://github.com/jlcodes99/cockpit-tools/issues/4270) [#4304](https://github.com/jlcodes99/cockpit-tools/pull/4304)
- Codex API 日志补充了本地拒绝后重新选号及额度预留后重建候选列表的原因和次数，账号标识已脱敏。 [#4272](https://github.com/jlcodes99/cockpit-tools/pull/4272)
- Codex 重新授权时可在官方登录与浏览器授权间切换，保留目标账号并优先匹配其验证码。打开或复制授权链接后，关闭弹框可在后台继续授权。 [#4275](https://github.com/jlcodes99/cockpit-tools/pull/4275)
- Codex 浏览器授权完成后的回调页跟随应用语言显示。 [#4278](https://github.com/jlcodes99/cockpit-tools/pull/4278)
- Codex 大请求在拥塞缓解后可逐步恢复并发。排队和内部重试共用等待时间，超时会区分本地等待和上游限流。同一网关运行期间，客户端可复用同一请求的 Idempotency-Key 识别近期重复提交。 [#4218](https://github.com/jlcodes99/cockpit-tools/pull/4218)
- Codex API 使用「优先高配额」时，同等条件下，包括 WebSocket 在内的新会话优先分给当前绑定会话较少的账号。已有会话、指定账号与父子任务的归属规则保持不变。 [#4179](https://github.com/jlcodes99/cockpit-tools/pull/4179) [#4271](https://github.com/jlcodes99/cockpit-tools/pull/4271)
- Kimi Code 官方端点的 K3.1 Pro、K3.2 Flash 和已声明兼容的 Responses 路由可通过函数调用保留客户端工具搜索，HTTP 和 WebSocket 均支持。显式关闭搜索的设置仍然生效。 [#4224](https://github.com/jlcodes99/cockpit-tools/pull/4224) [#4223](https://github.com/jlcodes99/cockpit-tools/issues/4223) [#4285](https://github.com/jlcodes99/cockpit-tools/pull/4285)
- 邮件预览只读取响应的前 512 KiB，请求失败时不再显示含私密参数的完整地址。 [#4236](https://github.com/jlcodes99/cockpit-tools/pull/4236)
- 本地 WebSocket 拒绝来自未受信任网页的连接。切号客户端提供令牌时会校验令牌，原有未传令牌的客户端仍可使用。 [#4239](https://github.com/jlcodes99/cockpit-tools/pull/4239)
- 导入、删除账号和恢复 WebDAV 备份时会检查文件名和路径。批量删除遇到无效账号路径时，不会先删掉其他有效账号。 [#4240](https://github.com/jlcodes99/cockpit-tools/pull/4240)
- 保存 Kiro 实例配置、导入 Codex 账号或同步会话时，写入中断会保留原文件。 [#4238](https://github.com/jlcodes99/cockpit-tools/pull/4238)
- Trae 授权会核对回调来源和当前登录请求。macOS 关闭客户端时会核对目标进程，减少误关其他实例的情况。 [#4242](https://github.com/jlcodes99/cockpit-tools/pull/4242)
- 桌面端启用内容安全策略，限制主窗口可执行脚本和网络连接。测智画布使用独立沙箱及一次性本机预览地址。 [#4087](https://github.com/jlcodes99/cockpit-tools/issues/4087)
- Codex 显示名保存在账号记录中，可随账号导入导出，CLI 和 MCP 支持查看及修改。旧版显示名在后台迁移，保留手动设置和清空结果。 [#4186](https://github.com/jlcodes99/cockpit-tools/issues/4186)
- Codex 自动切号可只重启原先已运行的桌面客户端。修复应用路径后会重新核对当前账号、切换目标和运行状态，手动切号沿用原设置。 [#4214](https://github.com/jlcodes99/cockpit-tools/pull/4214)
- Codex API 订阅排序现在将 Business Pro Lite 排在普通 Business、Team 和 Plus 之上，低于 Pro Lite。已过期订阅仍按原规则降级。 [#4215](https://github.com/jlcodes99/cockpit-tools/pull/4215)
- 代理分配时可按登录邮箱、工作空间或备注查找 Codex 账号，在保存前核对账号、套餐和出口。手动来源只有一个可用的独立节点时会预选该节点，仍需确认保存。单个和批量绑定的搜索框会明确提示搜索代理来源。批量恢复跟随时，点击失败账号可在列表中定位并高亮。 [#4247](https://github.com/jlcodes99/cockpit-tools/issues/4247) [#4264](https://github.com/jlcodes99/cockpit-tools/pull/4264)
- 代理内核启动或预检超时时，日志会注明超时阶段和该阶段的时限。 [#4142](https://github.com/jlcodes99/cockpit-tools/issues/4142) [#4263](https://github.com/jlcodes99/cockpit-tools/pull/4263)

### 修复

- 修复技能和 MCP 表格在短窗口中拦截纵向滚轮、难以滚动到分页栏的问题。 [#4266](https://github.com/jlcodes99/cockpit-tools/issues/4266) [#4305](https://github.com/jlcodes99/cockpit-tools/pull/4305)
- WorkBuddy 模型探测可识别同一模型的 -free 别名。探测成功与免费额度用尽分别显示，免费额度不足不会再被当成模型限流。 [#4265](https://github.com/jlcodes99/cockpit-tools/pull/4265)
- Codex 桌面切号后会在启动前准备目标账号的本地项目分组。切号并启动时，会话维护只执行一次。 [#4273](https://github.com/jlcodes99/cockpit-tools/pull/4273)
- 修复 Codex Code Review 配额重置时间以毫秒返回或缺少有效绝对时间时的倒计时异常。 [#4277](https://github.com/jlcodes99/cockpit-tools/pull/4277)
- Windows 更新会核对当前安装目录，避免更新到另一位置。无法确认目录时会提示手动下载并选择原目录。 [#4280](https://github.com/jlcodes99/cockpit-tools/pull/4280) [#4279](https://github.com/jlcodes99/cockpit-tools/issues/4279)
- Codex 后台刷新、保活和定时唤醒会跳过已确认需要重新授权的账号，其余账号继续执行。保留账号池配置，重新授权后可恢复使用。 [#4282](https://github.com/jlcodes99/cockpit-tools/pull/4282)
- 修复 Codex 桌面端深色主题下悬停底部额度胶囊时文字看不清的问题。 [#4297](https://github.com/jlcodes99/cockpit-tools/pull/4297)
- 修复部分 Responses 原生供应商因不支持测试附带的 metadata 而返回 400 的问题。正常请求中的自定义字段保持不变。 [#4298](https://github.com/jlcodes99/cockpit-tools/issues/4298)
- 修复 CodeBuddy、WorkBuddy Code CN、WorkBuddy 和经典布局 Codex 的会话管理页中，目录导航占用过多高度、会话列表被推到屏幕下方的问题。
- Codex 会话用量汇总和请求明细按 API 服务中保存的模型价格估算费用。修改价格后重新查询即可更新估值，无需重建历史记录。 [#4220](https://github.com/jlcodes99/cockpit-tools/pull/4220) [#4219](https://github.com/jlcodes99/cockpit-tools/issues/4219)
- 恢复 Orca 会话时，独立的子任务通知不会再因缺少对应工具调用而丢失。 [#4227](https://github.com/jlcodes99/cockpit-tools/pull/4227) [#4226](https://github.com/jlcodes99/cockpit-tools/issues/4226)
- 全局代理只填写 IP 和端口时，Codex API 服务按 HTTP 使用该地址。单独设置的服务代理仍然优先。 [#4225](https://github.com/jlcodes99/cockpit-tools/pull/4225)
- 迁移账号时会合并旧格式中的重复记录，并正确识别 Zed 和 WorkBuddy 导出文件。删除最后一个账号后，旧列表不会再出现。 [#4230](https://github.com/jlcodes99/cockpit-tools/pull/4230)
- 恢复 Claude 分组时会区分桌面端与 CLI 身份，避免把同一组织或供应商下的其他账号加入分组。 [#4231](https://github.com/jlcodes99/cockpit-tools/pull/4231)
- Codex 重置次数以服务端返回的总数为准，避免重复扣减。修正部分重置时间显示及 WorkBuddy、CodeBuddy 多套餐用量汇总。 [#4232](https://github.com/jlcodes99/cockpit-tools/pull/4232)
- CLI 无法定位 Codex 目录时会返回错误，保留原账号状态。MCP 工具返回空值或其他非对象结果时可正常读取文本。 [#4234](https://github.com/jlcodes99/cockpit-tools/pull/4234)
- Windows 能正确识别含非英文字符的部分客户端路径，终端启动命令也会保留路径中的引号和特殊字符。 [#4235](https://github.com/jlcodes99/cockpit-tools/pull/4235)
- 修正 macOS 终端启动命令中的回车转义，以及 Linux 不同终端执行复合命令时的参数传递。 [#4237](https://github.com/jlcodes99/cockpit-tools/pull/4237)
- 精简旧版 Codex 网关会话库时，如果其他连接正在写入或数据已变化，会保留原库，避免丢失新写入的记录。 [#4241](https://github.com/jlcodes99/cockpit-tools/pull/4241)
- 复用 Codex WebSocket 连接时，上一个请求迟到的中断失败回执不再终止下一轮请求或遮住真实额度错误。 [#4174](https://github.com/jlcodes99/cockpit-tools/issues/4174)
- Codex 卡片和列表分别按 5 小时与周额度的采样时间估算整窗费用。批量导入使用预览时查到的额度和采样时间。实时用量继续更新，悬停可查看采样时间和折算依据。API Key 和 ChatGPT Plan 账号不再套用其他来源的额度采样。 [#4194](https://github.com/jlcodes99/cockpit-tools/issues/4194) [#4286](https://github.com/jlcodes99/cockpit-tools/pull/4286)
- Codex WebSocket 建连和重试间隔共用一个可调时限，默认 60 秒。建连失败会优先尝试其他出口，避免在同一代理下反复换号。遇到账号限流时仍可换号。状态栏分开显示重连、换号和累计等待时间，换号从首次切换账号开始计时。连接成功后，此时限不影响推理。 [#4213](https://github.com/jlcodes99/cockpit-tools/issues/4213) [#4164](https://github.com/jlcodes99/cockpit-tools/issues/4164) [#4262](https://github.com/jlcodes99/cockpit-tools/pull/4262) [#4306](https://github.com/jlcodes99/cockpit-tools/pull/4306)
- Grok Build（Cursor）在续期凭据明确失效后停止重复后台请求。未更新凭据的检查不再记作保活成功。 [#4200](https://github.com/jlcodes99/cockpit-tools/issues/4200)
- WorkBuddy 确认需要重新授权后，定时任务会跳过该账号的资料和额度查询。仍可手动检查，检测到新的桌面登录后恢复自动刷新。 [#4196](https://github.com/jlcodes99/cockpit-tools/issues/4196)
- Codex 多账号池会将网关收到的最新额度同步到账号卡片和 CLI 缓存，触及保底线时优先更新。旧响应不会抬高手动刷新确认的同窗余额。 [#4206](https://github.com/jlcodes99/cockpit-tools/pull/4206) [#4192](https://github.com/jlcodes99/cockpit-tools/issues/4192) [#4205](https://github.com/jlcodes99/cockpit-tools/issues/4205)
- Codex 账号加入多个分组时，「不刷新」优先，多个自定义间隔取最长值。通过 CLI 或 MCP 调整成员也会更新定时任务，API Key 余额遵守分组设置。 [#4209](https://github.com/jlcodes99/cockpit-tools/pull/4209) [#4199](https://github.com/jlcodes99/cockpit-tools/issues/4199)
- Codex 的「0% 额度」筛选仅使用实际返回的窗口。周额度耗尽后，5 小时整窗估值仍按该窗口自身的消耗比例计算。 [#4216](https://github.com/jlcodes99/cockpit-tools/pull/4216)
- Antigravity「选择客户端」弹框中的 T3 Code 同步等选项已统一复选框样式和正文字号，说明文字与选项名称左对齐。
- 追加会话日志时即使文件修改时间未变，刷新 Codex 会话用量也能计入新增 Token，重复刷新不会重复计数。 [#4188](https://github.com/jlcodes99/cockpit-tools/pull/4188) [#4185](https://github.com/jlcodes99/cockpit-tools/issues/4185)
- 以快速或超高速启动 Codex 桌面端时，目标账号和模型记住的「标准」不再覆盖所选档位。已有会话的设置保持不变。 [#4168](https://github.com/jlcodes99/cockpit-tools/pull/4168) [#4166](https://github.com/jlcodes99/cockpit-tools/issues/4166)
- Codex 带代理授权时，内置登录窗口改为异步创建，避免 Windows 白屏卡死。取消旧授权不会关闭新登录窗口。 [#4175](https://github.com/jlcodes99/cockpit-tools/issues/4175)
- Codex 模型管理保存和刷新目录时使用当前实例实际支持的推理档位。无法保存默认档位时，会列出对应模型和可选档位。 [#4181](https://github.com/jlcodes99/cockpit-tools/issues/4181)
- 常驻的 GPT Reserve 入口会说明保留原因，避免出现删除并保存后又自动恢复的情况。 [#4176](https://github.com/jlcodes99/cockpit-tools/issues/4176)
- Codex API 服务可识别未携带状态码的 WebSocket 额度耗尽错误。请求详情会说明是否换号，以及跳过重试的原因。 [#4174](https://github.com/jlcodes99/cockpit-tools/issues/4174)
- Codex 会话归属冲突时会提示恢复方法。本地诊断会区分冲突发生的阶段、引用类型以及账号或归属不匹配，不在该条提示中记录标识或对话内容。 [#4183](https://github.com/jlcodes99/cockpit-tools/issues/4183)
- Antigravity 在查额度和登录续期时能识别 CLI 的重新登录提示。需要授权的账号不会因旧额度而被自动选中，仍可手动刷新或重新授权。 [#4184](https://github.com/jlcodes99/cockpit-tools/issues/4184)
- Antigravity 在多种登录凭据并存时优先读取所选授权方式，并区分令牌失效、账号未确认、授权方式不符和地区限制。 [#3888](https://github.com/jlcodes99/cockpit-tools/issues/3888) [#4163](https://github.com/jlcodes99/cockpit-tools/issues/4163)
- Codex API 选账号时会参考网关最近收到的实时额度。已到明确重置时间的窗口只在排序时按额度恢复估算，原有用量记录和保底线规则不变。 [#4178](https://github.com/jlcodes99/cockpit-tools/pull/4178)
- 公告加载期间切换语言，随后弹出的公告会使用新选择的语言。 [#4154](https://github.com/jlcodes99/cockpit-tools/pull/4154)
- 旧会话切换到 Antigravity 或 WorkBuddy 后，已被后续轮次取代的加密代理消息不再阻止对话继续。当前轮消息仍需提供可读取的内容。 [#4157](https://github.com/jlcodes99/cockpit-tools/pull/4157)
- Codex 唤醒任务和模型供应商更新后，较早发起的刷新不再覆盖新设置。保存失败时仍可看到上次成功保存的内容。 [#4180](https://github.com/jlcodes99/cockpit-tools/pull/4180)
- 经典版的 Codex 模型供应商卡片恢复横向操作栏，实例选择和启动按钮保持可见，放不下的操作收进「更多」。用量与更新时间重新对齐，紧凑视图按可用宽度排列。
- Codex 唤醒能读取压缩的成功响应和错误详情。遇到任务过期时，会按服务端返回的信息恢复任务。 [#4259](https://github.com/jlcodes99/cockpit-tools/issues/4259) [#4261](https://github.com/jlcodes99/cockpit-tools/pull/4261)
- Codex API 续接旧会话、沿用父会话或指定账号时，不再打乱新会话的账号轮询顺序。 [#4258](https://github.com/jlcodes99/cockpit-tools/pull/4258)
- Codex 内嵌用量窗口将等待整轮结算的工具交接和未知用量分别标明，只有实测为零才显示零。 [#4253](https://github.com/jlcodes99/cockpit-tools/issues/4253) [#4256](https://github.com/jlcodes99/cockpit-tools/pull/4256)
- 切换 API Key 账号后，Codex 会保留实例的模型顺序和默认模型。拥有独立清单的账号继续使用自己的清单。启动预览会显示对应来源，已保存的设置不会再被旧草稿覆盖。 [#4250](https://github.com/jlcodes99/cockpit-tools/pull/4250)
- 在 Windows 上通过 Cockpit 启动商店版 Codex 时，后续打开的外部程序不再误继承 Codex 的应用包身份。 [#4229](https://github.com/jlcodes99/cockpit-tools/issues/4229) [#4260](https://github.com/jlcodes99/cockpit-tools/pull/4260)

## [1.7.2] - 2026-12-29

### 新增

- Codex API 服务新增「ACP 会话」，可分别设置驻留实例数、执行并发、平台上限和空闲保留时间，查看排队情况并释放空闲实例。 [#4137](https://github.com/jlcodes99/cockpit-tools/pull/4137) [#4135](https://github.com/jlcodes99/cockpit-tools/issues/4135)
- Codex 账号可从「更多」置顶。生图来源支持按标签搜索、筛选和批量选择，置顶账号也遵循当前筛选。CLI 与 MCP 同步支持置顶和筛选，置顶不改变 API 调度顺序。 [#4131](https://github.com/jlcodes99/cockpit-tools/pull/4131)
- Codex 的原生 Tab 预测可单独为 SSH 项目开启，默认关闭。建议使用远端会话当前的模型和上下文，切换项目或会话后会丢弃旧建议。 [#4140](https://github.com/jlcodes99/cockpit-tools/issues/4140)

### 优化

- WorkBuddy 日志区分桌面登录同步、凭据续期、额度查询、目录拉取和模型调用中的授权错误，减少诊断日志中的账号信息。 [#4150](https://github.com/jlcodes99/cockpit-tools/issues/4150)
- Codex API 服务卡片在经典和新版布局中统一对齐平台图标、名称和额度。Antigravity 的 5 小时剩余额度按模型合计，可超过 100%。
- Claude Code 的 AIGROW 预设可选 Claude Sonnet 5.6 和 Opus 5.6，原有默认模型保持不变。 [#4129](https://github.com/jlcodes99/cockpit-tools/pull/4129)
- Codex 账号与 API 服务页按需加载，隐藏时暂停统计和日志查询。减少浏览 Antigravity 和 T3 Code 用量历史时保留的旧数据。 [#4130](https://github.com/jlcodes99/cockpit-tools/issues/4130)
- SSH 连接测试能识别缺少 sh 的 Windows 主机，并说明 VS Code Remote-SSH 的 Antigravity 登录与本机切号的区别。 [#4125](https://github.com/jlcodes99/cockpit-tools/issues/4125)
- Codex 的 WebSocket 开关直接保存。维护工具可打开配置目录、备份并删除 config.toml，或撤销删除。删除后首次启动由 Codex 自行初始化配置，操作不会自动重启客户端。
- Codex 默认桌面可在额度恢复并自动切号后续跑指定会话。此选项默认关闭，开启后会话上下文可能发送到另一个账号或工作区。续跑沿用客户端返回的模型和推理强度。 [#4066](https://github.com/jlcodes99/cockpit-tools/pull/4066) [#4048](https://github.com/jlcodes99/cockpit-tools/issues/4048) [#4095](https://github.com/jlcodes99/cockpit-tools/issues/4095)
- 切号后，若默认 Codex 桌面连续两次报告的账号或工作区与本地绑定不符，应用会提示核对登录状态。 [#4112](https://github.com/jlcodes99/cockpit-tools/pull/4112) [#4028](https://github.com/jlcodes99/cockpit-tools/issues/4028)
- CodeBuddy 国内版更名为 WorkBuddy Code CN，保留已有账号与配置。补齐 WorkBuddy 额度提醒的翻译键。 [#4119](https://github.com/jlcodes99/cockpit-tools/pull/4119) [#4113](https://github.com/jlcodes99/cockpit-tools/pull/4113) [#4096](https://github.com/jlcodes99/cockpit-tools/issues/4096)
- Codex API 在 Responses 的 metadata 中提供 ACP 上下文占用和可用的窗口大小。即使缺少单次推理用量，客户端也能读取占用，不计入账单。 [#4117](https://github.com/jlcodes99/cockpit-tools/pull/4117) [#4105](https://github.com/jlcodes99/cockpit-tools/issues/4105)
- 上游完成推理却没有返回可见答复或工具调用时，Codex API 在错误详情中保留上游完成状态和可用的用量计数，避免自动重放已消耗额度的请求。 [#4118](https://github.com/jlcodes99/cockpit-tools/pull/4118) [#4108](https://github.com/jlcodes99/cockpit-tools/issues/4108)
- 新版 Codex 账号总览的 API 服务卡片将运行状态放在服务名旁，OAuth 账号、套餐和「绑定」按钮保持在同一行。长地址优先保留端口和路径，点击代理摘要或详情可直接管理代理。
- API 服务卡片展开账号池时只保留一组筛选和添加入口。多账号额度标明合计或平均值，额度预警直接显示，运行细节可按需展开。
- Cursor 现以 Grok Build 显示，沿用原账号和配置。macOS 可识别新装的 Grok Build 和从 Cursor 升级的客户端。
- 可用 `cockpit-cli quota` 查询 Codex、Grok Build、GitHub Copilot 和 Antigravity 的缓存额度，添加 `--refresh` 可在线查询，无需启动桌面端。
- 网页报表默认仅限本机访问，可在网络设置中开启局域网访问。旧版默认 Token 会自动更换，使用该值的脚本需更新地址。自设 Token 保持不变。
- 导出和下载备份时检查系统文件选择范围。打开文件位置时在文件管理器中定位，避免直接运行文件。

### 修复

- Codex API 多账号池会根据响应头和流式返回的最新额度执行账号保底线。所有可用账号都触线时，客户端可识别额度限制，并在时间已知时看到最早恢复时间。 [#4143](https://github.com/jlcodes99/cockpit-tools/issues/4143) [#4147](https://github.com/jlcodes99/cockpit-tools/issues/4147)
- WorkBuddy 新会话临时拉取模型目录失败时，在发送消息前最多等待 15 秒，复核授权后重试一次。已发出的消息不会重复发送。 [#4149](https://github.com/jlcodes99/cockpit-tools/pull/4149) [#4146](https://github.com/jlcodes99/cockpit-tools/issues/4146)
- 代理检测和操作超时会在当前操作中提示，不再误报系统安全检查或弹出内核安装窗口。 [#4142](https://github.com/jlcodes99/cockpit-tools/issues/4142)
- WorkBuddy 和 Antigravity 的 ACP 请求遵循账号并发上限。账号满载时，可调度的新请求会尝试其他支持所选模型和推理强度的账号，排队超时返回 429。 [#4137](https://github.com/jlcodes99/cockpit-tools/pull/4137) [#4134](https://github.com/jlcodes99/cockpit-tools/issues/4134)
- Codex 自动切号不再把编辑器中的预测占位提示当成草稿。配置被占用时，10 秒后会重新检查账号和额度。 [#4136](https://github.com/jlcodes99/cockpit-tools/pull/4136) [#4037](https://github.com/jlcodes99/cockpit-tools/issues/4037)
- 自定义 API 直连和未绑定 OAuth 的 API 服务错过预加载后，原生 Tab 预测可在编辑器就绪后恢复。修复部分已验证的自定义 API 未返回登录方式时预测一直等待的问题。 [#4133](https://github.com/jlcodes99/cockpit-tools/issues/4133) [#4139](https://github.com/jlcodes99/cockpit-tools/issues/4139)
- Codex 待授权账号不再查询配额，授权或重新授权成功后自动刷新配额，无需手动刷新。
- 各平台账号总览仅显示一个账号时，卡片保持常规宽度和竖向布局，不再横向铺满页面。
- Windows 下 WorkBuddy 启动路径排除随附的辅助程序，减少切号时启动错误进程或重复刷新同一登录的问题。 [#4126](https://github.com/jlcodes99/cockpit-tools/pull/4126)
- Antigravity 检测和唤醒能识别带警告符号的账号停用回复，并保留申诉链接。 [#4141](https://github.com/jlcodes99/cockpit-tools/pull/4141) [#4128](https://github.com/jlcodes99/cockpit-tools/issues/4128)
- Grok CLI 统一版从本机导入、识别当前账号和切换时区分 Cursor 会话与旧 xAI 登录。Cursor 会话由官方 CLI 维护。 [#4069](https://github.com/jlcodes99/cockpit-tools/issues/4069)
- Antigravity 会话用量结合生成记录识别 Carbon、Neon 和编排模型，修正模型归类及参考费用。旧缓存会在后台扫描时更新。 [#4120](https://github.com/jlcodes99/cockpit-tools/issues/4120)
- Antigravity 和 WorkBuddy 的 ACP 协议超限错误改为显示触发项、实际值和上限，避免将 Gemini 请求误报为 WorkBuddy 限制。 [#4123](https://github.com/jlcodes99/cockpit-tools/issues/4123)
- Windows 使用托管代理启动 Codex 桌面端时，内置 Node 服务可通过本地 HTTP CONNECT 建立工作区连接。 [#4103](https://github.com/jlcodes99/cockpit-tools/pull/4103) [#4102](https://github.com/jlcodes99/cockpit-tools/issues/4102)
- Codex 持续模式的 WebSocket 上下文预加载可识别 `reasoning.effort=disabled` 配置回显，避免无输出时误报 502。 [#4104](https://github.com/jlcodes99/cockpit-tools/pull/4104) [#4040](https://github.com/jlcodes99/cockpit-tools/issues/4040)
- Codex、Claude Code 和 Claude Desktop 区分火山 Agent Plan 与 Coding Plan 的接口地址。新增 Codex Agent Plan 默认使用 Responses，已保存的地址和手动指定的协议保持不变。 [#4115](https://github.com/jlcodes99/cockpit-tools/pull/4115) [#4101](https://github.com/jlcodes99/cockpit-tools/issues/4101)
- Antigravity 从 CPA 导入时保留授权类型和项目 ID 线索。隔离终端、额度查询与唤醒按账号选择登录模式。 [#4116](https://github.com/jlcodes99/cockpit-tools/pull/4116) [#4107](https://github.com/jlcodes99/cockpit-tools/issues/4107)
- Linux 改进 Antigravity 桌面端的安装目录、软链接和 AppImage 版本及主进程识别。 [#4075](https://github.com/jlcodes99/cockpit-tools/pull/4075)
- 修复从本机导入 WorkBuddy Code CN 登录状态时，令牌中的加号导致内容截断的问题。 [#4111](https://github.com/jlcodes99/cockpit-tools/pull/4111)
- Trae 国内版和 WorkBuddy 自动签到失败后按账号重试，不再拖延其他到期账号。WorkBuddy、WorkBuddy AI 和 MiniMax Code 已打开的签到窗口会同步后台确认结果。 [#4114](https://github.com/jlcodes99/cockpit-tools/pull/4114) [#4106](https://github.com/jlcodes99/cockpit-tools/pull/4106) [#4030](https://github.com/jlcodes99/cockpit-tools/issues/4030)
- 修复 API 服务用量趋势图在时段分布不均或窗口较窄时，横轴时间和数值相互重叠的问题。
- Codex 输入框的周合计不再计入跨多周额度。修复同一工作区的 Business 被误标为 Team、不同供应商的余额混用及较早的查询覆盖最新结果。
- Codex API 标明继承的并发上限和本地排队超时原因。修复 Gemini 子代理在工具结果已保存后收到追加消息时可能无法继续的问题。
- WorkBuddy Code CN 刷新登录时保留同一用户和工作区的授权范围及域名，避免刷新响应缺少这些字段时丢失原值。
- 修复技能与 MCP 列表滚动、浮窗当前账号、配额对比来源、WorkBuddy 与 Qoder 额度显示，以及分组切换和批量操作残留选中项的问题。
- 修复部分账号与签到记录的隐私遮罩、禁用平台仍自动刷新、唤醒任务取消及部分语言的占位符显示问题。

## [1.7.1] - 2026-12-27

### 新增

- 升级后首次打开应用，可在弹框中选择经典版或新版。经典版恢复仪表盘、原有侧栏和账号卡片上的平铺按钮。从 v1.7 之前的版本升级时预选经典版，v1.7.0 用户和新安装默认使用新版。两套布局共用账号、设置和 Antigravity 会话用量。以后可在「设置 → 外观 → 界面布局」切换，应用会记住选择。
- 在「更多」中可固定、收起或拖动排序快捷操作，按平台和使用场景分别保存。支持启动预览、账号卡片和列表、模型供应商、API 服务、应用多开、会话管理、唤醒任务、代理资源及自定义皮肤。关闭自动填充后，只显示主操作和固定的快捷按钮。

### 优化

- 新版浅色主题降低了侧栏、卡片和进度条的视觉对比。Codex 卡片突出剩余额度，减轻重置时间和辅助操作的字重。
- Codex 账号总览的卡片视图将 API 服务放回第一张卡片。新版可直接在卡片上添加账号、查看账号池成员，从「更多」进入「管理」。搜索无结果时可直接清除筛选。
- 支持快速切换供应商的 Codex API Key 账号，可从启动预览、账号卡片和列表直接打开「切换供应商」。空间不足时，快捷按钮会移入「更多」，窗口变宽后按原顺序恢复。

### 修复

- 修复 Codex 5 小时额度提前重置后可能漏唤醒的问题。普通唤醒和错峰唤醒会遵守已设置的延迟，同一次重置只触发一轮。错峰唤醒仍由首个账号触发。

## [1.7.0] - 2026-12-27

### 新增

- 工作台按平台显示当前账号、可切换账号和近期额度重置时间。账号库支持跨平台搜索和筛选，可并排对比两个账号的额度与重置时间。
- 按 ⌘K 或 Ctrl+K 打开「快速前往」，可直达平台、工具或具体设置。常用和最近访问的入口优先显示。导航记录仅保存在本机，不包含搜索词、账号或密钥。
- Codex 唤醒任务支持向一个或多个已有会话发送自定义提示，可定时执行或在已知的额度重置时间触发。默认桌面实例须保持运行并登录对应账号。忙碌或等待确认的会话会跳过。 [#3995](https://github.com/jlcodes99/cockpit-tools/issues/3995)
- Codex 账号总览支持单独或批量检测中转模型，显示最近一次检测的模型、结果、耗时和时间。检测会发起真实请求，可能消耗额度。 [#4044](https://github.com/jlcodes99/cockpit-tools/issues/4044)
- Codex「账号测智」支持按账号定时检测，记录保存在本机。连续两次答错可评分的推理题时，会提示疑似异常和可能的变化时段，恢复后再次通知。检测会消耗额度。 [#4038](https://github.com/jlcodes99/cockpit-tools/issues/4038)
- 第三方 Responses 供应商支持按模型和 API Key 单独声明音频输入能力，图片输入可独立设置。Codex 桌面端、实例网关和 API 服务模型目录都会使用该设置。 [#4056](https://github.com/jlcodes99/cockpit-tools/issues/4056)
- Codex API 共享账号池可分别控制 ChatGPT 订阅和 API 渠道的输入框预测，也可按供应商或账号单独设置。关闭预测总开关后，所有渠道均停用。 [#4022](https://github.com/jlcodes99/cockpit-tools/issues/4022)
- Antigravity 账号可按每周配额重置时间排序。有多个周额度时，按最早重置的时间排列。 [#4024](https://github.com/jlcodes99/cockpit-tools/issues/4024)
- WorkBuddy AI 可单独开启配额自动刷新，分别设置当前账号和各账号的刷新间隔，并按剩余积分比例接收预警。
- 技能库支持只看已安装的技能、将已安装项排在前面，或按安装平台数排序。同一平台的多个实例只计一次。 [#4034](https://github.com/jlcodes99/cockpit-tools/issues/4034) [#4050](https://github.com/jlcodes99/cockpit-tools/pull/4050)

### 变更

- 工作台取代原仪表盘。侧栏跟随主题和背景，固定平台优先显示，窗口较窄时可从「更多平台」切换。首次使用有引导，也可在设置中重看。
- 升级时沿用已有的侧栏折叠状态、Codex 顶部布局和账号视图偏好。侧栏与「关于」使用桌面应用图标。
- 各平台统一使用新版账号布局，移除经典账号样式开关。账号名称、套餐、标签和常用操作位置保持一致。批量选择时会标明是全选本页还是全部匹配项。
- 有新版本时，侧栏左下角显示提示圆点和目标版本号。收起侧栏后仍可看到圆点。下载时原位置显示进度，完成后显示「重启更新」。
- 应用设置按用途分组，顶栏、正文和外观预览跟随主题配色和内置背景。备份目录移至「数据管理」，可按类别查看存储占用。「关于」可按版本浏览更新记录，按需展开命令行工具、AI 客户端、MCP 和技能。
- 平台设置可横向切换常用平台，也可在「更多平台」中搜索。平台设置和快捷设置均支持搜索当前平台的选项，按 Enter 或 Shift+Enter 可在结果间跳转。
- Codex 和 Antigravity 的快捷设置与唤醒任务可按分区跳转。窄窗口下，Codex 模型列表在名称和 ID 下方显示推理档位和上下文。可用键盘选择账号排序、环境和路由模型。
- 日志窗口可拖动、调整大小或缩成小窗，切换页面时继续更新。上翻后会保持阅读位置，点击「回到最新」即可恢复跟随。
- MCP 和技能列表为空时可直接添加。搜索不到实例时可一键清除搜索条件。
- 2FA 页面集中提供密钥输入、二维码识别和取码。点击已保存或最近查询账号旁的动态码即可复制。导出迁移二维码时可查看已选账号数。
- 中转站可与其他平台一起固定和排序，取消固定后仍按平台布局排列。工作台可查看余额、用量和今日请求。查询超时会保留上次的余额，可单独重试。
- 在 Codex 账号卡片上可直接加入或移出 API 池、设置代理、编辑备注和管理重置卡。点击用量可查看请求数、Token 和估算费用。5 小时和每周额度显示精确到秒的本地重置时间，可用 Credits 排在所有额度条下方。
- Codex 启动预览集中显示账号、额度和令牌有效期。常用启动操作固定在底部，标签和导出收进「更多操作」。
- Codex 账号总览将 API 服务集中在一行，可直接添加账号、启动或切换。点击数字查看账号池，展开查看连接、额度和代理。从三点菜单选择「管理」进入服务页。默认实例使用 API 服务时，工作台会将它标为「当前」。
- Codex 模型供应商仅有一项时并排显示连接和用量，多项时按列对齐。新增供应商可搜索预设，模型目录和高级选项按需展开。表单移除了可选的官网字段，已保存的官网信息会保留。
- Codex 外部导入可在后台继续。账号写入、分组刷新和 API 服务同步分别显示结果，部分失败时也能看到已保存的账号。
- 导入 Codex API Key 时，密钥会自动保存到对应的模型供应商，无需加入 API 池。支持查询余额的供应商会在后台刷新，切换密钥即可查看各自的用量。
- 导入 Codex 模型配置时，预览和确认分开操作。返回修改会保留 JSON 和冲突处理选项。导出会话可核对来源与文件大小，导入会话可查看项目路径映射。
- API 服务账号池卡片并列显示请求数、Token 和估算费用，详情与成员设置可分别展开。按账号、模型和客户端 Key 的用量统计支持排序，展开一行可查看请求结果。
- API 服务集中配置生图模型、主模型和来源账号。模型价格可按名称搜索，长上下文、Fast 和 Ultrafast 单价可分别编辑，保存时会定位到无效字段。
- Codex 诊断日志可核对切号后的桌面登录状态，并说明自动切号时哪些账号因范围、额度或阈值未被选中。 [#4028](https://github.com/jlcodes99/cockpit-tools/issues/4028) [#4037](https://github.com/jlcodes99/cockpit-tools/issues/4037)
- API 服务诊断日志可区分 WebSocket 预加载与实际输出，并标明音频请求出错的阶段。新增字段不记录消息或音频正文。 [#4040](https://github.com/jlcodes99/cockpit-tools/issues/4040) [#4041](https://github.com/jlcodes99/cockpit-tools/issues/4041)
- 本地压缩上下文时，Codex API 可复用同一账号、模型和会话的工具定义，压缩期间禁止调用工具。此举可减少提示缓存失配，实际命中情况取决于上游。 [#4018](https://github.com/jlcodes99/cockpit-tools/issues/4018) [#4029](https://github.com/jlcodes99/cockpit-tools/pull/4029)
- Antigravity「配额预测」从仪表盘移到独立页签。可逐日查看未来 14 天的需求、预计缺口和各账号分担。历史不足时仍显示已知重置时间。「会话用量」可按 Token 类型查看趋势，模型占比条、图例和表格使用一致的颜色。
- 代理管理支持 Clash Verge 一键订阅链接、本地配置文件和最大 4 MiB 的订阅，可指定下载代理和客户端标识。点击「高级设置」整行即可展开。改进大型分组、相对路径节点集合及 AnyTLS、Hysteria2、VLESS 链接的导入。
- SSH 服务器列表与编辑区分开，小窗口下也可直接保存。删除前可核对目标与影响范围，连接探测失败可重试。

### 修复

- 从中转站添加到 Codex 时，任一页签都能立即打开预填弹框，取消后回到原页签。表单可同时搜索已保存的供应商和预设。刷新列表会保留已输入的密钥，连续添加时上一次提交不会关闭新弹框。
- 客户端配置预览默认遮住密钥，复制时仍使用完整配置。密钥、授权链接或服务地址复制失败时会在当前窗口提示。外部导入日志不再记录完整链接和导入内容。
- 同一邮箱绑定多个 Codex 工作空间时，重新授权选错工作空间会提示重选，保留原账号和绑定。 [#4045](https://github.com/jlcodes99/cockpit-tools/issues/4045)
- Codex 自动切号需要重启桌面端时，若窗口中有未发送的草稿、附件或输入法正在组字，会暂缓切换。 [#4036](https://github.com/jlcodes99/cockpit-tools/issues/4036)
- 开启 Codex 运行中自动切号后，切换前刚因额度耗尽而停止的任务可在默认桌面实例重启后续跑。已完成、已取消或等待确认的任务会跳过，同一轮不会重复发送。 [#4054](https://github.com/jlcodes99/cockpit-tools/issues/4054)
- 修复 Codex 在 Git 项目中新建会话时首条消息可能发给其他账号的问题。输入框预测和派生请求可沿用来源会话明确指定的账号，子会话自己的选择优先。 [#4020](https://github.com/jlcodes99/cockpit-tools/issues/4020) [#4021](https://github.com/jlcodes99/cockpit-tools/issues/4021) [#4033](https://github.com/jlcodes99/cockpit-tools/pull/4033)
- Codex 桌面底栏的额度区分「已指定」和「池合计」。指定账号的额度耗尽后，可从详情改选账号或恢复自动选择。 [#4057](https://github.com/jlcodes99/cockpit-tools/issues/4057)
- 从 Codex API 账号池临时移出账号再加入时，会保留该账号的速度和独立并发上限。手动重置或永久删除账号时清除对应设置。 [#4043](https://github.com/jlcodes99/cockpit-tools/issues/4043)
- 修复通过本地 API 调用 Antigravity 和 WorkBuddy 时，Chat、Messages 等多轮请求或含 Codex 终端跨线程委派记录的对话被拒绝的问题。客户端可传入输出 Token 上限，但这两个平台的原生 CLI 不执行该限制。 [#4012](https://github.com/jlcodes99/cockpit-tools/issues/4012) [#4013](https://github.com/jlcodes99/cockpit-tools/pull/4013) [#3990](https://github.com/jlcodes99/cockpit-tools/pull/3990)
- 修复 Codex 通过 ACP 委派代码审查或追加子代理任务时，明文指令被误判为加密内容的问题。切换到 Antigravity 后，后续对话省略已发送的工具声明时可复用原进程。Antigravity 进程的常规空闲保留时间由 15 分钟延长至 60 分钟。
- Codex API 收到明确的中断请求后，如果上游只返回 WebSocket 心跳，当前轮次会在设定的空闲超时后结束。 [#4039](https://github.com/jlcodes99/cockpit-tools/issues/4039)
- Codex SSH 反向隧道断线或重启后优先复用上次验证过的端口。本次运行中手动同步过的主机可自动重连。端口变更时，若远端仍在处理请求，会等远端刷新成功后再关闭旧转发。 [#4015](https://github.com/jlcodes99/cockpit-tools/issues/4015) [#4058](https://github.com/jlcodes99/cockpit-tools/pull/4058)
- 连接 SSH 环境后，Codex 总览隐藏本机 API 服务的启停操作，Antigravity 页签和「快速前往」也会隐藏远端不支持的功能。
- 从扩展、WebSocket 或远端导入 Antigravity 凭据时，按实际授权类型登录。未标明类型且统一授权提示未登录时，会尝试旧版授权并核对账号。新版 agy 分文件记录日志时也能核对额度归属。 [#4002](https://github.com/jlcodes99/cockpit-tools/pull/4002) [#4025](https://github.com/jlcodes99/cockpit-tools/issues/4025) [#4016](https://github.com/jlcodes99/cockpit-tools/pull/4016)
- 修复 WorkBuddy AI 迁移登录目录后，切号仍可能打开原账号的问题。本机导入、当前账号识别和会话迁移均使用迁移后的登录信息。 [#4053](https://github.com/jlcodes99/cockpit-tools/issues/4053)
- WorkBuddy 和 CodeBuddy 国内版的模型探测可识别限流与混元 Flash 免费线路，并在服务提供数据时显示免费额度和重置时间。 [#4032](https://github.com/jlcodes99/cockpit-tools/pull/4032)
- CodeBuddy 国内版刷新当前账号额度时，可使用桌面端同一用户、同一租户的新凭据，减少重复授权。 [#4035](https://github.com/jlcodes99/cockpit-tools/issues/4035)
- Trae CN 和 TraeWork CN 后台签到成功后，已打开的签到窗口会同步更新状态和积分。较早发出的查询不会覆盖已确认的结果。 [#4030](https://github.com/jlcodes99/cockpit-tools/issues/4030)
- 代理分组没有填写测速地址时使用默认地址。单次测速超时只提示本次检测失败，避免误报代理内核异常。 [#4008](https://github.com/jlcodes99/cockpit-tools/issues/4008) [#4010](https://github.com/jlcodes99/cockpit-tools/pull/4010)
- 账号和实例列表读取失败时保留已有内容并支持重试。修复旧查询覆盖新绑定、已删除账号重新出现，以及批量启动或本地导入选错实例的问题。
- 窄列表中的额度和积分不再逐字换行。Qoder 和 Windsurf 区分未知余额和零余额，Kiro 分别显示批量刷新的成功和失败数。工作台会说明切号和刷新失败的原因。
- 修复首次进入会话管理时无法同步的问题。实例记录同步、导入或导出失败时，可在原弹框中查看原因并重试。
- 在 API 服务的「客户端 Key」中使用「快速前往」后，选中的 Key 会保持可见，页面不再跳回顶部。
- 修复界面偏好文件带有 UTF-8 BOM 时，排序和筛选条件可能恢复默认值的问题。 [#4047](https://github.com/jlcodes99/cockpit-tools/issues/4047)
- 网络设置区分正在运行的端口与待保存的输入，修复端口占用误报和错误提示中的占位符残留。配置读取失败时可直接重试。
- 删除确认框中，焦点在「取消」时按回车不会再触发删除。Esc 只关闭当前一层弹框，隐藏的更新提示不会截获快捷键。编辑标签时取消可保留原标签，保存失败时保留草稿。
- 修复小窗口下页签、色盘和悬浮卡片操作被遮挡的问题。悬浮卡片随内容调整高度，关闭失败可重试。Grok CLI 和 Orca 的路径输入框与按钮会随窗口宽度调整位置。
- 通知打开时无需等待已读状态保存。离线时可查看已加载的通知和同一来源的 WebDAV 备份列表。回收站读取失败时会显示错误，避免误报为空。
- 修复 macOS 锁屏或应用在后台时，窗口已经加载却仍提示启动超时的问题。
- 升级后的版本提示优先使用已保存的界面语言，避免系统设置读取较慢时短暂显示错误语言。 [#3964](https://github.com/jlcodes99/cockpit-tools/issues/3964)

## [1.6.9] - 2026-12-25

### 新增

- 默认 Codex 桌面实例的指定会话可选择等待原账号额度恢复后续跑。默认关闭，只续跑刷新额度时观察到、因额度耗尽中断且账号和工作区仍匹配的那一轮。续跑弹框的正文可滚动，保存和取消按钮固定在底部。 [#3989](https://github.com/jlcodes99/cockpit-tools/pull/3989)
- Antigravity 账号总览可为本机原生 API 服务创建、复制和撤销独立密钥。该密钥仅可访问号池内的 Antigravity ACP 模型，沿用现有网关地址。 [#3987](https://github.com/jlcodes99/cockpit-tools/pull/3987)
- 使用 Responses 协议的模型供应商可手动声明支持工具搜索或代码模式。默认自动识别，账号池也可按模型设置。 [#4007](https://github.com/jlcodes99/cockpit-tools/issues/4007)
- 在 Claude Desktop 和 Claude Code 登录前，可手动查询本次检测请求的出口 IP、地区和时间。查询失败仍可继续登录。 [#3978](https://github.com/jlcodes99/cockpit-tools/issues/3978)
- 在 Codex 账号备注中可设置本地昵称。卡片、列表和紧凑视图可同时显示昵称与邮箱，也可按昵称搜索。 [#3968](https://github.com/jlcodes99/cockpit-tools/issues/3968)
- 点击 Codex 鹈鹕测试结果中的账号即可打开详情，直接将该账号加入或移出 API 服务。单账号结果会展开显示回复和评分，多账号按窗口宽度并排比较。 [#3946](https://github.com/jlcodes99/cockpit-tools/issues/3946)
- Windows 默认 Codex 实例使用本地 API 服务时，可沿用已启用的 WSL 同步设置，在后台同步指定目录的登录和连接配置。停用服务时会恢复仍由应用管理的配置。 [#3741](https://github.com/jlcodes99/cockpit-tools/issues/3741)
- Antigravity 粘贴 RT、批量文本或导入 JSON 文件时，自动识别每个账号的旧版或统一授权，无需手动选择。 [#3966](https://github.com/jlcodes99/cockpit-tools/issues/3966)
- Codex 自动切号可优先选择有可用重置卡或无可用重置卡的账号。排序会排除已使用和已知到期的卡片，不改变切号条件。 [#3980](https://github.com/jlcodes99/cockpit-tools/pull/3980)
- WorkBuddy 账号可按总剩余积分、各类积分余额、名称及创建、切换、刷新时间排序。选择自定义顺序后，可直接拖动卡片或列表行，也可在排序弹框中跨页调整。

### 变更

- macOS 主窗口最小化、隐藏或收起到托盘时暂停相关轮询，重新显示后恢复。退出时更早释放网页视图。 [#3944](https://github.com/jlcodes99/cockpit-tools/pull/3944)
- WorkBuddy 暂时无法获取模型配置时，会提供重试时间，并区分模型缺失和未激活。 [#4005](https://github.com/jlcodes99/cockpit-tools/issues/4005)
- 本地日志会隐藏常见凭据和 OAuth 回调参数。开发版授权诊断仅保留令牌声明中的时间字段，省略原始响应文本。 [#3948](https://github.com/jlcodes99/cockpit-tools/issues/3948)
- Codex 额度趋势分开显示单号历史和账号池估算，标明参与计算的 Codex 账号数。指标突出数值，周数与时间轴跟随界面语言。
- 窄窗口下，Codex 账号总览将次要操作收入“更多”，多开实例保留启动与编辑入口。WorkBuddy 卡片对齐积分，列表可点开明细。T3 Code 和 Orca 按模型并排显示短周期与周额度。
- Claude 登录页将账号名移到登录操作旁，展开缓存区可查看卸载选项。MCP 和技能列表保留长名称的首尾，更新记录和 TraeWork 空状态改进了小窗口排版。
- Codex 账号池总览可缩放、拖动查看近 24 小时的额度曲线、建议周保留量、短周期回涨和未来 1 至 8 周的日均额度估算。账号按等权计算，缺少采样的时段留空。已暂停的成员不计入号池统计，仍可查看单号历史。 [#3919](https://github.com/jlcodes99/cockpit-tools/issues/3919)
- 代理内核退出日志按隧道记录运行时长、停止请求和退出状态，帮助区分主动停止与端口占用、权限不足等异常。 [#3961](https://github.com/jlcodes99/cockpit-tools/issues/3961)
- Windows 主窗口的渲染进程因内存不足等原因退出时，应用会记录诊断信息并尝试重新加载页面。为避免循环刷新，每个窗口每分钟最多自动重载一次。切换页面时及时释放事件监听，批量刷新额度时分批处理，降低内存峰值。 [#3977](https://github.com/jlcodes99/cockpit-tools/issues/3977)
- 设置、MCP 和技能页面的开关样式与操作反馈更一致。 [#3942](https://github.com/jlcodes99/cockpit-tools/pull/3942)
- Codex API Key 账号和模型供应商的 Token 用量单位跟随界面语言显示。 [#3970](https://github.com/jlcodes99/cockpit-tools/pull/3970)
- 更新记录、新版本提示和升级完成弹框现已支持 Markdown 排版，点击 PR 或 Issue 链接即可在默认浏览器中打开。

### 修复

- Codex API 号池会单独显示「待确认」数量。来源账号或额度暂未更新时，详情会说明可用数与总数的差额。异常列表中没有自定义名称的 Antigravity 账号会按当前隐私设置显示邮箱，长邮箱不再挤走右侧操作。
- 修复 Codex 混合账号池中，未指定模型的通用 Responses 渠道导致官方模型关闭工具搜索、首轮会话载入大量工具定义的问题。同一供应商有多把密钥时，修改工具设置会保留该账号原有的模型范围，也不会覆盖其他密钥的模型和工具设置。 [#3996](https://github.com/jlcodes99/cockpit-tools/issues/3996)
- Codex 会话中已有完整结果的 MCP 工具调用可随历史一起切号，不会再次执行。仍需审批或等待结果的调用保留在原会话。 [#3973](https://github.com/jlcodes99/cockpit-tools/issues/3973)
- 恢复缺失的 Codex 会话时，如果两份历史记录只有末尾新增的内容不同，会优先使用较完整的一份。 [#3956](https://github.com/jlcodes99/cockpit-tools/issues/3956)
- 部分导入的 Codex 账号缺少工作区编号时，可依据同一邮箱的官方用量响应查询 Skydive 额度。 [#3945](https://github.com/jlcodes99/cockpit-tools/issues/3945)
- 修复同一账号在 WorkBuddy 桌面端仍使用较旧凭据时，Cockpit 可能跳过较新独立登录续期的问题。 [#4001](https://github.com/jlcodes99/cockpit-tools/issues/4001)
- 修复 macOS 上 Antigravity 桌面版用量可能漏记的问题。桌面版与 IDE 同时运行时会核对各自绑定的账号。额度校准和会话用量采用相同的归属规则，无法区分时保留未归属状态。 [#4000](https://github.com/jlcodes99/cockpit-tools/pull/4000)
- 修复在 Antigravity 会话用量、配额容量测算和账号总览之间切换时，表格滚动条变化可能导致页面空白的问题。
- Antigravity 配额测算按所选时段显示统计范围。刷新最近 7、14 或 30 天的数据时会更新截止时间，自定义日期保持不变。没有缓存样本时不再显示 90% 的实测命中率。
- Antigravity SSH 切号会按远端正在使用的登录方式处理凭据，避免改写无效旧文件。其他模式遗留的标记不再干扰正常切号。 [#4004](https://github.com/jlcodes99/cockpit-tools/pull/4004)
- 修复了 macOS 上账号页面右侧可能并排出现两条滚动条的问题。
- 修复 Codex 账号详情暂时不可读时丢失列表和当前账号的问题。不同资料目录不再互相搬移旧账号文件，刷新余额也会保留刚编辑的名称和标签。
- 修复独立 CLI 按邮箱切号时可能选错工作空间、部分配置写入失败后登录状态不一致的问题。切号保留桌面端设置，SSH 环境里的鹈鹕测试预览会标明并使用远端目标。
- 批量导出时显示已导出、排除和未读到的账号，可保留成功项并只重试失败项。多个平台的批量删除支持中断恢复，修改标签不再用旧账号信息覆盖新凭据。
- 修复 WorkBuddy 掉线后可能误选会话来源的问题。切号失败时会恢复本次迁移的会话，保留后续编辑。自定义排序保存失败可单独重试。
- 修复 WSL 同一账号续期后无法停用 API 服务的问题。接管会对齐现有登录方式，写入中断后可恢复，并保留自行修改的配置。
- 仪表盘区分账号读取中、失败和空列表。个别平台响应慢时，其他平台仍能加载和保存偏好。Codex 昵称显示和搜索不再重复解析昵称表。
- 修复已使用或待处理的重置卡被计作可用的问题。号池历史按周期独立显示，读取失败时可以只重试缺失的账号。
- 开启“隐藏邮箱”后，添加账号弹框里的快捷验证码默认遮住账号和动态码。可临时查看当前记录，隐藏时也能直接复制验证码。
- Antigravity 导入 JSON 格式有误时，提示跟随界面语言，并标明解析出错的行列位置。
- 仪表盘的 Codex API 服务卡片显示实际运行状态和成员数，包含暂停成员，总账号数不会重复累计。Codex 总览分组按可见账号计数。
- 修复 Codex 网格视图中 API 服务卡片底部留白过多的问题，操作栏与同排账号卡片对齐。 [#3999](https://github.com/jlcodes99/cockpit-tools/issues/3999)
- 修复账号列表操作列遮挡配额的问题。添加账号引导在空间足够时优先悬浮在工具栏上方，账号列表保持原位。
- 修复 Codex 多智能体工具改名后历史调用和指定工具不匹配引起的 400 错误，保留独立的同名工具。 [#3988](https://github.com/jlcodes99/cockpit-tools/issues/3988) [#3993](https://github.com/jlcodes99/cockpit-tools/pull/3993)
- 修复重启时旧的语言同步记录或较慢完成的语言加载可能覆盖当前选择的问题。Codex 账号修复和进程探测的部分日志也改用英文事件名。 [#3964](https://github.com/jlcodes99/cockpit-tools/issues/3964)
- 修复切换 CodeBuddy 国内版账号时遗漏当前用户及企业授权字段的问题。企业账号刷新和查询账号时会携带相应的租户信息。 [#3930](https://github.com/jlcodes99/cockpit-tools/issues/3930)
- 修复 Codex 和 Antigravity 账号总览切换到列表或紧凑视图后跳回卡片的问题。偏好保存失败时会保留当前视图并提示重试。 [#3984](https://github.com/jlcodes99/cockpit-tools/issues/3984)
- 修复 Codex 使用 Chat Completions 上游时，多轮工具调用可能在续写时中断的问题。连接仍保有完整记录时，可以继续同一账号的对话。 [#3958](https://github.com/jlcodes99/cockpit-tools/pull/3958) [#3952](https://github.com/jlcodes99/cockpit-tools/issues/3952)
- 修复 Codex 会话包含跨线程委托记录时，切换到 Antigravity Gemini 或 WorkBuddy 模型可能返回 400 的问题。 [#3986](https://github.com/jlcodes99/cockpit-tools/issues/3986)
- Windows 上通过 Cockpit 启动 Codex 时，Computer Use 插件更新或重写配置后会重新应用当前实例的代理。切换或关闭代理后再次启动，会清理先前由 Cockpit 写入的配置。 [#3972](https://github.com/jlcodes99/cockpit-tools/pull/3972) [#3963](https://github.com/jlcodes99/cockpit-tools/issues/3963)
- 开启切号共享会话后，WorkBuddy 掉线且主登录文件缺失时，可从同一实例的登录备份识别上个账号，恢复其本地会话。 [#3817](https://github.com/jlcodes99/cockpit-tools/pull/3817)
- 修复 WorkBuddy AI 在 macOS 上启动时可能遗漏代理设置的问题，分别保留 HTTP、HTTPS 和其他协议的代理地址。 [#3975](https://github.com/jlcodes99/cockpit-tools/pull/3975)
- 在同一实例内直接切换 Codex 账号时，会向匹配的本地分区补入缺失项目，保留已有分组、顺序和置顶。 [#3982](https://github.com/jlcodes99/cockpit-tools/pull/3982)
- 修复 Codex API 在路由提示变化导致 WebSocket 重连后，回传工具结果时可能提示上次响应 ID 无效的问题。 [#3983](https://github.com/jlcodes99/cockpit-tools/pull/3983)
- 修复 WorkBuddy 处理 Codex 定时任务及手动重试时因缺少调用 ID 报错的问题，同时支持新版定时任务记录格式。 [#3974](https://github.com/jlcodes99/cockpit-tools/pull/3974) [#3981](https://github.com/jlcodes99/cockpit-tools/pull/3981)
- 修复 Codex API 搜索工具兼容问题。ChatGPT 路由可识别独立的 `web.run`，上游明确拒绝 `indexed_web_access` 时会移除该字段重试。 [#3959](https://github.com/jlcodes99/cockpit-tools/pull/3959) [#3976](https://github.com/jlcodes99/cockpit-tools/pull/3976)
- 修复 Windows 构建中的脚本换行符可能导致 SSH 远端切号失败的问题。 [#3965](https://github.com/jlcodes99/cockpit-tools/pull/3965)

## [1.6.8] - 2026-12-23

### 修复

- 修复因 [#3928](https://github.com/jlcodes99/cockpit-tools/pull/3928) 新增本机／SSH 环境切换入口后，经典侧栏自适应缩放算法漏算入口高度，在部分窗口尺寸下陷入无限循环并导致应用崩溃（React 错误 #185）的问题。若自动缩放异常，侧栏会停止调整并允许滚动，菜单仍可正常使用。

## [1.6.7] - 2026-12-23

### 新增

- 可从侧栏切换到 SSH 远端环境，管理远端 Codex、Claude Code 和 Antigravity 账号。远端多文件切号会在写入前校验整批文件，写入失败时尝试恢复原文件。 [#3928](https://github.com/jlcodes99/cockpit-tools/pull/3928)
- Codex 的 AIGROW 预设新增 GPT-6.3 Astra，原默认模型保持不变。 [#3917](https://github.com/jlcodes99/cockpit-tools/pull/3917)
- Antigravity 用量统计可选择保留已删除会话的统计数据，默认关闭。 [#3904](https://github.com/jlcodes99/cockpit-tools/issues/3904)
- Codex 会话修复支持预览旧备份中的本地置顶记录，关闭所选实例后可按需恢复。 [#3763](https://github.com/jlcodes99/cockpit-tools/issues/3763)
- Codex 桌面实例可选择在本地 API 订阅账号池额度恢复后，向因额度耗尽中断的会话发送一次续跑提示。仅在实例运行期间生效，默认关闭。 [#3857](https://github.com/jlcodes99/cockpit-tools/issues/3857)
- Codex 额度历史新增账号池总览，可查看近 24 小时的短周期和周额度、周额度建议保留量、下次重置时间及未来最多 8 周的周期和到期预测。 [#3919](https://github.com/jlcodes99/cockpit-tools/issues/3919)
- Codex 桌面状态栏可显示本地网关记录的最近一次成功请求首响耗时。 [#3632](https://github.com/jlcodes99/cockpit-tools/issues/3632)
- Claude Desktop 账号卡片和列表显示订阅状态，以及可用的续费、到期或付款失败信息。 [#3925](https://github.com/jlcodes99/cockpit-tools/pull/3925)
- 代理、两步验证、MCP 和技能管理页面采用与设置页一致的入场动画。 [#3926](https://github.com/jlcodes99/cockpit-tools/pull/3926)
- Codex 账号标签与分组可通过 `cockpit-cli` 及其 MCP 服务管理。新增的 `account tags` 与 `account group add|remove|move` 命令通过现有自动化协议提供标签更新、分组列表和成员变更，能力标识为 `codex_account_organization_v1`。 [#3927](https://github.com/jlcodes99/cockpit-tools/pull/3927)
- Codex 模型指纹测试支持通过 `cockpit-cli` 及其 MCP 服务发起。`pelican start --mode fingerprint` 支持图片题面、差分分词器探测和已保存的模型供应商目标；`pelican providers` 列出可用供应商目标及模型清单，不返回密钥。指纹相关操作需要新版桌面端声明 `pelican_fingerprint_v1` 能力。 [#3939](https://github.com/jlcodes99/cockpit-tools/pull/3939)
- Antigravity 添加账号和重新授权时默认使用「统一授权（推荐）」，也可手动选择「旧版授权（兼容模式）」。旧版登录成功后先保存账号，再后台查询额度。需要验证时，账号上会显示验证提示。 [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870)
- 统一授权失败后可手动尝试旧版授权。账号卡片和列表不再标注授权版本。官方 agy 查不到额度时，可在「额度查询方式」中查看风险并为单个账号启用 Token 直查，随时可切回官方 CLI。直查违反 Antigravity 服务条款第 6 条，可能导致访问权限暂停。
- Antigravity 将邮箱和备注移到独立的「待授权账号」页签，Google 授权页只需填写授权码。为已有账号授权时，邮箱会以只读文本显示，支持复制。
- Antigravity 统一授权和旧版授权都可直接复制授权链接，在任意浏览器中登录后粘贴授权码。
- Antigravity 偶发刷新失败时保留上次额度和成功时间，手动刷新仅短暂提示，自动刷新不打扰。可从额度详情查看错误。地区限制、账号验证和 CLI 安装或升级问题仍单独提示。
- 授权失败弹窗直接显示 CLI 错误原文，保留复制和验证入口。直查方式统一标为「Token 直查（风险）」。

### 修复

- 修复 Codex 账号测智重复显示推理强度选项的问题。从账号或供应商入口新建测试时，不再带入上次从另一入口选择的目标。 [#3936](https://github.com/jlcodes99/cockpit-tools/pull/3936)
- 代理、MCP 和技能管理页面统一按钮样式与字体，键盘操作时更容易看清焦点。 [#3941](https://github.com/jlcodes99/cockpit-tools/pull/3941)
- 修复 WorkBuddy AI 启动时部分网络请求绕过已绑定账号代理的问题。 [#3934](https://github.com/jlcodes99/cockpit-tools/issues/3934)
- Antigravity 唤醒在登录或创建会话时遇到特定的无浏览器认证错误，会尝试刷新额度并重试一次。已发送的提示不会重发。 [#3937](https://github.com/jlcodes99/cockpit-tools/issues/3937)
- 本地 API 服务支持新版 Codex 语音聊天使用的 Realtime V3 WebSocket 握手，保留原有语音连接方式。 [#3933](https://github.com/jlcodes99/cockpit-tools/issues/3933)
- 修复 Skydive 额度少量消耗后因四舍五入仍显示 100% 的问题。 [#3940](https://github.com/jlcodes99/cockpit-tools/issues/3940)
- 修复 Windows 未安装 Antigravity 桌面版时，后台每隔几秒就启动 PowerShell 查找安装路径的问题。版本检测和窗口定位也统一隐藏 PowerShell 窗口。 [#3938](https://github.com/jlcodes99/cockpit-tools/issues/3938)
- Codex 启动时，自动修复历史会话失败会显示警告并继续启动。上次本地项目恢复未完成时，自动修复会跳过写入，保留恢复记录和备份。
- 修复 Codex API 混合账号池投影模型能力时丢失 GPT-6.3 Astra 音频输入的问题。 [#3914](https://github.com/jlcodes99/cockpit-tools/issues/3914)
- 手动指定供应商时，若模型未保存到账号目录，会明确提示检查模型配置。 [#3916](https://github.com/jlcodes99/cockpit-tools/issues/3916)
- 修复 WorkBuddy 已返回密钥但子进程仍占用输出管道时出现的读取超时。 [#3813](https://github.com/jlcodes99/cockpit-tools/issues/3813)
- 修复 Codex 使用绑定 OAuth 账号的 API 服务时，编辑器加载较晚或客户端更新后原生 Tab 预测不显示的问题。 [#3915](https://github.com/jlcodes99/cockpit-tools/pull/3915) [#3943](https://github.com/jlcodes99/cockpit-tools/pull/3943)
- Codex 配额查询收到可恢复的 401 错误时会刷新凭据并重试一次。账号恢复后，卡片会清除过期的刷新失败提示。 [#3913](https://github.com/jlcodes99/cockpit-tools/pull/3913)
- Claude Desktop 明确拒绝登录时，账号会显示登录失效并从推荐切换列表中排除。 [#3924](https://github.com/jlcodes99/cockpit-tools/pull/3924)
- 侧栏左上角恢复蓝绿渐变底的白色火箭，关于页改用应用图标。 [#3923](https://github.com/jlcodes99/cockpit-tools/pull/3923)
- Antigravity 授权和额度查询能识别更多格式的 Google 验证链接，可直接打开或复制链接。

## [1.6.6] - 2026-12-22

### 新增

- Codex 自动切号可按套餐顺序、到期日和剩余额度自定义优先级。未设置时沿用原有策略。 [#3887](https://github.com/jlcodes99/cockpit-tools/issues/3887)
- Codex 账号编辑支持单独设置短周期和每周自动切号阈值。设为 0% 时用完再切，也可恢复跟随全局。 [#3826](https://github.com/jlcodes99/cockpit-tools/issues/3826)
- Codex 账号卡片、列表和启动预览可查看 Skydive 剩余额度、重置倒计时和具体重置时间，试用额度会标注「试用」。 [#3900](https://github.com/jlcodes99/cockpit-tools/pull/3900)
- 可在 Codex 多开实例页面为账号设置本地显示名称，选择账号时可同时查看套餐。 [#3787](https://github.com/jlcodes99/cockpit-tools/pull/3787)
- Codex 账号测智新增 Dubias 模型指纹检测，可对比模型的响应特征。 [#3856](https://github.com/jlcodes99/cockpit-tools/pull/3856)
- Antigravity 支持估算 Pro 和 Ultra 额度容量、查看共享额度池明细，并按账号和自选时间范围查看用量。 [#3884](https://github.com/jlcodes99/cockpit-tools/pull/3884)
- macOS 上切换 Antigravity 账号时，可同步更新通过 SSH 连接的远程 Linux 主机。 [#3875](https://github.com/jlcodes99/cockpit-tools/pull/3875)
- Antigravity 支持与 agy-powertools 手动双向同步账号，也可在设置中开启自动同步。 [#3715](https://github.com/jlcodes99/cockpit-tools/pull/3715)
- 切换 Antigravity 账号时可同步更新 T3 Code。Team 和企业账号不支持查询额度时会显示说明。 [#3844](https://github.com/jlcodes99/cockpit-tools/pull/3844)
- 设置页将外观和平台配置拆分为独立标签页。平台设置按侧边栏顺序排列，其余平台跟在后面。 [#3848](https://github.com/jlcodes99/cockpit-tools/pull/3848)
- Windows 标题栏和窗口控制按钮跟随应用主题。 [#3766](https://github.com/jlcodes99/cockpit-tools/pull/3766)
- WorkBuddy 国际版在账号卡片和列表显示官方返回的每日额度重置时间，并与套餐续期和赠送积分到期时间区分。 [#3832](https://github.com/jlcodes99/cockpit-tools/issues/3832)
- macOS 14 及以上支持通过代理打开 Codex 内置无痕授权窗口。重新授权时默认沿用该账号的生效出口。 [#3860](https://github.com/jlcodes99/cockpit-tools/issues/3860)
- Codex API 服务可为兼容的 Chat 上游启用客户端工具搜索，减少首轮发送的工具定义。默认关闭。 [#3869](https://github.com/jlcodes99/cockpit-tools/issues/3869)
- Codex 支持按实例恢复默认配置、撤销上次恢复和切换 WebSocket 传输，可从维护与诊断工具、设置或实例编辑页操作。
- Codex 快捷设置中可直接打开当前 `config.toml` 所在的目录。
- **Codex 账号测智** 支持通过 `cockpit-cli` 及其 MCP 服务发起、查看和停止测试。新增的 `pelican` 命令复用桌面端已有测试流程，并消耗所选账号额度。 [#3841](https://github.com/jlcodes99/cockpit-tools/pull/3841)
- Codex 按额度重置唤醒时，可为手动选择的多个账号设置顺序和间隔。首个账号额度重置后依次唤醒，支持查看进度和中止本轮。检查结束后立即释放任务锁，避免手动执行时误报任务仍在运行。 [#3853](https://github.com/jlcodes99/cockpit-tools/pull/3853)
- Windows 用户可通过环境变量 `COCKPIT_CODEX_DESKTOP_CLI_PATH` 为默认 Codex 桌面实例指定本机 CLI，不影响多开实例和唤醒任务。 [#3854](https://github.com/jlcodes99/cockpit-tools/pull/3854)

### 变更

- Codex 切号时同步侧边栏的本地项目顺序和展开、折叠状态。
- Codex API 服务在文本或图片请求遇到账号限流、且已知恢复时间时，可等待后重新选择账号。最大重试间隔设为 10 秒及以上时，单次冷却等待窗口放宽至 5 分钟，仍受请求超时限制。 [#3879](https://github.com/jlcodes99/cockpit-tools/pull/3879)
- Codex API 服务现在能识别工具返回的内嵌音频。开启能力回退后，若 GPT-6.3 Astra 在执行前明确拒绝音频输入，可保留音频和工具结果，改用兼容账号重试。 [#3911](https://github.com/jlcodes99/cockpit-tools/pull/3911)
- Codex API 服务的长会话仅在当前 WebSocket 连接保有完整历史时，若本轮输出前遇到普通限流（429），自动调度可切换可用账号继续，并保留已完成的工具结果。手动指定的账号保持不变。
- 正式版构建优化了主程序体积，减少 Windows 启动时需要扫描的数据量。 [#3747](https://github.com/jlcodes99/cockpit-tools/pull/3747)
- 在常见问题中补充切号后找不到本地项目的排查方法，提示从 ChatGPT（Work）视图切回 Codex。 [#3671](https://github.com/jlcodes99/cockpit-tools/issues/3671)
- 侧栏左上角改用 Cockpit Tools 应用图标，保留原来的点击彩蛋。 [#3795](https://github.com/jlcodes99/cockpit-tools/issues/3795)

### 修复

- 修复 Codex 切号或修复会话可见性时，旧账号缓存可能把对话移回原项目或错误标为未分组的问题。主动移出项目的对话也会保留未分组状态。
- Codex 仅有一个账号或没有其他账号高于预警阈值时，不再弹出低额度切号提醒。 [#3906](https://github.com/jlcodes99/cockpit-tools/issues/3906)
- 修正 Gemini Teams Standard 和 Gemini Enterprise Standard 显示为 FREE 的问题，保留已返回的五小时额度。 [#3907](https://github.com/jlcodes99/cockpit-tools/issues/3907)
- 修复开启代理后 Codex 可能无法读取本机额度的问题。读取失败时保留上次可用数据，并区分账号刷新失败和最新统计读取失败。
- 修复 Codex 长对话压缩后编辑或重发消息时可能丢失工具和指令的问题。仅在确认压缩记录完整且整段历史完全重复时去重。 [#3896](https://github.com/jlcodes99/cockpit-tools/pull/3896) [#3911](https://github.com/jlcodes99/cockpit-tools/pull/3911)
- WorkBuddy 国内版新增账号和重新授权时使用桌面端的认证服务，只保存本次登录对应的账号资料。CodeBuddy CN 等待服务端返回账号资料后再保存。切号前接收客户端已续期的登录信息，避免刷新额度时把旧凭据写回。 [#3902](https://github.com/jlcodes99/cockpit-tools/issues/3902) [#3895](https://github.com/jlcodes99/cockpit-tools/issues/3895) [#3894](https://github.com/jlcodes99/cockpit-tools/issues/3894) [#3864](https://github.com/jlcodes99/cockpit-tools/issues/3864) [#3852](https://github.com/jlcodes99/cockpit-tools/issues/3852)
- WorkBuddy 国际版反复切号时复用同一设备、同一目录的本地项目，保留其他目录的同名项目和云端会话。 [#3831](https://github.com/jlcodes99/cockpit-tools/issues/3831)
- Antigravity 添加账号和重新授权各自使用独立的登录链接。重新授权沿用账号代理，网络错误和空授权码有单独提示。 [#3888](https://github.com/jlcodes99/cockpit-tools/issues/3888) [#3880](https://github.com/jlcodes99/cockpit-tools/issues/3880) [#3871](https://github.com/jlcodes99/cockpit-tools/issues/3871) [#3862](https://github.com/jlcodes99/cockpit-tools/issues/3862)
- macOS 上的 Codex 能识别残留锁中已退出或进程号被复用的写入进程。配置仍在使用时，提示会显示可确认的进程号和操作。 [#3903](https://github.com/jlcodes99/cockpit-tools/issues/3903)
- Codex 实例复制可定位移入归档或已压缩的会话文件。会话索引修复支持官方数据库迁移版本 10 和 11。 [#3893](https://github.com/jlcodes99/cockpit-tools/issues/3893) [#3905](https://github.com/jlcodes99/cockpit-tools/issues/3905)
- 本机缺少父会话文件时，Codex 用量统计也可识别有明确分叉信息的续写记录，只计入分叉后的新增用量。 [#3803](https://github.com/jlcodes99/cockpit-tools/issues/3803)
- Codex 批量续跑区分主会话和子智能体。已提交但尚未确认的会话会继续核对状态，避免重复发送。 [#3825](https://github.com/jlcodes99/cockpit-tools/issues/3825)
- Codex 页面刷新时如果移除了额度按钮，会在工具栏空间足够时自动恢复。 [#3719](https://github.com/jlcodes99/cockpit-tools/issues/3719)
- 带供应商前缀的 GPT 模型按实际路由使用匹配的模型指令，避免 Astra 沿用 Sol 指令。 [#3851](https://github.com/jlcodes99/cockpit-tools/issues/3851)
- 在已有 GPT 对话中切到 Gemini 时，Codex API 服务可沿用已确认的 WebSocket 历史。明确的上游模型不存在错误会记为失败。 [#3836](https://github.com/jlcodes99/cockpit-tools/issues/3836) [#3762](https://github.com/jlcodes99/cockpit-tools/issues/3762)
- Codex 使用 ACP 已报告的上下文容量时不再额外缩减 5%，并在发现容量后更新对应实例的模型目录。 [#3816](https://github.com/jlcodes99/cockpit-tools/issues/3816)
- Antigravity 和 WorkBuddy 的工具调用有分步用量时按步记账，中断时保留已记录部分。使用记录区分整轮结算、用量未知和实际为零。 [#3755](https://github.com/jlcodes99/cockpit-tools/issues/3755)
- Windows 下，使用托管代理启动 Codex 时，避免 Node 环境代理解析 SOCKS 地址导致客户端退出。默认和多开实例均生效，不修改系统环境变量。 [#3897](https://github.com/jlcodes99/cockpit-tools/issues/3897)
- 适配 Codex 26.1215 的 API Key 模型选择器，恢复兼容自定义供应商已声明的 Ultra 和持续模式选项。 [#3883](https://github.com/jlcodes99/cockpit-tools/issues/3883)
- Codex 续费后，过期的订阅明细不再覆盖同一工作区仍有效的权益日期。 [#3891](https://github.com/jlcodes99/cockpit-tools/issues/3891)
- Codex API 服务从 HTTP 切回 WebSocket 时，使用已确认的完整历史续接工具结果。无法安全恢复时提示重新提供完整输入。 [#3892](https://github.com/jlcodes99/cockpit-tools/issues/3892)
- Antigravity 账号检测和唤醒可识别官方 agy 以普通消息返回的账号停用通知，避免误报成功。 [#3819](https://github.com/jlcodes99/cockpit-tools/issues/3819)

## [1.6.5] - 2026-12-21

### 新增

- **Codex 唤醒**每次执行前都会刷新账号额度。定时、启动和手动唤醒都会自动跳过额度已用尽且没有可用积分的账号，并在执行结果和唤醒历史中显示“额度已用尽，已跳过”，不计为失败。 [#3782](https://github.com/jlcodes99/cockpit-tools/pull/3782) [#3721](https://github.com/jlcodes99/cockpit-tools/issues/3721)
- **Antigravity 用量统计**支持 Orca 隔离会话和跨盘存储目录，同一会话的迁移副本只统计一次。 [#3829](https://github.com/jlcodes99/cockpit-tools/pull/3829) [#3805](https://github.com/jlcodes99/cockpit-tools/issues/3805)
- **Antigravity** 的模型分组、用量统计和额度估算支持 Gemini Helium。 [#3797](https://github.com/jlcodes99/cockpit-tools/pull/3797) [#3798](https://github.com/jlcodes99/cockpit-tools/pull/3798) [#3799](https://github.com/jlcodes99/cockpit-tools/pull/3799)
- **Codex API 服务**在当前密钥仅使用兼容的原生 ChatGPT OAuth 账号时，支持远端上下文压缩 V2。 [#3859](https://github.com/jlcodes99/cockpit-tools/pull/3859)
- **Antigravity 支持复制错误信息和处理链接。** 授权、切号、配额查询和唤醒失败时，可查看并复制官方 agy 返回的错误原文。若 agy 提供验证或申诉链接，可单独复制，也可选择浏览器打开。 [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870) [#3871](https://github.com/jlcodes99/cockpit-tools/issues/3871)
- **Antigravity 支持就地重新授权。** 切号、启动、刷新额度或手动唤醒时，如果需要重新授权，可直接用原 Google 账号完成授权，随后自动继续刚才的操作。

### 变更

- Antigravity 用量趋势图支持键盘操作。切换统计目录时，保留仍有效的筛选条件，明细和会话列表回到第一页。 [#3830](https://github.com/jlcodes99/cockpit-tools/pull/3830)
- 更新公告可显示更多内容，最高 640 像素，小窗口内可滚动查看。 [#3835](https://github.com/jlcodes99/cockpit-tools/issues/3835)
- 设置中的路径和日志字体与应用保持一致。 [#3850](https://github.com/jlcodes99/cockpit-tools/pull/3850)
- Windows 便携版更新时直接提供新版便携 ZIP 下载，避免将另一份程序安装到本地应用目录。 [#3868](https://github.com/jlcodes99/cockpit-tools/issues/3868)
- **修复 Codex 和 T3 Code 使用 WorkBuddy 时凭据不同步的问题。** 查询积分不再触发定时续期。默认客户端运行时，由它负责当前账号的续期。已有 T3 Code 绑定会同步新凭据，正在对话的 ACP 实例等本轮结束后再重载。
- **修复 WorkBuddy 后台续期遗漏。** 积分查询按需续期，同一账号的并发刷新合并处理。续期前会核对默认客户端中同一账号和企业的更新凭据，减少重复续期。
- WorkBuddy 登录失效时，账号卡片和列表显示“登录已失效”，点击“重新授权”后可自行复制授权链接或在浏览器中打开。保留上次查询的积分并标明来源。
- 取消每个账号最多 10 个标签的限制，单个标签仍限 20 个字符。
- macOS 发版支持在本机并行编译 Apple Silicon 和 Intel 版本。两个版本分别完成签名、公证和校验后即可更新。

### 修复

- **Antigravity 登录与切号**区分 agy 启动慢、版本检测失败和确实需要升级的情况。取消或超时后会清理登录进程，提交授权码后沿用同一个 agy。仅含邮箱和刷新令牌的 JSON 也会交给 agy 验证账号。 [#3865](https://github.com/jlcodes99/cockpit-tools/issues/3865) [#3862](https://github.com/jlcodes99/cockpit-tools/issues/3862) [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870)
- **Antigravity** 修复周额度耗尽时 5 小时额度提前恢复到 100% 的问题。 [#3828](https://github.com/jlcodes99/cockpit-tools/pull/3828)
- **Antigravity** 会话日志稍后补齐用量时，普通刷新即可更新统计。 [#3829](https://github.com/jlcodes99/cockpit-tools/pull/3829)
- **Codex 和 Antigravity** 的额度重置倒计时在关闭自动刷新或离线时仍会更新。 [#3818](https://github.com/jlcodes99/cockpit-tools/pull/3818)
- Codex 按额度重置唤醒时，会等到该账号其他已耗尽的额度窗口也恢复。 [#3838](https://github.com/jlcodes99/cockpit-tools/pull/3838)
- **Codex API 服务**切换混合路由后保留账号池的模型清单、默认模型和单模型设置。 [#3820](https://github.com/jlcodes99/cockpit-tools/pull/3820) [#3796](https://github.com/jlcodes99/cockpit-tools/issues/3796)
- **Codex API 服务**排除同名第三方模型后，符合条件的官方路由可恢复工具搜索。 [#3807](https://github.com/jlcodes99/cockpit-tools/pull/3807) [#3806](https://github.com/jlcodes99/cockpit-tools/issues/3806)
- ACP 工具描述错误会指出具体字段和长度或类型。 [#3790](https://github.com/jlcodes99/cockpit-tools/pull/3790) [#3784](https://github.com/jlcodes99/cockpit-tools/issues/3784)
- **Codex 桌面端**修复部分新版在 API Key 模式下开启原生 Tab 预测后不显示建议的问题。 [#3843](https://github.com/jlcodes99/cockpit-tools/pull/3843)
- **CodeBuddy CN** 支持识别 macOS 更名后的 WorkBuddy Code CN。修复后台漏续期的问题，查询额度时复用有效登录，同时刷新同一账号时只续期一次。 [#3852](https://github.com/jlcodes99/cockpit-tools/issues/3852) [#3864](https://github.com/jlcodes99/cockpit-tools/issues/3864)
- **Windows** 修复缺少 VC++ 运行库时程序无法启动的问题。 [#3788](https://github.com/jlcodes99/cockpit-tools/pull/3788)
- **Windows** 修复并发启动时打开多个实例的问题。 [#3812](https://github.com/jlcodes99/cockpit-tools/pull/3812) [#3810](https://github.com/jlcodes99/cockpit-tools/issues/3810)
- **Windows** 修复还原窗口时侧栏重复展开的问题。 [#3849](https://github.com/jlcodes99/cockpit-tools/pull/3849)
- **Windows** 修复系统退出时偶发崩溃的问题。 [#3811](https://github.com/jlcodes99/cockpit-tools/pull/3811) [#3809](https://github.com/jlcodes99/cockpit-tools/issues/3809)
- **Windows** 应用内更新会等待旧程序释放文件。 [#3847](https://github.com/jlcodes99/cockpit-tools/pull/3847)
- **Linux** 非托管安装使用手动下载，避免被当作 AppImage 覆盖。更新安装失败后可重新下载，不再误报已就绪。 [#3867](https://github.com/jlcodes99/cockpit-tools/pull/3867) [#3866](https://github.com/jlcodes99/cockpit-tools/issues/3866)
- 设置中关闭 WebSocket 服务并重启应用后，不再继续监听本地端口或保留旧服务状态文件。 [#3861](https://github.com/jlcodes99/cockpit-tools/issues/3861)
- **Codex API 服务** 修复开启图像生成时，默认受管配置会隐藏客户端内置生图工具的问题。 [#3840](https://github.com/jlcodes99/cockpit-tools/issues/3840)
- **Codex API 服务** 配置多个独立账号池和 API Key 时，生图与修图请求严格限制在当前 API Key 绑定的账号池内，不再串用其他池的账号。 [#3791](https://github.com/jlcodes99/cockpit-tools/issues/3791)
- **Codex API 服务** WebSocket 分块预加载遇到累计音频超限等明确输入拒绝时，直接向客户端返回具体错误原因，避免被当作连接故障重复重连。 [#3855](https://github.com/jlcodes99/cockpit-tools/issues/3855)
- **Codex** 修复新版桌面端在新建空白对话发送首条消息前，无法通过底栏额度胶囊预选账号的问题。 [#3824](https://github.com/jlcodes99/cockpit-tools/issues/3824)

## [1.6.4] - 2026-12-21

### 新增

- **Antigravity 全面接入官方 agy CLI。** 授权登录、凭据续期、额度和套餐查询、账号检测及唤醒任务均通过 agy 完成，Cockpit 不再直接使用 Token 调用这些服务。已有唤醒任务无需重建。
- **Antigravity 兼容已有账号。** 标准授权和统一授权仍有效且权限足够时，升级后无需重新授权。新增个人和团队账号统一通过 Google 登录，粘贴浏览器显示的授权码即可完成授权。
- **Antigravity 修复登录失效问题。** 统一授权在临近到期或已到期时均可正常续期。macOS 和 Windows 切号时按官方客户端的存储规则更新登录凭据，减少重启后再次要求登录的情况。
- **Antigravity 优化错误提示。** 授权、导入或切号失败时，统一在弹框中说明原因和处理方法。
- **Antigravity 支持检测 agy 版本并一键安装或升级。** 统一授权和续期需要 agy v1.5.28+，额度查询需要 agy v1.5.22+。切号和启动需要 Antigravity Desktop 2.42.0+ 或 Antigravity IDE 2.7.0+。
- Codex API 服务新增本机大请求队列，默认关闭。可在「账号 → 调度选项」开启，为原生 HTTP Responses 请求（含 compact）排队。开启后可查看排队状态，调整排队门槛、并发上传上限、最长排队时间和故障恢复时长。大请求排队时，小请求仍可发送。

### 变更

- 桌面更新按平台陆续开放。对应安装包通过验证后，即可检查到更新，无需等待其他平台。
- Codex 保存长对话的续聊历史时占用更少内存，单条过大的未完成记录不会再挤掉其他会话的恢复缓存。
- Astra 明确拒绝 Ultra 档位时，Codex 可在同一账号上改用 Max 重试。账号在执行前明确拒绝音频输入时，若会话可安全重放，Codex 可保留原始音频和图片，改用兼容的 Astra 账号继续请求。

## [1.6.3] - 2026-12-19

### 新增

- **Antigravity** 开启「切号时保留窗口」后，切换已运行的共享登录桌面端或 IDE 默认实例时，会尝试只重载目标客户端的后台服务。无法确认重载成功时提示手动重启。
- **Codex API 服务** 支持通过 `/v1/images/generations` 提交参考图和遮罩，支持标注图的原生图片服务还可以接收 `markup`。
- **Antigravity** 在 macOS 和 Windows 上新增脱敏切号日志，可按同一次操作追踪授权刷新、凭据写入和客户端启动结果。权限预设无法应用时，日志会区分策略限制和沙箱支持情况。
- **Antigravity** 可在通用设置或快捷设置中开启「仅通过 agy 查询额度」，默认关闭。开启后不再回退旧接口，查询失败保留上次额度，未返回套餐时保留上次已知套餐。
- **Codex** 支持按实例设置切号续跑时每个会话的就绪等待上限，可选 25 秒（默认）、60 秒或 120 秒。
- **Codex API 服务** 自动调度时，同优先级、同套餐且剩余额度相同的付费账号优先使用较早到期的订阅。
- **WorkBuddy AI** 支持手动签到、定时自动签到和查看签到记录。手动与自动签到同时触发时，同一账号只发送一次签到请求。

### 修复

- **Windows 版 Codex** 修复新版商店包中 ChatGPT 和 Skydive 共用一个程序文件，导致默认实例和多开实例无法启动的问题。
- **Antigravity** 默认 CLI 和 Orca 原生登录切号时同步更新当前统一登录凭据，避免桌面端仍读取旧账号。独立 CLI 继续使用自己的账号。
- **Codex API 服务** 分开显示 Chat 的进度说明与最终回答，保留多段回答间的分隔。修复工具返回的 JSON 文本被误认为图片的问题，兼容要求工具消息只能包含文本的 Chat 服务。
- **Codex API 服务** 上游仅返回推理内容时会报告空回答并保留用量。模型列表支持条件请求，减少账号轮换引起的重复下载。
- **Codex API 服务** 修复纯文本中转账号导致同名模型无法粘贴图片的问题。有可用的识图订阅账号时保留图片输入。禁用生图后会移除文本请求中的保留生图函数，保留其他工具和附件。
- **Gemini 和 WorkBuddy** 续接 Codex 会话时支持更长的工具描述，减少因描述过长导致的请求失败。
- **Codex** 修复 Windows 进程号被复用时旧锁可能阻止切号的问题。占用提示不再显示本地路径或误报另一个安装环境。
- **Antigravity（macOS 和 Windows）** 修复系统凭据读取超时或强制使用文件存储时，切号和导入可能读取旧账号的问题。Windows 多开实例会读写各自的统一登录文件，不影响主账号。
- **Antigravity** 个人授权和刷新优先使用本机桌面版本。切号会回读系统凭据，失败时回滚本次写入的桌面和 CLI 文件，并保护已识别的其他 OAuth 客户端凭据。
- 经典侧栏展开和收起时，图标、文字与主内容区的移动更平滑，支持系统的减少动态效果设置。
- **Codex** 修复退出登录后切号时 SSH 自动连接设置未生效的问题。恢复可匹配的 SSH 项目分组和缺失的本地会话置顶顺序，保留已清空的置顶列表。
- **Codex API 服务** 修复定时任务历史导致原账号额度耗尽后无法切换到备用账号的问题。
- **WorkBuddy 和 CodeBuddy 中国版** 恢复工具栏批量模型探测，可选择已勾选账号、当前账号或全部账号。
- 插件 WebSocket 的首选端口和备用端口均只接受本机连接。WSL 插件需能访问 Windows 回环地址。
- Google 授权会在账号保存后才显示成功，手动回调失败后可以重新尝试。
- Windows 启动过程中重复打开应用时不再重复创建主窗口。新版 WorkBuddy AI 切号时能正确找到读取密钥的程序。
- Linux 托盘图标不再受其他 Tauri 应用退出影响。AppImage 启动系统终端时会排除随包附带的动态库路径。
- WorkBuddy 不再将内部压缩摘要显示为回答。Gemini 子代理中断后收到同一轮追加消息时，可在历史匹配后继续执行。ACP 中断时保留已收到的用量。
- 修复 MiniMax Code 签到请求签名问题，避免签到结果不明时重复提交。
- Codex 旧刷新请求不再覆盖新的重置额度。Antigravity 启用额度重置唤醒后，快捷设置和通用设置显示一致的刷新间隔。
- **Codex** 保留 GPT-6.3 Astra 的真实模型 ID，自动修复旧供应商目录中的错误别名，避免编辑账号、同步供应商或解除 OAuth 绑定后直连请求发往错误模型。
- **Antigravity** 改进统一登录凭据的读写与切号校验。外部工具切换共享账号后，账号列表和浮窗会同步更新。连续切号时，Orca 会按最新选择同步。
- **Codex** 修复部分新版桌面端不显示 Fast 菜单的问题。重写未变化的登录凭据时保留登录信息，避免旧凭据在重复读取后覆盖当前登录。
- **Codex API 服务** 兼容流式响应中为空的函数调用，减少长对话和图片编辑重试时的内存复制。过载日志会区分上游错误状态与重试提示。
- 隐藏主窗口时，暂停 Codex API 状态和账号用量的定时界面刷新，后台服务继续运行。
- **Codex API 服务** 中，当前对话指定的账号被移出该 API Key 的账号池后，下一条消息或定时任务会恢复自动选择，在授权范围内使用支持当前模型的其他可用账号。

## [1.6.2] - 2026-12-15

### 新增

- 首次进入各平台的账号总览时，即使已有账号也会自动显示一次**新手引导**，依次标出添加账号、选择登录方式和切换或启动的位置。点击加号旁的问号可重看，也可从使用手册继续各平台的引导或关闭自动引导。
- Windows 上编辑 **Codex 独立实例** 时，可复制专属 WSL 命令，在 WSL 终端单独登录并使用隔离的 CLI 会话目录。桌面端的 WSL 连接保持原样。 [#3705](https://github.com/jlcodes99/cockpit-tools/issues/3705)
- **Antigravity CLI** 可使用所选账号独立启动，多账号可并行使用，各自保留配置和历史记录，不改变桌面端和默认 CLI 的登录。 [#3686](https://github.com/jlcodes99/cockpit-tools/pull/3686)
- **Codex API 服务** 新增升级检查脚本，可提前检查旧数据库是否需要重建，并在启动后确认本地模型接口已就绪。 [#3696](https://github.com/jlcodes99/cockpit-tools/pull/3696)

### 变更

- 开启**后台自动更新**后，下载进度在侧边栏显示。需要弹窗提醒时，下载完成后才提示重启。 [#3700](https://github.com/jlcodes99/cockpit-tools/issues/3700)
- **Antigravity 桌面端**切号时会说明「仅切号」和「切换并启动」对已打开客户端的影响，并提示项目列表为空时核对账号和实例。 [#3698](https://github.com/jlcodes99/cockpit-tools/issues/3698) [#3704](https://github.com/jlcodes99/cockpit-tools/issues/3704)
- **Codex** 新对话可在「额度与用量」中预选账号，首条消息就会使用所选账号。
- 补充 **Codex API 服务** 的 Responses 流式响应 ID 说明，解释输出开始前切换上游时如何处理新的创建事件。 [#3684](https://github.com/jlcodes99/cockpit-tools/issues/3684)

### 修复

- **Codex 自动快速修复**成功后，每个实例在后台保留最近 3 份可识别的自动修复备份。备份管理单列会话修复占用和可清理空间，专用清理操作保留手动备份和来源不明的旧备份。 [#3711](https://github.com/jlcodes99/cockpit-tools/issues/3711)
- 修复更新下载地址中的签名、校验或网络关键词干扰自动重试判断的问题。 [#3712](https://github.com/jlcodes99/cockpit-tools/pull/3712)
- Codex 仅展示 Antigravity 和 WorkBuddy 模型实际提供的推理档位。切换到 Orchestrator 等无可选档位的模型时，旧对话保留的推理档位不再导致发送失败。
- Mihomo 就绪后，代理管理空列表会提示添加代理，不再要求重复安装。优化了新手引导中自动引导开关的文字换行。
- **Codex 接入 Antigravity 或 WorkBuddy** 时，API 服务和独立实例会保留各账号、各模型实测的上下文窗口，避免重启后因历史记录变旧而回落到默认窗口，导致切换模型时过早压缩。
- **Codex** 长对话压缩遇到历史不匹配时，WorkBuddy 和 Antigravity 可用已配对的历史恢复摘要。切回 GPT 时，已完成的原生工具调用不再阻断新提问，工具参数和结果不会一并转发。 [#3699](https://github.com/jlcodes99/cockpit-tools/issues/3699)
- **Antigravity** 收到明确的服务条款停用错误时，即使仍能查到剩余额度，账号列表也会标明异常。 [#3701](https://github.com/jlcodes99/cockpit-tools/issues/3701)
- 修复 **2FA** 备份 JSON 和迁移二维码 SVG 在桌面端选择保存位置后导出失败的问题。 [#3707](https://github.com/jlcodes99/cockpit-tools/issues/3707)
- 修复 Windows 上部分 **Codex** 会话重新打开后无法复制到其他实例的问题。 [#3706](https://github.com/jlcodes99/cockpit-tools/issues/3706) [#3708](https://github.com/jlcodes99/cockpit-tools/pull/3708)
- **Codex** 多实例同步会跳过内容相同的会话，必要时只更新索引，避免重复备份和复制。 [#3709](https://github.com/jlcodes99/cockpit-tools/pull/3709)
- 主窗口隐藏或最小化时暂停滚动条扫描，释放排队等待扫描的旧页面元素，恢复窗口时再刷新。 [#3702](https://github.com/jlcodes99/cockpit-tools/issues/3702) [#3703](https://github.com/jlcodes99/cockpit-tools/pull/3703)
- 修复 **Codex 使用 Antigravity** 时定时任务启动即报错、同一对话手动续聊也失败的问题。即使两条消息之间插入了工具声明，手动续聊也不会再次触发未响应的定时消息。旧响应失效时，带工具声明的新提问仍可继续。
- **在 Codex 中使用 WorkBuddy 或 Antigravity** 时，切换模型后可继续使用带加密标记的协作工具和 Codex 的 `functions.exec` 工具。遇到不兼容的工具声明时，错误提示会标明相关工具和字段。 [#3697](https://github.com/jlcodes99/cockpit-tools/issues/3697)
- 修复 **Codex** 通过桌面桥接恢复历史会话时，部分请求仍沿用上一家供应商已移除的模型，导致模型显示为“自定义”的问题。 [#3666](https://github.com/jlcodes99/cockpit-tools/issues/3666)
- **Codex API 服务** 在找不到兼容的备用账号时，会说明当前协议不支持的能力。上游已明确拒绝工具时，保留原始错误和出错字段。 [#3627](https://github.com/jlcodes99/cockpit-tools/issues/3627)
- **Antigravity 在 Codex 中读取截图** 时，单个工具返回的文字和多张图片会一起交给模型，减少每步操作后等待补图的时间。设备操作优先使用 Codex 提供的工具。
- **在 Codex 中使用 Antigravity** 时，完全访问模式下的项目操作也由 Codex 执行。文件读取、搜索、编辑和命令执行可在聊天中展开查看。专属实例和本机 API 服务均沿用当前对话的权限设置。
- **Codex 输出速度** 修复了 WorkBuddy 和 Antigravity 多次调用工具后速度虚高的问题。整轮用量按各段生成时间合计计算，旧记录缺少对应计时时不再计入速度。
- **Codex 接入 Antigravity 和 WorkBuddy** 时，生成阶段按配置的流空闲超时等待，计划有变化时重新计时。长时间没有可见输出时显示等待状态，CLI 意外断开与响应超时分别提示。 [#3691](https://github.com/jlcodes99/cockpit-tools/issues/3691)
- 修复 **Windows** 上 WebView2 浏览器进程异常退出后，重新打开主窗口仍然黑屏的问题。 [#3695](https://github.com/jlcodes99/cockpit-tools/pull/3695) [#3694](https://github.com/jlcodes99/cockpit-tools/issues/3694)
- 修复 **代理管理** 测速时选到 UDP 不可用的端口，导致代理内核启动超时的问题。 [#3689](https://github.com/jlcodes99/cockpit-tools/pull/3689) [#3688](https://github.com/jlcodes99/cockpit-tools/issues/3688)
- 改善 **Claude Desktop** 额度静默刷新时部分请求返回 403 的问题。 [#3692](https://github.com/jlcodes99/cockpit-tools/pull/3692)
- 修复 **Codex API 服务** 将上游无有效输出、无用量且未说明原因的中断误报为非流式成功空回复的问题。 [#3685](https://github.com/jlcodes99/cockpit-tools/issues/3685)
- **Codex 请求详情** 在最后一次上游尝试与网关最终错误不一致时，分别显示两者的状态和错误码。 [#3693](https://github.com/jlcodes99/cockpit-tools/issues/3693)
- **Codex SSH 同步** 不再因已结束的报错会话一直等待空闲，其他会话仍在运行时继续等待。 [#3687](https://github.com/jlcodes99/cockpit-tools/pull/3687)

## [1.6.1] - 2026-12-14

### 新增

- **Codex** 可选择在任务进行时自动切号，倒计时期间可取消或改为等待空闲。可批量续跑本次切换中断的任务，并查看每个会话的恢复结果。默认关闭。 [#3664](https://github.com/jlcodes99/cockpit-tools/pull/3664) [#3662](https://github.com/jlcodes99/cockpit-tools/issues/3662)
- **Antigravity 自动切号和 Codex API 服务** 新增周额度更早重置的账号优先策略。 [#3648](https://github.com/jlcodes99/cockpit-tools/issues/3648)
- **Codex** 账号测智和唤醒预设新增 GPT-6.3 Astra。 [#3673](https://github.com/jlcodes99/cockpit-tools/issues/3673)

### 变更

- **Antigravity** 加快大量账号的排序速度。 [#3678](https://github.com/jlcodes99/cockpit-tools/pull/3678)
- **Antigravity** 会话用量的活跃热力图增加月份标记与键盘导航。 [#3679](https://github.com/jlcodes99/cockpit-tools/pull/3679)
- **WorkBuddy** 配额自动刷新和当前账号刷新间隔上限延长至 7 天。 [#3669](https://github.com/jlcodes99/cockpit-tools/issues/3669)
- **Codex 中的 WorkBuddy 和 Antigravity** 在处理多步骤任务时，会主动说明计划并汇报阶段性进展。简单问题或明确要求只给结果时直接回答。API 服务和专属实例均支持。

### 修复

- 修复 **WorkBuddy** 查看工具返回的图片时上下文用量可能异常增长的问题。 [#3682](https://github.com/jlcodes99/cockpit-tools/issues/3682)
- 修复 **Antigravity** 无法直接查看部分工具截图的问题。
- 改善 **Antigravity** 多步任务的上下文用量显示，减少续聊时沿用旧统计的情况。 [#3680](https://github.com/jlcodes99/cockpit-tools/issues/3680)
- 修复工具将整数参数以字符串返回时，**WorkBuddy 和 Antigravity** 可能中断当前对话的问题。
- 修复 **Codex** 向 WorkBuddy 和 Antigravity 的子智能体派发跨模型任务时可能收到 400 错误的问题。 [#3681](https://github.com/jlcodes99/cockpit-tools/issues/3681)
- 修复 **WorkBuddy 和 Antigravity** 可能拒绝带正则表达式或 URI 约束的工具定义的问题。 [#3667](https://github.com/jlcodes99/cockpit-tools/issues/3667)
- 修复 **T3 Code** 直连第三方 Responses 供应商时可能发送错误模型名的问题。 [#3674](https://github.com/jlcodes99/cockpit-tools/issues/3674)
- 改进 **Codex** 切换供应商后历史会话的模型选择。 [#3666](https://github.com/jlcodes99/cockpit-tools/issues/3666)
- 改善 **Codex** 切号后本地项目分组的恢复。 [#3671](https://github.com/jlcodes99/cockpit-tools/issues/3671)
- 修复 macOS 上部分新版 **Codex** 客户端主进程识别失败的问题。 [#3663](https://github.com/jlcodes99/cockpit-tools/pull/3663) [#3659](https://github.com/jlcodes99/cockpit-tools/issues/3659) [#3658](https://github.com/jlcodes99/cockpit-tools/issues/3658)
- 修复 **Codex** 账号分组变更后人数和筛选结果未及时刷新的问题。 [#3670](https://github.com/jlcodes99/cockpit-tools/pull/3670)
- 修复 **Antigravity** 旧配额记录混用五小时与周额度的问题。 [#3676](https://github.com/jlcodes99/cockpit-tools/pull/3676)
- 修复 **Antigravity** 在 Gemini 4 Neon 周额度重置后可能漏唤醒的问题。 [#3660](https://github.com/jlcodes99/cockpit-tools/pull/3660)
- 修复 **Antigravity** 会话用量同步后旧数据覆盖新结果的问题。 [#3677](https://github.com/jlcodes99/cockpit-tools/pull/3677)
- 改善 macOS 登录恢复时的启动流畅度。 [#3626](https://github.com/jlcodes99/cockpit-tools/pull/3626)
- 修复开发模式下通用设置自动保存失效的问题。 [#3665](https://github.com/jlcodes99/cockpit-tools/pull/3665)
- 修复 **2FA 验证码** 在部分参数无效时仍使用默认值生成验证码的问题。 [#3612](https://github.com/jlcodes99/cockpit-tools/pull/3612)
- **Windows** 通过 `.cmd` 或 `.bat` 启动 Antigravity CLI 时，刷新额度会重新检测 CLI 版本，避免升级后仍使用旧版本信息。 [#3643](https://github.com/jlcodes99/cockpit-tools/pull/3643)
- 修复 **Codex** 通过供应商网关使用 GPT-6.3 Astra 等模型时，上下文窗口可能缩至 128,000 并过早触发压缩的问题。
- **Codex** 拉取第三方 Chat 和 Responses 模型列表时会识别供应商声明的工具搜索能力。当某个模型的所有可用路由都支持工具搜索时，自动恢复按需加载工具。
- 修复 **WorkBuddy 和 Antigravity** 在 Codex 中将搜索到的工具误判为未知工具、导致对话中断的问题。
- 修复 **WorkBuddy** 在 Codex 中为子智能体指定模型时，可能导致整批并行任务被拒绝、续聊报 409 的问题。
- 修复 **API 服务** 重启后，Codex 中的 WorkBuddy 和 Antigravity 模型可能丢失原有工具配置、选中不支持的推理档位的问题。

## [1.6.0] - 2026-12-14

### 新增

- **Codex 桌面端和 CLI 可直接使用 Antigravity 账号或 WorkBuddy 个人账号**。默认实例和多开实例均支持，无需开启全局 API 服务。
- **切换平台后可在原对话中继续**。在 WorkBuddy 和 Antigravity 之间切换时，新模型会收到当前任务、近期回复和工具执行摘要，也可按需查阅原对话。同平台换号时优先恢复原会话。
- **Codex API 服务的共享账号池支持 Antigravity**。使用 Native Rust 模式时，可从 Codex 账号卡片直接添加 Antigravity 和 WorkBuddy 账号，也可手动添加符合条件的 Free 账号。
- **集中管理 MCP 服务和技能**。可对比多个客户端和实例的配置，批量启用服务或安装技能。同步前能查看同名配置的差异，以及哪些实例共用技能目录。
- **技能导入**支持本地目录、ZIP、技能市场和公开 GitHub 仓库。保存 MCP 或技能变更后，Cockpit 会通知已连接的 Codex 桌面端和 CLI 刷新配置，并提示哪些客户端需要手动刷新或新建会话。
- **新增 GPT-6.3 Astra 和 MiniMax-M4**。Codex 提供 Astra 模型和 API 价格。Claude Code 和 Codex 的国内版、国际版 MiniMax 预设均支持 M4，Codex 还支持向 M4 发送图片。 [#3573](https://github.com/jlcodes99/cockpit-tools/pull/3573)
- **按会话选号**。在桌面端「额度与用量」中查看上次使用的账号，为当前对话指定本地 Native Rust 账号池中的账号，或恢复自动选择。指定账号不可用时会提示，其他对话不受影响。
- **WorkBuddy 和 Antigravity 跟随当前 Codex 对话的权限设置**，专属实例和 API 服务均支持。审批模式下，文件和终端操作交由 Codex 处理。确认完全访问权限后，Antigravity 可直接在项目中执行工具。
- **Codex 桌面增强**在输入框底栏显示启动、换号、切换平台和恢复会话的进度及等待时间，提示不会写入对话。回复开始后显示当前账号的额度或积分，并在有数据时显示输出速度和缓存命中率。选择 Antigravity 模型时可查看该模型的 5 小时和每周余量。
- **启动预览**可为每个实例选择显示的模型。使用 WorkBuddy 或 Antigravity 时，还可分别设置思考档位、OAuth 登录、生图来源和 CLI 项目目录。
- **外部客户端换号提示**可按 API Key 关闭或选择详细程度。可只显示原因，也可显示脱敏邮箱和最近额度。选择完整模式后，密钥持有人还能看到完整邮箱、套餐和重置时间。
- **账号分组**支持拖动顶部的自定义标签调整顺序。CodeBuddy、WorkBuddy 和 Gemini 等平台统一了标签筛选和分组开关。 [#3607](https://github.com/jlcodes99/cockpit-tools/pull/3607)
- **ZCode 4.x** 支持导入和切换通过中国区登录的 Z.ai 账号。未返回余额时不再显示为零。 [#3614](https://github.com/jlcodes99/cockpit-tools/pull/3614)
- **环境检测**会在添加服务成员、启动实例或对话时指出缺少或无法启动的客户端。可下载 WorkBuddy、一键安装 Antigravity CLI，或修改路径后重新检测。其他可用平台仍可正常使用。

### 变更

- **新版账号界面默认开启**。各平台统一了顶部页签、左上角平台切换菜单、工具栏和账号卡片。在「设置 → 通用」关闭「新版账号界面」即可恢复经典样式。 [#3633](https://github.com/jlcodes99/cockpit-tools/pull/3633)
- **Antigravity 账号卡片**按模型并排显示 5 小时和每周余量，刷新或切换时间移到备注旁。窄窗口下常用设置可自动换行。
- **自动选号**优先沿用原账号。WorkBuddy 或 Antigravity 在回复开始前遇到额度耗尽、限流或授权失效时，服务可改用同平台支持当前模型的其他可用账号。专属实例只使用绑定账号。
- **性能优化**减少了首屏加载、列表滚动和多实例运行时的资源占用。隐藏窗口后，日志、实例列表和 Codex 用量等页面暂停刷新。大型会话统计占用更少内存，重扫未完成时保留上次结果。 [#3570](https://github.com/jlcodes99/cockpit-tools/pull/3570) [#3586](https://github.com/jlcodes99/cockpit-tools/pull/3586) [#3609](https://github.com/jlcodes99/cockpit-tools/pull/3609) [#3616](https://github.com/jlcodes99/cockpit-tools/pull/3616) [#3595](https://github.com/jlcodes99/cockpit-tools/pull/3595)
- **多个实例可同时启动**，每个实例单独显示启动进度。启动 CLI 会保留已打开的桌面窗口，快捷启动沿用所选账号和项目目录。客户端启动后可单独取消会话续跑。
- **SSH 同步**可在桌面端未启动时刷新受支持的 Linux 远端服务。远端有任务时可等待完成，或手动中断并重启。面板分别显示配置写入和远端账号确认结果。 [#3636](https://github.com/jlcodes99/cockpit-tools/pull/3636)
- **直连 ChatGPT 的实例**会自动添加新发布的官方模型，保留默认模型和自定义设置。手动删除的模型不会重新出现。修复了桌面端升级后 API Key 和 API 服务实例无法选择 Fast 的问题。 [#3617](https://github.com/jlcodes99/cockpit-tools/issues/3617)
- **「额度与用量」**可刷新绑定账号的额度。使用本机 API 服务时，底栏在选号前显示账号池的总积分或平均额度，请求成功后显示实际账号的额度。估算的上下文用量以 ≈ 标注。
- **请求详情**显示实际账号、Token 用量、上下文占用和积分消耗。即使关闭正文记录，也可查看每次尝试的请求大小和推理档位，区分 Persistent 和 `disabled`。可单独清除当前会话的账号偏好。 [#3594](https://github.com/jlcodes99/cockpit-tools/pull/3594) [#3625](https://github.com/jlcodes99/cockpit-tools/issues/3625)
- **服务启停和实例切换**分开操作。取消切换会保留原有绑定和模型路由。修改超时只影响新请求，服务繁忙时更换端口或访问范围会保留原连接，稍后可重试。
- **密钥与隐私**支持停用最后一个客户端 Key，停用后仅可查询自身状态。页面沿用账号总览的邮箱隐藏设置，离开后自动隐藏密钥。发往模型供应商的请求会移除 Cloudflare Access 认证头。 [#3635](https://github.com/jlcodes99/cockpit-tools/pull/3635)
- **账号池管理**可在批量添加时先保存可用成员，单独查看失败账号。恢复账号时保留原有分池和密钥分配。个别账号或历史统计暂时读不到时，服务仍可启动，统计不完整时会提示。
- **批量导入**会在后台刷新额度，已保存的账号可先查看。WorkBuddy、CodeBuddy、CodeBuddy CN 和 MiniMax Code 的 JSON 导入显示进度。Antigravity 和 Claude 遇到错误记录会继续导入，并列出失败原因。
- **Antigravity Token 统计**默认汇总多个 T3 Code 账号的本地会话，去除重复记录并补齐漏计的用量。指定目录后只统计该目录。 [#3602](https://github.com/jlcodes99/cockpit-tools/pull/3602) [#3622](https://github.com/jlcodes99/cockpit-tools/pull/3622)
- **Codex 用量趋势**用实线显示各时段的 Token 用量，用虚线显示累计值。Codex 和 Antigravity 的会话用量、Antigravity 和 Cursor 的额度历史都会在本地跨日后自动更新。 [#3582](https://github.com/jlcodes99/cockpit-tools/pull/3582) [#3591](https://github.com/jlcodes99/cockpit-tools/pull/3591) [#3615](https://github.com/jlcodes99/cockpit-tools/pull/3615)
- **订阅套餐**在账号总览、分组、实例、启动预览和仪表盘中统一显示。Codex API 服务、T3 Code、Orca 和 macOS 菜单也能区分 Antigravity 的 ULTRA 5X 和 ULTRA 20X。
- **存储管理**可按目录查看空间占用，按平台预览闲置实例和残留文件。清理 WorkBuddy 和 Antigravity 的 Codex 会话缓存时可保留续聊记录。使用中的会话会跳过，闲置 30 天的会话缓存和恢复记录会自动清理，Codex 原始对话仍保留。
- **日志查看器**可收起为悬浮按钮，跨页面保留筛选条件和阅读位置。切换文件后不会显示或复制上一个文件的内容，预览截断时会提示。 [#3585](https://github.com/jlcodes99/cockpit-tools/pull/3585)
- **经典侧边栏**展开时，底部工具分两列排列，MCP 和技能位于首行，为平台列表留出更多空间。
- **启动 Antigravity** 时，若缺少桌面登录权限，可按提示重新授权或继续启动。代理管理中可按邮箱识别账号。一键安装支持解压后超过 256 MiB 的新版 CLI。 [#3587](https://github.com/jlcodes99/cockpit-tools/pull/3587) [#3577](https://github.com/jlcodes99/cockpit-tools/issues/3577) [#3628](https://github.com/jlcodes99/cockpit-tools/issues/3628)
- **WorkBuddy 和 CodeBuddy CN** 可从账号卡片或列表行单独探测模型。CodeBuddy 和 CodeBuddy CN 登录失效后每隔一小时重试自动刷新，仍可随时手动刷新。
- **Linux 和 WSL 更新**区分等待系统授权和正在安装，授权失败时可查看手动安装命令。 [#3654](https://github.com/jlcodes99/cockpit-tools/pull/3654)

### 修复

- **工具调用和续聊**更稳定。WorkBuddy 和 Antigravity 可按需查找工具，执行期间也能接收补充消息。上下文压缩、对话回退或会话失效后，Cockpit 会尝试恢复对话，避免重复执行已确认完成的操作。
- **重新授权后**会继续使用选定的账号、实例和启动方式。切号时，保存新登录信息前取消会保留原账号和模型路由，保存后取消启动则保留新账号。修复了旧授权窗口关闭时中断新登录的问题。 [#3647](https://github.com/jlcodes99/cockpit-tools/issues/3647)
- **自动切号和续跑**适配新版 Codex 桌面端，减少切号一直等待或切号后无法继续任务的情况。超时提示会说明是客户端未连接，还是最后一轮消息尚未确认。 [#3650](https://github.com/jlcodes99/cockpit-tools/issues/3650) [#3651](https://github.com/jlcodes99/cockpit-tools/issues/3651) [#3649](https://github.com/jlcodes99/cockpit-tools/issues/3649)
- **Antigravity 2.40** 中受影响的桌面窗口已恢复汉化、布局设置和额度胶囊。Windows 主实例启用统一登录后，切号会同步并校验新账号的登录信息。 [#3640](https://github.com/jlcodes99/cockpit-tools/pull/3640) [#3656](https://github.com/jlcodes99/cockpit-tools/pull/3656)
- **WorkBuddy 国内版**升级到 5.13.0 后，切号不再显示旧账号，各实例可独立保持登录。新版积分包可在 CLI、MCP 和网页报表中查看，汇总数据不全时会按明细计算剩余积分。 [#3604](https://github.com/jlcodes99/cockpit-tools/issues/3604)
- **Windows** 修复最小化到托盘后主窗口可能无响应的问题，减少后台刷新账号时的 PowerShell 启动和 Antigravity 查询额度时反复出现的忙碌光标。 [#3644](https://github.com/jlcodes99/cockpit-tools/pull/3644) [#3630](https://github.com/jlcodes99/cockpit-tools/issues/3630)
- 修复了**定时或手动唤醒 Codex** 时应用可能意外退出的问题。 [#3642](https://github.com/jlcodes99/cockpit-tools/pull/3642)
- 修复了 **DeepSeek 长对话**因请求过大而无法自动压缩或手动执行 `/compact` 的问题。通过 WebSocket 可停止回复后继续提问，流式生图也能接收较大的图片。
- **账号导入**会区分不同企业或地区的账号，减少误合并和覆盖其他账号登录信息的情况。Codex 批量导入可合并标签，批量删除标签后可单独重试失败的账号。
- **额度刷新**时，个别账号查询失败会保留上次余额并提示，其他账号继续刷新。WorkBuddy、CodeBuddy、CodeBuddy CN、Cursor、Kiro 和 Trae 在切号或退出后不会被旧会话的刷新结果覆盖。
- **切号前检查代理**，减少因目标代理不可用而关闭原窗口或更改登录状态的情况，适用于 Cursor、Kiro、GitHub Copilot、CodeBuddy、Windsurf、Trae、Zed、ZCode 和 MiniMax Code。
- **Antigravity 自动切号和唤醒**可识别仅提供分组额度的账号。实时刷新期间仍会检查切号条件，仅有 5 小时额度时也能在重置后按指定模型唤醒。设置中注明适用客户端和触发阈值。 [#3599](https://github.com/jlcodes99/cockpit-tools/issues/3599) [#3597](https://github.com/jlcodes99/cockpit-tools/pull/3597) [#3645](https://github.com/jlcodes99/cockpit-tools/pull/3645)
- **加速档位**在客户端未指定速度时沿用 API 服务设置。GPT-6.3 Astra 在兼容槽位中可选 Persistent。若上游在执行前明确拒绝该选项，服务可移除该参数，用同一账号重试一次，并在详情中说明原因。 [#3621](https://github.com/jlcodes99/cockpit-tools/pull/3621) [#3652](https://github.com/jlcodes99/cockpit-tools/pull/3652) [#3631](https://github.com/jlcodes99/cockpit-tools/pull/3631)
- **自动选择账号或生图来源**时，如果首次发送前凭据刷新失败，可改用其他符合条件的账号或来源。
- **2FA 验证码**导入和保存时保留算法、位数和刷新周期，复制时重新计算当前验证码。Google 迁移二维码支持 SHA1、SHA256、SHA512 的 6 位或 8 位验证码，周期为 30 秒。其他周期可使用 JSON 备份。 [#3600](https://github.com/jlcodes99/cockpit-tools/issues/3600)
- **Claude Desktop** 修复 Windows 商店版更新后找不到应用、部分 Cookie 无法导入和额度刷新等待过久的问题。Claude Gateway 更换密钥或地址后不再显示旧余额。 [#3578](https://github.com/jlcodes99/cockpit-tools/pull/3578) [#3592](https://github.com/jlcodes99/cockpit-tools/pull/3592) [#3593](https://github.com/jlcodes99/cockpit-tools/pull/3593)
- **Trae 和 Trae CN** 修复首次 OAuth 登录成功后，模型请求仍因设备信息不匹配而报 4011 或 429 的问题。切号后可先启动客户端，再刷新套餐和用量。 [#3608](https://github.com/jlcodes99/cockpit-tools/pull/3608)
- **T3 Code** 关闭聊天额度胶囊后仍可刷新供应商模型。用量筛选只列出当前目录的供应商，切回原目录时恢复之前的选择。 [#3569](https://github.com/jlcodes99/cockpit-tools/pull/3569)
- **快捷设置**可控制是否自动修复会话可见性，macOS 上还可设置切号后自动刷新 CLI。仅运行多开实例时，默认账号也能正常刷新登录凭据。
- **CodeBuddy 和 Qoder** 的多开实例不再因总览筛选而误报绑定账号不存在。
- **macOS 和 Linux** 修复了取消 Antigravity CLI 检测或直接启动 Orca 后可能残留后台进程的问题。macOS 上，Cockpit 数据目录使用软链接时，Codex 多开实例也能执行本地工具。 [#3638](https://github.com/jlcodes99/cockpit-tools/issues/3638)
- **实例清理**可删除含只读文件的闲置实例目录和上次未删完的临时目录。清理过期备份失败时，已完成的备份仍会记录保存时间并可上传 WebDAV。
- **Gemini 配额**在卡片、列表、详情和仪表盘中区分用量未知和已用 0%。未知时显示「—」，已用 0% 时显示空进度条。
- **键盘操作**时，输入法选词不再误提交分组名，弹框和列表操作后能正确恢复焦点。安装更新时按 Esc 不会误关进度窗口。 [#3596](https://github.com/jlcodes99/cockpit-tools/pull/3596) [#3581](https://github.com/jlcodes99/cockpit-tools/pull/3581) [#3590](https://github.com/jlcodes99/cockpit-tools/pull/3590) [#3610](https://github.com/jlcodes99/cockpit-tools/pull/3610) [#3613](https://github.com/jlcodes99/cockpit-tools/pull/3613)
- **仪表盘卡片**收起后不再留下空白。从代理诊断或设置返回时会保留所选平台。

## [1.5.10] - 2026-12-09

### 新增

- **新增 Orca 平台**。可在 Cockpit 关联 Orca 默认实例的受支持账号，管理工作区和运行参数，查看本地 Token 用量及账号配额。受支持的账号沿用其代理设置，CodeBuddy 登录失效时会直接提示。支持导入 Orca 本地的 Codex 和 Claude Code 账号，在仪表盘与系统托盘查看配额。使用 Codex OAuth 账号时，可将 Orca 的默认 Codex 供应商切换为 OpenAI，或通过独立配置查看原生 ChatGPT 额度并保留现有登录。账号或运行参数同步失败时会显示原因。 [#3504](https://github.com/jlcodes99/cockpit-tools/issues/3504) [#3424](https://github.com/jlcodes99/cockpit-tools/issues/3424) [#3368](https://github.com/jlcodes99/cockpit-tools/issues/3368)
- **账号回收站**支持按账号名或邮箱搜索，并按订阅套餐筛选，适用于 Codex、Antigravity 和 Gemini Desktop。
- **Antigravity Token 用量**新增配额容量校准，可按账号、套餐或重置周期估算 5 小时及每周配额的总量和剩余 Token。费用估算按使用时间采用对应的官方 API 价格。仪表盘新增 14 天 Pro 配额覆盖预测，可按日查看需求、可覆盖 Token、重置时间和各账号分担，并在时段结束或额度读数过期时更新。 [#3550](https://github.com/jlcodes99/cockpit-tools/pull/3550) [#3499](https://github.com/jlcodes99/cockpit-tools/pull/3499) [#3523](https://github.com/jlcodes99/cockpit-tools/pull/3523) [#3496](https://github.com/jlcodes99/cockpit-tools/issues/3496)
- **CodeBuddy 与 CodeBuddy CN** 的 CLI 启动弹框新增「终端跟随账号」选项。开启后，在 Windows PowerShell 或 macOS、Linux 的 zsh 和 bash 中运行 `codebuddy`，即可使用 Cockpit 当前选中的账号。 [#3483](https://github.com/jlcodes99/cockpit-tools/pull/3483)
- **Codex 模型测智**支持固定自定义题目，重新选择「自定义」或重启应用后可恢复已固定的题目。 [#3493](https://github.com/jlcodes99/cockpit-tools/issues/3493)
- **供应商预设**新增适用于 Codex、Claude Code 和 Claude Desktop 的 Impact Relay、TopxAI、RuAPI、Infer by Flow7 和 Brocoding。 [#3507](https://github.com/jlcodes99/cockpit-tools/pull/3507) [#3543](https://github.com/jlcodes99/cockpit-tools/pull/3543) [#3534](https://github.com/jlcodes99/cockpit-tools/pull/3534) [#3533](https://github.com/jlcodes99/cockpit-tools/pull/3533) [#3526](https://github.com/jlcodes99/cockpit-tools/pull/3526)
- **Antigravity 唤醒任务**可设置普通配额重置唤醒的最小冷却间隔，默认 10 分钟。 [#3525](https://github.com/jlcodes99/cockpit-tools/pull/3525) [#3501](https://github.com/jlcodes99/cockpit-tools/issues/3501)

### 变更

- **账号代理**统一在对应平台或「代理管理」配置。T3 Code 会沿用受支持账号的代理设置，T3 Code 启动 Qoder 国际版时也会应用对应账号的代理。「代理管理 → 账号配置」的平台图标显示在名称左边。
- **账号卡片**统一底部操作的排列顺序，空间不足时按钮按顺序换行，适用于 Codex API 服务等受影响的卡片。
- **列表、菜单和弹框**使用自动隐藏的悬浮滚动条。出现滚动条时内容宽度保持稳定，拖动授权浏览器选择器、账号筛选或账号操作菜单的滚动条时，菜单保持打开。 [#3370](https://github.com/jlcodes99/cockpit-tools/pull/3370)

### 修复

- **Antigravity** 在 Claude 额度分组出现新额度窗口时仍遵循自动切号的 Claude 监控开关。Windows 桌面端使用共享登录时，如果无法确认旧进程已退出，Cockpit 会保存新凭据并提示关闭后重新打开桌面端。 [#3552](https://github.com/jlcodes99/cockpit-tools/issues/3552)
- **Windows 主窗口**最小化或隐藏到托盘后，使用 WebView2 的低内存目标，恢复时切回正常目标。启用定时额度刷新时，从关闭确认弹框选择留在托盘也会继续刷新。 [#3555](https://github.com/jlcodes99/cockpit-tools/issues/3555)
- **CodeBuddy CN** 从 Cockpit CLI 切换桌面账号后，已打开的账号总览会更新「当前」标记。 [#3554](https://github.com/jlcodes99/cockpit-tools/pull/3554)
- **Antigravity 用量**按记录发生时的本地时间归类，修正夏令时导致的日期偏差。 [#3541](https://github.com/jlcodes99/cockpit-tools/pull/3541)
- **T3 Code 用量**切换实例或日期后，所选提供方缺失时回到「所有提供方」。按 T3 目录筛选时正确区分 POSIX 路径大小写。 [#3549](https://github.com/jlcodes99/cockpit-tools/pull/3549) [#3540](https://github.com/jlcodes99/cockpit-tools/pull/3540)
- **T3 Code 的 Antigravity 模型**在刷新中断或超时后显示失败并支持直接重试。Antigravity 额度查询遇到 Google 连接中断时显示具体原因，并可查看 agy 版本、路径和代理来源。
- **Antigravity 额度**刷新成功后直接显示最新额度和时间，失败时保留上次结果并显示失败提示，地区资格不符时会单独提示。账号代理选「跟随」时，额度刷新可使用 Cockpit 的统一代理。同一账号的 `agy` 刷新会复用安装标识，减少因反复识别为新安装而触发的验证提示。 [#3544](https://github.com/jlcodes99/cockpit-tools/issues/3544) [#3545](https://github.com/jlcodes99/cockpit-tools/pull/3545) [#3564](https://github.com/jlcodes99/cockpit-tools/issues/3564)
- **Antigravity 账号总览**通过 CLI 安装引导可一键安装超过 160 MiB 的官方安装包。紧凑卡片按账号实际可用的额度池展示 5 小时和每周余量，图例随可用额度池更新。 [#3488](https://github.com/jlcodes99/cockpit-tools/issues/3488) [#3536](https://github.com/jlcodes99/cockpit-tools/pull/3536)
- **Antigravity Token 用量**只统计一次分支会话继承的历史消息，修正用量和估算费用重复计算。 [#3560](https://github.com/jlcodes99/cockpit-tools/pull/3560)
- **Antigravity 唤醒任务**在配额重置时只唤醒符合条件的账号和模型，保留暂时不可见的已保存目标，并正确执行跨午夜时段的任务。 [#3535](https://github.com/jlcodes99/cockpit-tools/pull/3535) [#3537](https://github.com/jlcodes99/cockpit-tools/pull/3537) [#3538](https://github.com/jlcodes99/cockpit-tools/pull/3538)
- **Windows 版 Antigravity**修复从 Cockpit 启动桌面主实例时与任务栏固定快捷方式重复显示图标的问题，并减少后台刷新额度导致的长时间切窗卡顿。 [#3532](https://github.com/jlcodes99/cockpit-tools/issues/3532) [#3542](https://github.com/jlcodes99/cockpit-tools/pull/3542) [#3567](https://github.com/jlcodes99/cockpit-tools/pull/3567)
- **CodeBuddy** 在国内版、国际版账号列表及 T3 Code 中明确提示「登录已失效」，并标记上次成功取得的积分。
- **WorkBuddy** 意外登出后切换账号，可以继续带入本地会话和工作空间。 [#3562](https://github.com/jlcodes99/cockpit-tools/pull/3562)
- **代理资源**修复自建组合策略在多个节点分别可以启动、组合检测却超时的问题。 [#3566](https://github.com/jlcodes99/cockpit-tools/pull/3566)
- **Codex API 服务**在混合账号池中修复 WorkBuddy 等候选账号导致的误报授权失败，并在发送前拒绝某个候选时尝试其他支持同一模型的账号。原对话账号额度耗尽时，WebSocket 重连可在可用备选账号上继续完整对话。 [#3510](https://github.com/jlcodes99/cockpit-tools/issues/3510) [#3516](https://github.com/jlcodes99/cockpit-tools/pull/3516) [#3547](https://github.com/jlcodes99/cockpit-tools/pull/3547) [#3513](https://github.com/jlcodes99/cockpit-tools/pull/3513)
- **Codex SSH 同步**可针对服务器启用「兼容旧会话」，切换到兼容的第三方供应商后可继续已有远端对话。也修复远端旧登录覆盖新登录、以及绑定 OAuth 的 API Key 账号重连时误报账号不匹配的问题。 [#3503](https://github.com/jlcodes99/cockpit-tools/pull/3503) [#3522](https://github.com/jlcodes99/cockpit-tools/pull/3522) [#3491](https://github.com/jlcodes99/cockpit-tools/issues/3491) [#3495](https://github.com/jlcodes99/cockpit-tools/issues/3495)
- **Codex 启动与切号**在会话库备份空间不足时仍可启动，并在进度中提示暂缓自动修复。切号或停用本地 API 服务会恢复原有连接设置并保留自定义端点。macOS 从界面重启 Codex 后，Homebrew 等路径里的 MCP 命令仍可正常找到。 [#3524](https://github.com/jlcodes99/cockpit-tools/pull/3524) [#3512](https://github.com/jlcodes99/cockpit-tools/issues/3512) [#3521](https://github.com/jlcodes99/cockpit-tools/pull/3521)
- **Codex 统计**在所选范围缺少定价时标记参考费用不可用，并提示缺价范围。用量趋势修复峰值后的曲线越界，配额历史会自动推进日期范围，并保留配额读数消失或恢复的变化。 [#3508](https://github.com/jlcodes99/cockpit-tools/pull/3508) [#3514](https://github.com/jlcodes99/cockpit-tools/pull/3514) [#3520](https://github.com/jlcodes99/cockpit-tools/pull/3520) [#3517](https://github.com/jlcodes99/cockpit-tools/pull/3517)
- **T3 Code** 使用本地 Codex API 服务时，可按 Codex 账号代理读取工作区信息，重启时也会等待正在进行的代理同步。24 小时用量图保留无用量的时段，悬停可查看日期和时区。 [#3494](https://github.com/jlcodes99/cockpit-tools/pull/3494) [#3506](https://github.com/jlcodes99/cockpit-tools/pull/3506)
- **Cursor** 正确显示 Grok Build 合并订阅套餐，包括 `Plus`、`Premium`。 [#3489](https://github.com/jlcodes99/cockpit-tools/pull/3489)
- **macOS 状态栏菜单**在其他应用全屏时也能打开原生额度浮窗。 [#3530](https://github.com/jlcodes99/cockpit-tools/pull/3530)
- **设置与账号导出**连续修改设置或离开页面时保留最新保存结果。重新打开导出弹框后，当前所选账号和保存路径不会被上一次导出覆盖。Codex 快捷设置显示对应的自动切号阈值说明。 [#3515](https://github.com/jlcodes99/cockpit-tools/pull/3515) [#3509](https://github.com/jlcodes99/cockpit-tools/pull/3509) [#3528](https://github.com/jlcodes99/cockpit-tools/pull/3528)
- **账号列表与弹框**正确显示部分选中状态，改善账号筛选、回收站和关闭确认的键盘焦点，并保留中文等输入法的候选词确认和取消行为。 [#3505](https://github.com/jlcodes99/cockpit-tools/pull/3505) [#3539](https://github.com/jlcodes99/cockpit-tools/pull/3539) [#3527](https://github.com/jlcodes99/cockpit-tools/pull/3527) [#3519](https://github.com/jlcodes99/cockpit-tools/pull/3519) [#3518](https://github.com/jlcodes99/cockpit-tools/pull/3518)

## [1.5.9] - 2026-12-05

### 新增

- **macOS 版 Codex** 的账号代理弹框支持使用客户端原代理设置、按账号保存代理环境变量，以及从 Cockpit Tools 启动前检查出口国家。使用 macOS 系统代理时，检查会遵循针对目标地址的代理例外和 PAC 规则。

### 变更

- **Antigravity** 添加账号弹框将授权链接放在操作按钮上方。「开始 OAuth 授权」和「我已授权，继续」各占一行，浏览器选择位于开始授权按钮右侧。手动粘贴回调地址后，可在对应输入框旁单独确认。
- **Antigravity** 授权后保存账号和备注即可显示添加成功。配额在后台刷新，完成后自动更新账号卡片。
- **Antigravity** 可关闭账号总览里的常用功能，并在右上角快速设置或通用设置中重新打开。
- **Antigravity** 账号套餐标识将 Google AI Ultra 两档显示为 `ULTRA 5X` 和 `ULTRA 20X`。
- **Windows 版 Antigravity** 账号总览与 macOS 对齐，去掉「在用账号」表格、实例用号标记及配额旁的费用估算。账号列表和多开账号选择器采用相同的排序规则。
- **Antigravity** 账号总览和仪表盘的「切号并启动」弹框统一为桌面主实例、IDE 和 CLI 的入口。桌面副实例在「应用多开」页选择账号和启动。 [#3486](https://github.com/jlcodes99/cockpit-tools/issues/3486)

### 修复

- **Antigravity** 在 `agy` 返回配额但缺少套餐信息时，通过该账号配置的出口查询实际订阅，优先使用有效的付费套餐。这样可以显示 Google AI Ultra 5x 等账号的正确套餐标识，并保留已返回的配额。 [#3487](https://github.com/jlcodes99/cockpit-tools/issues/3487)

## [1.5.8] - 2026-12-05

### 新增

- **设置 → 数据管理**可查看 Cockpit Tools 和各受管实例的估算占用，按工作区、会话、运行时和缓存展开明细。清理实例后可分别查看估算删除体积和磁盘可用空间变化。
- **账号授权**支持在 Qoder、Qoder 国区及其他平台打开授权链接时选择浏览器。可选择应用或填写路径来添加自定义浏览器，也可按已有账号或添加账号时所选的平台记住选择。 [#3469](https://github.com/jlcodes99/cockpit-tools/issues/3469)
- **本机 MCP、CLI 与技能**支持查询账号、读取或刷新额度、切号并启动客户端，以及管理 Codex API 服务成员。还可查看默认 Codex 实例状态，并按额度选择 T3 Code 内提供方的账号。在「设置 → 关于 → 命令行工具」可复制合并接入提示词，配置后验证桌面连接，也可分别复制提示词、复制 MCP 配置或导出技能。
- **命令行工具**加入「设置 → 关于」。macOS 和 Windows 用户可安装 `cockpit-cli`、加入 PATH，并复制命令验证与桌面端的连接。
- **Windows 版 Antigravity** 支持在校验主机身份后，将切号同步到所选的在线 SSH 主机。可在通用设置或 Antigravity 快捷设置中配置。 [#3417](https://github.com/jlcodes99/cockpit-tools/pull/3417)
- **Windows 版 Antigravity** 支持副实例独立登录和按额度自动切号，展示各实例的实际账号，并将副实例本地数据纳入用量统计。 [#3414](https://github.com/jlcodes99/cockpit-tools/pull/3414)
- **CodeBuddy CN** 支持在确认后将所选账号的登录状态写入 VS Code 的 CodeBuddy 扩展和 JetBrains IDE，重启编辑器后生效。 [#3460](https://github.com/jlcodes99/cockpit-tools/pull/3460)
- **CodeBuddy 国内版**支持将所选账号的登录态写入 CodeBuddy CLI。 [#3478](https://github.com/jlcodes99/cockpit-tools/pull/3478)
- **CodeBuddy CN** 支持使用微信扫描微信开发者工具登录二维码并确认授权，以添加账号。 [#3405](https://github.com/jlcodes99/cockpit-tools/pull/3405)
- **Windows 版 Claude Desktop** 支持在默认配置切换本地账号时同步 Claude Code 会话列表。 [#3442](https://github.com/jlcodes99/cockpit-tools/pull/3442)
- **Codex API 服务**显示已配置 WorkBuddy 账号的实时模型列表，并在后台更新模型目录。 [#3437](https://github.com/jlcodes99/cockpit-tools/pull/3437)
- **Antigravity** 支持为单个账号配置带认证的代理地址或强制直连。受管出口应用于桌面端和 CLI 启动、OAuth 续期及额度查询。 [#3378](https://github.com/jlcodes99/cockpit-tools/pull/3378)

### 变更

- **Codex API 服务**隐藏独立的 ChatGPT 官方授权入口。已有成员统一使用本地 Codex 凭据，仅有独立授权的旧条目将暂停。
- **错误与状态详情**在 Antigravity、Codex、CodeBuddy、CodeBuddy CN 和 WorkBuddy 中分组显示账号、状态与错误信息。Codex 请求详情优先显示请求结果。
- **Antigravity 额度刷新**优先用 `agy`，失败时改用旧接口；未安装或版本过旧时在账号总览顶部提供一键安装与路径配置引导（内置单飞去重、跨进程排他锁、SHA-512 校验与超时防卡死保护），不再在每张账号卡片重复报错。即使旧接口成功返回额度，单账号仍可打开错误详情查看并复制地区资格不符等 CLI 错误原文。
- **Antigravity** 说明桌面语言切换仅在本机生效、配额自动刷新何时请求 Google 接口，以及运行唤醒任务可能带来的账号风控。 [#3380](https://github.com/jlcodes99/cockpit-tools/issues/3380)
- **Antigravity** 的额度胶囊实时同步期间会暂停当前账号的自动轮询，实时同步停止后按刷新设置恢复后台轮询。 [#3459](https://github.com/jlcodes99/cockpit-tools/pull/3459)
- **Trae 国内版和 SOLO** 的账号卡片与表格显示积分制套餐的剩余积分总额。 [#3441](https://github.com/jlcodes99/cockpit-tools/pull/3441)

### 修复

- **Claude Desktop** 会清理失效的登录探测文件，并在登录组件可用后移除 Electron 下载压缩包。
- **WorkBuddy** 切号时同步已有的顶层登录字段，让 WorkBuddy 5.12.1 加载正确的工作空间和最近会话。 [#3482](https://github.com/jlcodes99/cockpit-tools/pull/3482)
- **Windows 版 Claude Desktop** 从账号页切号时，在后台验证并保存切出账号已刷新的登录态。 [#3479](https://github.com/jlcodes99/cockpit-tools/pull/3479)
- **Antigravity 自动切号**只选择额度严格高于配置阈值的账号，避免切到刚好达到阈值的账号后立即再次触发切换。
- **Antigravity 定时唤醒**在 ACP 能力探测超时时显示准确的提示，并记录超时日志。 [#3473](https://github.com/jlcodes99/cockpit-tools/issues/3473)
- **macOS 额度菜单**可在其他应用的全屏空间打开。 [#3470](https://github.com/jlcodes99/cockpit-tools/pull/3470)
- **Windows 版 Codex 桌面端**为打包版应用的启动助手准备所需的 Visual C++ 运行库 DLL，使其在缺少这些 DLL 的系统上也能启动。 [#3466](https://github.com/jlcodes99/cockpit-tools/issues/3466)
- **CodeBuddy 国内版**确认后直接将所选账号写入 VS Code 和 JetBrains，计费接口探测改在后台执行。 [#3475](https://github.com/jlcodes99/cockpit-tools/pull/3475)
- **Antigravity OAuth** 的待授权表单与账号备注弹框均提示输入 Google 账号邮箱。 [#3468](https://github.com/jlcodes99/cockpit-tools/pull/3468)
- **侧边栏**在深色模式下保持选中态的 Codex 等随主题变色的图标清晰可见。 [#3467](https://github.com/jlcodes99/cockpit-tools/issues/3467)
- **Codex API 服务**在会话所属账号额度耗尽且无法安全重建会话时，以额度错误结束当前 WebSocket 轮次，并在已知时提供重置时间。 [#3464](https://github.com/jlcodes99/cockpit-tools/pull/3464)
- **Codex API 服务**限制大请求的重试次数，并在上游因请求过大而拒绝时，提示用户压缩会话或新建会话。 [#3462](https://github.com/jlcodes99/cockpit-tools/issues/3462)
- **Codex 会话用量**按实际会话 ID 匹配网关请求性能，将首响耗时和生成速度显示在对应的轮次。 [#3461](https://github.com/jlcodes99/cockpit-tools/pull/3461)
- **用量图表**在所选范围仅有一个数据分桶时显示可见的数据点。 [#3457](https://github.com/jlcodes99/cockpit-tools/pull/3457)
- **CodeBuddy 会话搜索**在查询进行时仍可编辑。 [#3456](https://github.com/jlcodes99/cockpit-tools/pull/3456)
- **CodeBuddy、CodeBuddy 国内版和 WorkBuddy** 在剪贴板写入失败时提示错误，并提供可选中复制的完整会话 ID。 [#3476](https://github.com/jlcodes99/cockpit-tools/pull/3476)
- **Antigravity Token 用量**在更换用量目录后刷新，并在多次刷新重叠时保持结果与最新筛选条件一致。 [#3453](https://github.com/jlcodes99/cockpit-tools/pull/3453)
- **确认弹框**按下回车时执行当前获得焦点的操作。 [#3452](https://github.com/jlcodes99/cockpit-tools/pull/3452)
- **Antigravity Token 用量**的活跃热图显示完整一年，选中无用量日期后仍可使用日期筛选。 [#3477](https://github.com/jlcodes99/cockpit-tools/pull/3477)
- **Codex 桌面端**在受影响的版本中也能显示原生下一步预测，并可按 Tab 接受。 [#3438](https://github.com/jlcodes99/cockpit-tools/issues/3438)
- **Codex 重置卡**在服务明确拒绝兑换后释放预留积分，并在重置历史中显示拒绝结果；重置确认弹框在读取可用卡片时保持完整的卡片与明细占位布局。 [#3431](https://github.com/jlcodes99/cockpit-tools/pull/3431)
- **Antigravity** 忽略账号搜索词首尾的空格，并让 Token 用量结果及刷新状态与所选时段一致。 [#3429](https://github.com/jlcodes99/cockpit-tools/pull/3429)
- **Antigravity** 在 Cockpit 重启 IDE 或桌面客户端时保留经验证的本机回环调试参数。 [#3404](https://github.com/jlcodes99/cockpit-tools/pull/3404)
- **WorkBuddy** 显示加密密钥加载失败的原因，并提示使用不受支持的 5.11 版本的用户升级至 5.12.0 或更高版本。 [#3372](https://github.com/jlcodes99/cockpit-tools/issues/3372)
- **Antigravity IDE** 切换账号后会显示所选账号，旧账号不再显示为已登录。 [#3081](https://github.com/jlcodes99/cockpit-tools/issues/3081)

## [1.5.7] - 2026-12-03

### 修复

- **Antigravity 额度刷新**恢复使用旧版接口。手动、批量和自动刷新都无需安装 `agy`，也不会触发 CLI 更新下载。 [#3449](https://github.com/jlcodes99/cockpit-tools/issues/3449)
- **Windows Antigravity** 执行唤醒和验证 T3 Code 连接时，后台命令不会闪现控制台窗口。切号后启动桌面客户端也使用正确的 Windows 启动标记。
- **Windows Claude 和 Grok** 打开所选 CLI 终端时，不再额外闪现命令提示符窗口。
- **Antigravity 唤醒和 T3 Code 连接检查**不再触发 Antigravity CLI 自更新。
- **Antigravity** 在桌面端同步额度或本地额度窗口重置后即时更新显示，无需重新打开页面。 [#3448](https://github.com/jlcodes99/cockpit-tools/pull/3448)
- **T3 Code 用量**的合计和模型明细跟随当前选择的实例和日期范围，按天筛选跨夏令时也能覆盖正确日期。 [#3444](https://github.com/jlcodes99/cockpit-tools/pull/3444) · [#3446](https://github.com/jlcodes99/cockpit-tools/pull/3446)
- **日志查看器**清空后，新日志继续显示，已清空的旧内容不会再出现。 [#3451](https://github.com/jlcodes99/cockpit-tools/pull/3451)
- **Windows WorkBuddy** 采用分版本安装时，Codex 工具桥可以读取目录。 [#3433](https://github.com/jlcodes99/cockpit-tools/pull/3433)
- **键盘操作**在选择筛选项后将焦点还给下拉按钮，并支持展开 CodeBuddy 和 Trae 的积分明细。 [#3443](https://github.com/jlcodes99/cockpit-tools/pull/3443) · [#3440](https://github.com/jlcodes99/cockpit-tools/pull/3440)

## [1.5.6] - 2026-12-03

### 新增

- **Gemini 桌面版**作为 macOS 专属账号平台，使用官方应用图标，支持独立账号库、Gemini OAuth 授权、基于 Gemini 原生 `GetUsageInfo` 的 5 小时/每周已用额度与剩余 AI 点数展示、macOS 多 `userAlias` 真实落盘切号与启动，并接入仪表盘、浮窗、托盘、macOS 原生菜单卡片、账号级代理、分组、自动刷新与回收站。
- **Gemini 桌面版账号备注**与 Antigravity 共用编辑弹框，支持六个备注字段、动态验证码、邮件验证码查询，以及备注 JSON 导入和导出。
- **账号代理**在「代理管理 → 账号配置」中覆盖 16 个平台，macOS 还支持 Gemini 桌面版。ZCode 和 MiniMax Code 支持国际区账号。点击账号卡片上的代理入口会定位到对应账号，可在页面中更改出口绑定。
- **平台代理**支持为 Codex、Antigravity、Claude、Cursor、Devin、Kiro 和 Zed 单独配置地址或跟随默认代理。各平台设置和「代理管理」均可修改。
- **T3 Code** 支持将关联的 Antigravity 供应商流量路由至所绑定 Antigravity 账号的 Cockpit 托管代理出口，且不影响其他供应商或非代理环境变量。 [#3410](https://github.com/jlcodes99/cockpit-tools/pull/3410)
- **T3 Code Token 用量**在 T3 Code 页面新增独立「Token 用量」页签，通过本地 RPC 只读拉取 T3 Code `server.getUsageSummary` 多平台统计并提供离线快照缓存，支持 `24h / 7d / 30d / 90d`、费用/Token、提供方与「仅 T3 目录」数据范围筛选，并在平台尚未授权时提示前往 T3 Code 开启。
- **CLI 自动化**为 `cockpit-cli` 新增 `codebuddy_cn_cli` 账号目标（支持 `account list`、`account quota`、`account switch`），可查询 CodeBuddy CN 积分与已观察限流恢复信息，或按所选账号启动 CodeBuddy Code CLI。 [#3403](https://github.com/jlcodes99/cockpit-tools/pull/3403)
- **模型供应商**为 Codex、Claude Code 和 Claude Desktop 添加 Morse 预设。 [#3409](https://github.com/jlcodes99/cockpit-tools/pull/3409)

### 变更
- **Antigravity 额度刷新**通过官方 `agy` CLI 查询，复用 Cockpit 已保存的账号登录态。CLI 缺失或版本过旧时提供官方安装指南，已有额度继续显示。
- **Codex 手动重置**在确认框明确显示将使用的卡片。默认选最早到期的可用卡，也可手动换卡。所选卡失效后须重新选择并确认。
- **Codex 模型供应商**允许多个供应商使用相同的 Base URL，各自保存 Key 和模型配置，账号按选中的供应商绑定。
- **授权链接**可在 Devin 授权和 Codex 设备授权弹框中复制。
- **平台授权**对齐 MiniMax Code 与 Cursor 的新版轮询。Claude Code 可打开官方登录并查询 CLI 状态。Kiro 的外部身份提供商可通过单独入口登录并导入。
- **经典侧边栏**最多显示六个已固定的平台入口。在「平台布局」的连续列表中拖动即可调整顺序和侧边栏显示。
- **用量统计视觉翻新**Codex 可从账号总览打开会话用量，Antigravity Token 用量与 Codex 会话用量统一采用浅/深双主题适配的极简编辑风统计组件体系（去嵌套框线与大留白排版、无基准线下冲的单调三次样条趋势曲线、按类型与模型展示的灰阶分段占比条，以及极细水平线明细表）。 [#3418](https://github.com/jlcodes99/cockpit-tools/issues/3418)
- **代理管理**迁到侧栏，集中管理共用资源、Codex 与 Antigravity 账号绑定、平台规则和默认代理。默认代理使用紧凑表单，可限定到选定平台。
- **Antigravity 客户端**启动时同时为界面和后台请求配置受管账号代理，与 Codex 一样使用 SOCKS5 和 HTTP CONNECT。
- **Antigravity 配额刷新**按账号使用已保存的代理，刷新所需的 Token 续期也走同一出口。保存后下次刷新生效。
- **Antigravity** 账号卡片和列表的代理入口移至备注旁边，与 Codex 一致。
- **窄窗口布局**保留主要账号操作、筛选状态和用量入口。次要操作收进菜单，用量摘要保留合计和详情入口。
- **代理选择器**简化 Codex 与 Antigravity 共用的账号代理选择器，默认直接展示「订阅分组 + 节点/成员」，并将其他中间策略折叠到支持键盘操作的「高级策略」展开区。 [#3411](https://github.com/jlcodes99/cockpit-tools/pull/3411)
- **WorkBuddy 与 CodeBuddy CN** 为账号单向同步操作新增应用内确认弹窗（标明「来源 → 目标」、默认聚焦「取消」并支持 `Esc` 关闭）。 [#3402](https://github.com/jlcodes99/cockpit-tools/pull/3402)
- **Antigravity 配额展示**将 CDP 观察到的当前桌面端配额变动回写同步到 Cockpit（不新增后台轮询），并在卡片、排序、托盘、macOS 菜单栏与自动切号中按重置时间本地恢复已过期的配额窗口，同时尊重未过期的周额度耗尽拦截、禁用/封禁与陈旧快照状态。 [#3387](https://github.com/jlcodes99/cockpit-tools/issues/3387) · [#3388](https://github.com/jlcodes99/cockpit-tools/pull/3388)
- **Antigravity Token 费用估算**更新 Claude 5.5、Gemini 4（Argon、Carbon、Neon、Hydrogen、Orchestrator）、Gemini 3.8 Flash 与 GPT-OSS 120B 的参考 API 单价，并区分 Gemini 4 Neon 与 Hydrogen 标准单价。 [#3407](https://github.com/jlcodes99/cockpit-tools/issues/3407) · [#3384](https://github.com/jlcodes99/cockpit-tools/pull/3384) · [#3408](https://github.com/jlcodes99/cockpit-tools/pull/3408)
- **Trae 账号总览**在卡片和表格中直接显示积分制账号的剩余积分。 [#3389](https://github.com/jlcodes99/cockpit-tools/issues/3389)
- **Antigravity 常用设置**在账号工具栏下方使用紧凑的灰底控件。

### 修复

- **Codex API 服务**在 WebSocket 长会话生成前遇到额度耗尽时，可用已验证的完整历史换到合格备号继续。增量续聊会保留与子任务消息和其他工具结果交错的迟到 `exec` 完成通知。没有可用备号时，本轮结束并提示已知的额度恢复时间。 [#3430](https://github.com/jlcodes99/cockpit-tools/pull/3430) · [#3381](https://github.com/jlcodes99/cockpit-tools/pull/3381)
- **Antigravity 批量操作**只处理当前筛选下的已选账号，同一筛选内仍可跨页勾选。 [#3429](https://github.com/jlcodes99/cockpit-tools/pull/3429)
- **Antigravity 账号代理**在代理目录加载缓慢或失败时，仍可切回「跟随平台代理」。 [#3432](https://github.com/jlcodes99/cockpit-tools/pull/3432)
- **Windows Codex** 取消默认或多开实例的桌面启动时，撤销本次写入的受管代理，保留用户在 `.env` 中的其他设置。 [#3435](https://github.com/jlcodes99/cockpit-tools/pull/3435)
- **WorkBuddy** 积分查询失败时保留上次查到的余额。确认账号凭据已失效后会提示重新授权，后台停止重试该凭据。
- **网络设置**正确显示 WebSocket 默认端口，去掉了多余的花括号。
- **Antigravity 会话用量**在默认汇总中保留 CLI 的实际用量与逐轮明细，单目录视图排除只属于另一客户端的会话摘要。 [#3419](https://github.com/jlcodes99/cockpit-tools/issues/3419)
- **Windows Codex 代理**取消独立代理后立即更新对应实例的 `.env`，用户直接重开客户端即可生效。 [#3420](https://github.com/jlcodes99/cockpit-tools/issues/3420)
- **Codex 手动重置**优先使用最早到期的可用重置卡，同一次兑换重试沿用已选的卡。 [#3425](https://github.com/jlcodes99/cockpit-tools/issues/3425) · [#3426](https://github.com/jlcodes99/cockpit-tools/pull/3426)
- **Codex API 服务**收到只含设置和零用量的空输出握手后，遇到上游满载仍可尝试其他可用账号。 [#3415](https://github.com/jlcodes99/cockpit-tools/pull/3415)
- **Windows 启动最小化**在托盘图标可用时隐藏主窗口，用户可从托盘恢复。 [#3422](https://github.com/jlcodes99/cockpit-tools/issues/3422)
- **Windows Codex 桌面端**在 `.env` 变化后会重新应用所选代理，保留其他设置（包括 Windows 路径），并支持同一个实例使用超过 128 个账号。出口国家检查仅跟踪当前账号及出口，配置无法读取时可在代理管理备份并重设。
- **账号页工具栏**按剩余宽度逐项收起次要操作，保留可直接使用的筛选和排序。各平台工具栏的次要按钮统一为灰底样式，T3 Code 的常用设置移入工具栏。
- **额度趋势和用量筛选**统一使用紧凑的灰底下拉，筛选项随空间换行。Antigravity 和 Cursor 的额度趋势并排显示账号、周期和指标，账号选择器同时显示套餐。多开实例、模型供应商和日志工具栏也会利用可用空间。
- **Devin 登录**改用官网显示的授权码。完成浏览器授权后，将授权码粘贴回 Cockpit 即可添加账号。
- **Antigravity 账号卡片**在时间下方右对齐显示查看详情、编辑标签、导出和移入回收站等操作，可直接点击。
- **Codex 账号卡片**的切换时间与速度选项在底部同行显示。Antigravity 和 Codex 唤醒任务失败时弹框展示任务与错误详情。
- **Codex API 服务**在上游模型满载且请求可安全重发时，会依次尝试支持该模型的可用账号，直到成功或候选用尽。此类换号不受「重试账号数」限制。
- **Codex API 服务**自动冷却并跳过已确认额度耗尽的生图账号。生图开始前遇到模型满载或短期限流，可依次尝试所有可用备号。已开始生图的请求不会重发。
- **Codex API 服务**接管默认 Codex 配置时，保存速度档位会同步写入 `~/.codex/config.toml`。 [#3394](https://github.com/jlcodes99/cockpit-tools/issues/3394)
- **Codex 桌面端**切号并启动时，若官方客户端确认本地 Guardian 弹性预算总额无效，会将出错的预算组恢复为固定预算，复验通过后继续打开原对话，并保留审核设置。
- **Codex 启动**时停止扫描旧 `.jsonl` 会话日志，减少大量历史记录带来的内存和磁盘开销。SQLite 历史兼容迁移继续按原有进度执行。 [#3395](https://github.com/jlcodes99/cockpit-tools/issues/3395)
- **代理订阅导入**修复 `ImportPreview` 字段序列化为 `camelCase`，确保导入预览正常展示解析节点且导入按钮可点击。 [#3396](https://github.com/jlcodes99/cockpit-tools/issues/3396) · [#3397](https://github.com/jlcodes99/cockpit-tools/pull/3397)
- **Antigravity 自动切号、账号保存与用量统计**消除阈值边界反复切号、避免整份回退的陈旧额度快照驱动自动切号或本地恢复、加锁合并异步账号写回以防覆盖并发更新、修复非 ASCII 工作区路径扫描 panic，并在筛选用量时保留会话级步骤数语义。 [#3408](https://github.com/jlcodes99/cockpit-tools/pull/3408)
- **Antigravity 独立唤醒会话**在独立官方 Language Server 进程中除 `--gemini_dir` 外同步隔离 `GEMINI_HOME`，并清除继承的 GCP 项目环境变量（`GOOGLE_CLOUD_PROJECT`、`GOOGLE_CLOUD_QUOTA_PROJECT`、`AGY_ACP_CCPA_PROJECT`）。 [#3351](https://github.com/jlcodes99/cockpit-tools/issues/3351)
- **WorkBuddy 切号与多开进程管理**将本地会话与空间迁移限定为仅搬移来源账号、清理 WorkBuddy 5.12+ 孤儿 `space_id` 引用避免「空间可见但对话丢失」，并在启动、检测与关闭链路按显式 `--user-data-dir` 隔离多开实例（兼容单实例手工启动关闭）。 [#3386](https://github.com/jlcodes99/cockpit-tools/pull/3386)
- **T3 Code** 修复内置 Codex 供应商继承默认 `~/.codex` 目录时额度胶囊未采集网关额度的问题，支持解析 Antigravity `Orchestrator`（`Neon`/`Carbon`/`Argon` 及规划器标签）对应配额池，并在短回复与快速流式输出时正常展示首字延迟与 Token 速度。 [#3391](https://github.com/jlcodes99/cockpit-tools/pull/3391) · [#3406](https://github.com/jlcodes99/cockpit-tools/pull/3406)
- **CodeBuddy 5.0** 开启切号共享本地会话后，切换后会话列表与已共享的正文保持一致。 [#3412](https://github.com/jlcodes99/cockpit-tools/pull/3412)
- **账号列表**可在 SQLite 索引版本号缺失时恢复读取，保留已保存的账号和迁移进度。

## [1.5.5] - 2026-11-30

### 新增

- **Antigravity 唤醒任务**和立即测试默认使用 ACP，通过兼容的 Antigravity CLI 发起唤醒。
- **Antigravity 账号**支持单个或批量移入回收站，并可恢复、导出、彻底删除或清空。
- **Antigravity Windows** 切号时可选同步独立 ACP 服务。重连后，新会话即可使用所选账号。 [#3277](https://github.com/jlcodes99/cockpit-tools/issues/3277)
- **Codex 授权**支持在 OAuth 和设备码登录时选择普通或无痕浏览器窗口。 [#3365](https://github.com/jlcodes99/cockpit-tools/pull/3365)
- **WorkBuddy AI** 在通用设置和平台快捷设置中提供独立的「切号共享本地会话」开关，默认开启。
- **LLMTR** 可作为 Codex、Claude Code 和 Claude Desktop 的模型供应商预设。 [#3356](https://github.com/jlcodes99/cockpit-tools/pull/3356)
- **Antigravity 提前自动切号通知**在按账号配额或积分阈值完成自动切号后发送系统通知（含切换前后账号、剩余额度及新建对话或重启客户端生效提示，并对同向账号对做 10 分钟去重）。 [#3379](https://github.com/jlcodes99/cockpit-tools/issues/3379)
- **Antigravity 桌面设置**可关闭额度胶囊，也可一键恢复客户端默认设置（英文、软件工程、请求审核、关闭额度胶囊）；四项均为默认原生态时启动客户端完全跳过本地调试端口与 CDP 注入，Cockpit 退出或关机时自动卸载已连接页面上的胶囊与汉化。 [#3354](https://github.com/jlcodes99/cockpit-tools/issues/3354)
- **Antigravity 按账号选择代理节点**支持从共用的加密代理资源目录中为单个账号绑定订阅分组或节点（复用 Mihomo 内核，绑定状态与路由策略同 Codex 独立隔离），通过账号固定的本地回环入口承载桌面端、IDE、CLI、多开实例以及账户检测与唤醒流量，并在节点失效或内核不可用时拒绝直连回退。 [#3360](https://github.com/jlcodes99/cockpit-tools/pull/3360)
- **Codex 账号管理**支持在卡片、列表与紧凑视图中直接展示并手动刷新关联 WorkBuddy 账号（`workbuddy_acp`）的个人或企业剩余积分，不暴露来源凭据且不新增额外后台轮询。 [#3358](https://github.com/jlcodes99/cockpit-tools/issues/3358)
- **Codex API 服务定价**支持分别设置 Fast 和 Ultrafast 的长上下文单价，留空的单价自动推算。请求详情显示客户端请求、实际发出、上游回报和用于估算的档位，以及记录的单价。 [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)
- **Codex API 账号池**支持为本地 OAuth 成员单独设置速度，以及独立设置 5 小时和每周额度预留。新请求使用选中成员的速度，旧的额度预留会沿用到两个窗口。 [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)

### 变更

- **T3 Code** 底部聊天输入框的额度与用量胶囊及弹框支持在 Cockpit 重启或重新开启注入开关后自动重连已运行的 T3 窗口；弹框将 `Five Hour Limit Remaining`、`Weekly Limit Remaining` 等窗口名称统一本地化，按当前语言与本地时区以「剩余倒计时 + 24 小时制时刻」展示重置时间（悬停显示完整本地时间与时区）并显示额度更新新鲜度；对话新回合完成后自动防抖刷新当前账号或网关额度，支持未显式绑定但唯一匹配同邮箱本地账号的手动与自动刷新，接入宿主断连心跳与刷新超时自愈，并与 Codex API 服务的启停、端口切换和用量入库实时联动展示。
- **Antigravity** 额度胶囊详情使用剩余时间显示 5 小时和每周额度的重置时间。 [#3371](https://github.com/jlcodes99/cockpit-tools/issues/3371)
- **Antigravity** 聊天输入框旁注入的状态胶囊默认显示流式速度（`tok/s`），缺失总输出 Token 时回退显示正文速度，点开详情仍保留全部三项速度指标。
- **Codex API 服务**移除「满载时持续重试」开关。此前已开启的用户也会回到常规的有限重试。

### 修复

- **实例设置**可以保存桌面端或 CLI 启动模式的修改。 [#3347](https://github.com/jlcodes99/cockpit-tools/pull/3347)
- **账号分组页签**在窄窗口自动换行，保留所有分组和管理按钮。 [#3340](https://github.com/jlcodes99/cockpit-tools/pull/3340)
- **Codex 桌面端**的会话因系统错误结束后，仍可自动切号。 [#3343](https://github.com/jlcodes99/cockpit-tools/pull/3343)
- **配置与接管恢复**隔离异常文件时先保留原件再按内容去重并最多保留最近 5 份副本；配置枚举、SQLite 账号摘要索引与接管备份遇到未知字段或局部损坏条目时按字段/条目回退恢复，恢复失败时保留原受管 `auth.json`，且 Codex `config.toml` 修复仅移除损坏的单个项目段。
- **账号鉴权与提前续期**不再将 Antigravity 唤醒的通用 `403` 或 Codex 刷新的无结构 `401` 误判为禁用或需重新登录；Antigravity、Codex 与 Grok 在提前续期窗口遇到临时故障时允许继续使用尚在有效期内的凭据完成切号与启动；Antigravity 配额查询在临时故障时保留上次确认的套餐与额度窗口，Trae 保活对超时、限流和 `5xx` 使用短退避重试。
- **Codex API 服务与实例网关**在单供应商实例未设显式白名单时支持透传目录外新模型，模型识图能力未知时原样保留图片发往上游，无推理上限时将已知推理档位交由上游裁决，支持自定义模型 ID 使用 `@` 与 `+`，允许在测试流或历史估值重算期间停用或重启服务，并保留供应商 URL 路径大小写。
- **客户端进程识别与实例并发**在 macOS 上按可执行文件路径匹配 T3 Code 与 ZCode、Windows Codex 排除辅助子进程与参数同名字串误判、Claude 切号仅等待默认实例；Qoder 在线续期期间不再阻塞其他实例停止或保存配置，并修复导入分组写入异常后按钮锁死及通用设置静默回读闪断问题。

- **Codex API 服务**在 Native Rust 网关确认请求尚未发出时延长临时连接故障的恢复机会，并在请求诊断中记录恢复结果。 [#3361](https://github.com/jlcodes99/cockpit-tools/pull/3361)

- **Codex 桌面端**自动切号后验证原会话是否开启新一轮，区分已提交与已启动，并支持在原会话尚未就绪时重试续跑。 [#3212](https://github.com/jlcodes99/cockpit-tools/issues/3212)

- **WorkBuddy 5.12+** 在 Windows 切号时识别新版安装目录，开启切号共享会话后，活动工作空间会随会话一起迁移。 [#3373](https://github.com/jlcodes99/cockpit-tools/pull/3373) · [#3374](https://github.com/jlcodes99/cockpit-tools/pull/3374)
- **Codex API 服务**的成员列表中，来源已不存在且邮箱相同的 Grok 旧绑定只显示一次。
- **托盘设置**取消勾选 Zed、ZCode 后会保持隐藏，macOS 原生菜单补齐 MiniMax Code、ZCode、Qoder CN 和 T3 Code 的图标。 [#3367](https://github.com/jlcodes99/cockpit-tools/pull/3367)
- **Codex API 服务**通过 Chat Completions 供应商续聊时保留 Gemini 工具调用签名，Codex 回放完整会话历史时也能恢复签名。 [#3362](https://github.com/jlcodes99/cockpit-tools/pull/3362)
- **Codex 额度同步**在「平台布局」中禁用 Codex 后，不再于后台扫描或修复账号存储。 [#3355](https://github.com/jlcodes99/cockpit-tools/issues/3355)
- **Codex API 服务**全面优化高可用与抗抖动容灾策略：单请求网络传输恢复上限提升至 12 次并在代理抖动时优先轮换备选账号；全协议路由（含普通对话、上下文压缩、Chat/Anthropic 转换与混合路由）遇到 `502/503/504` 时统一执行有界退避切号重试；非配额类瞬时错误改为短软冷却（`3–30s`、成功即清零）且在全池软冷却或原账号续聊时兜底放行（Fail-Open）不再本地拒单；开启会话亲和时若当前账号并发已满立即溢出分流至空闲账号，开启 HTTP/2 空闲探活清理半死连接，并将默认单号并发提升至 `4`、长等待流建立/空闲超时提升至 `120s` / `300s`。
- **Codex API 服务**在上游 Responses HTTP 流仅处于控制元数据阶段（含首包预缓冲窗口内，或向 Codex 客户端发出控制事件后、尚未产生任何文本/推理/工具输出前）遇到网络或 TLS 断流时自动重开连接恢复（控制帧阶段最多重开两次，不再因携带 `web_search` 等工具声明、`x-codex-turn-state` 或 `previous_response_id` 拒绝恢复）；已开始产生实质输出时仍停止同流拼接并交由客户端重连兜底。 [#3291](https://github.com/jlcodes99/cockpit-tools/issues/3291)
- **Codex 会话用量与会话管理**加快大量历史会话的全量重扫，以及展开项目分组时的 Token 统计（路径缓存未命中时优先查询 `state_5.sqlite` 并复用持久化检查点与有界并行读取，压缩会话也能受益）。用量趋势按天展示预估费用。 [#3345](https://github.com/jlcodes99/cockpit-tools/issues/3345) · [#3346](https://github.com/jlcodes99/cockpit-tools/pull/3346)
- **Codex 桌面端**通过 Cockpit 切换到绑定 OAuth 的 API Key 后，登录账号额度耗尽时仍可发送文本。API 服务沿用同样的可发送行为，上游额度错误在提交请求后显示。 [#3111](https://github.com/jlcodes99/cockpit-tools/issues/3111)
- **Codex 桌面端**使用 API 服务时，原生「使用情况」显示登录账号真实的 5 小时和每周额度。该账号剩余 0% 时仍可提交请求，由 API 服务判断能否执行。 [#3366](https://github.com/jlcodes99/cockpit-tools/issues/3366)
- **Codex API 服务与实例网关**保存 DeepSeek 会话时保留完整的推理摘要，历史库一次性清洗同步移除非 GPT 推理签名并将结构化 `reasoning_text` 保留为摘要，且流式首包后返回 `invalid_encrypted_content` 时按归一化后的 wire 条目 ID 匹配修复，降低从 API 切回 ChatGPT 账号续聊时的校验失败。继续使用 DeepSeek 时仍能恢复工具续聊所需的推理正文。 [#3068](https://github.com/jlcodes99/cockpit-tools/issues/3068)
- **Codex API 服务**修复上游 WebSocket 空闲断开或复用连接在首事件前断连时直接向客户端返回 `502 upstream_websocket_lost` 的问题：空闲断连改为在下一轮自动展开历史并重建上游连接，复用连接首事件前断连在网络恢复预算内自动重连一次；同时将 WebSocket 建连接入有界网络恢复上限，并将 HTTP 与 WebSocket 接管配置的默认 `stream_max_retries` 统一提升至 `2`、`request_max_retries` 设为 `1`，在维护与重新接管时平滑升级历史受管值并保留用户显式修改的重试配置。 [#3349](https://github.com/jlcodes99/cockpit-tools/issues/3349)
- **Codex API 服务**加强历史检查点非前缀合并校验，拒绝将含工具调用/推理项的非增量片段或已存在 `call_id` 的重复工具结果直接拼接到历史中，避免续接生成重复工具历史。 [#3141](https://github.com/jlcodes99/cockpit-tools/issues/3141)
- **Antigravity 账户检测与唤醒**修复独立版官方 Language Server 传入 `--subclient_type hub` 导致忽略 `JETSKI_OAUTH_TOKEN`、退回读取系统凭据中单一桌面端账号而引发跨账号串号及批量误判 TOS 违规的问题；同时为唤醒网关启动上下文增加请求级 `contextId` 绑定防队列错位、限制批量检测并发数、按单次会话隔离并自动清理独立版 `--gemini_dir` 目录，并接入 Antigravity 按账号独立出口代理配置。 [#3351](https://github.com/jlcodes99/cockpit-tools/issues/3351)
- **Qoder 与 Qoder CN** 修复仅续期 Token 时误刷新额度更新时间、`.qoder-versions` 版本化目录进程漏检导致切号被覆盖、系统配额预警通知标题误显示为 `Antigravity IDE`、国内版从本机导入后未标记当前账号、`qoder_cn` 区域标记仅读取用户信息载荷以及批量刷新统计分母未按当前区域过滤的问题。 [#3352](https://github.com/jlcodes99/cockpit-tools/pull/3352)
- **WorkBuddy AI** 在切号迁移本地会话、活动工作空间和置顶任务前校验本地备份。若后续保存新登录状态失败，错误信息会显示备份位置。 [#3233](https://github.com/jlcodes99/cockpit-tools/issues/3233) · [#3364](https://github.com/jlcodes99/cockpit-tools/pull/3364)
- **MiniMax Code** 修复多区域命名空间并存时认证作用域解析忽略目标账号区域及目录回退路径层级错误的问题；同时在精确路径未匹配到进程但系统仍检测到 MiniMax Code 运行时拒绝静默跳过关闭，防止旧进程退出回写覆盖新登录态。 [#3199](https://github.com/jlcodes99/cockpit-tools/issues/3199)

## [1.5.3] - 2026-11-27

### 新增
- **Antigravity 按账号独立出口代理** 支持为单个 Antigravity 账号绑定独立出口代理地址（`http` / `https` / `socks5` / `socks5h`），覆盖桌面端、IDE、CLI 及多开实例启动链路，未配置时跟随设置中的全局代理。 [#3335](https://github.com/jlcodes99/cockpit-tools/pull/3335)
- **Antigravity 会话详情**展示逐轮请求上下文，按输入、缓存读取和缓存写入拆解最大增幅，并在时间线标出有记录的压缩步骤。
- **Antigravity 桌面端**从 Cockpit Tools 启动后可将设置、项目、快捷键、登录、插件、浏览器、自动任务、预览及操作状态切换为简体中文。模型菜单保留官方的 Orchestrator 标签和模型名称。
- **Antigravity** 聊天输入框旁的额度会随 Orchestrator 中选定的模型更新，也支持独立列出的 Neon、Carbon 和 Argon 选项。
- **Antigravity 常用设置**支持选择桌面语言、页面布局和本机默认权限。通过 Cockpit 启动时默认应用「软件工程」和「自动」。
- **Qoder CN** 完整接入国内站（`qoder.com.cn`）独立渠道，支持独立加密凭据存储、设备 OAuth 登录、桌面端与 CLI 原生切号、配额预警、每日签到以及仪表盘与托盘集成。 [#3323](https://github.com/jlcodes99/cockpit-tools/pull/3323)
- **Qoder CN 客户端选择**支持切换账号并启动所选客户端。macOS 上可选择桌面端、IDE 或 CLI。
- **Qoder 国际版桌面端**在 macOS 上支持本机导入账号，以及切换账号并启动客户端。
- **T3 Code** 支持一键绑定和切换 Qoder 国际版及国内版账号，显示剩余额度，并为每个提供方实例保存独立的登录配置。
- **WorkBuddy → Codex** 新增可选的原生工具执行桥接（DelegateTool），支持固定来源专属 Key、实时模型与推理强度选择、独立 `CODEX_HOME` 配置以及安全的撤销与恢复。 [#3312](https://github.com/jlcodes99/cockpit-tools/pull/3312)
- **Codex API 服务**支持在号池成员中为单个账号覆盖并发上限（`0` 为不限，`1–64` 为上限，留空沿用全局并发数）。 [#3268](https://github.com/jlcodes99/cockpit-tools/issues/3268)
- **Codex / Claude** 模型供应商新增 **onomeo** 预设。 [#3311](https://github.com/jlcodes99/cockpit-tools/pull/3311)

### 变更

- **切号与多开**自动完成客户端首次启动初始化，应用所选账号后按需重启。空白多开实例可在第一次启动前保存绑定账号。
- **Qoder 与 Qoder CN** 的客户端选择弹框与 Antigravity 对齐，可分别配置启动路径，并通过「切换并启动」打开所选客户端，桌面端和 IDE 使用各自的官方图标。同步更新 Cursor、Kiro、MiniMax Code、Trae 和 GitHub Copilot 的平台图标。
- **T3 Code** 简化账号总览，移除设置栏左侧的标题和图标。

### 修复

- **Windows 上的 WorkBuddy → Codex** 清理桥接子进程时不会弹出控制台窗口。
- **T3 Code** 的「菜单栏显示」设置正常生效，可在 macOS 菜单栏查看额度，并从托盘菜单刷新。 [#3332](https://github.com/jlcodes99/cockpit-tools/issues/3332)
- **Claude 及其他受支持的平台**可保存默认实例的桌面端或 CLI 启动方式。 [#3339](https://github.com/jlcodes99/cockpit-tools/issues/3339)
- **Codex 与各平台的账号分组**在空间不足时自动换行，保持分组标签和管理按钮可见。 [#3333](https://github.com/jlcodes99/cockpit-tools/issues/3333)
- **Antigravity 2.x 桌面端版本检测**在全平台优先读取 `app.asar/package.json` 元数据，避免从 1.x 原地覆盖安装残留的旧 `product.json` 导致桌面端版本识别错误。 [#3334](https://github.com/jlcodes99/cockpit-tools/pull/3334)
- **Antigravity** 托盘和 macOS 菜单栏会显示当前配额池，去掉重复的额度行，并在无法获取 AI Credits 数量时隐藏该项。 [#3336](https://github.com/jlcodes99/cockpit-tools/issues/3336) · [#3337](https://github.com/jlcodes99/cockpit-tools/pull/3337)
- **Antigravity 套餐徽章**将 `g1-ultra-tier`、`g1-pro-tier`、`g1-plus-tier`、`free-tier`、`standard-tier` 等账号层级 ID 映射为标准套餐名称（如 `ULTRA`、`PRO`、`PLUS`、`FREE`），悬停可查看原始层级 ID，账号页、总览、弹窗及原生菜单展示保持一致。
- **Antigravity 切号**只启动或重启账号弹框中选中的客户端。是否启动由弹框按钮决定，设置中移除了「切换时启动 Antigravity IDE」开关。
- **Codex API 服务**在路由选号失败时区分“兼容账号全部冷却/命中本地额度保留”与“模型无兼容账号”，使网络恢复窗口上限不低于用户设置的流打开超时，并在超大请求体于响应前超时时在报错及请求详情中提示请求体积与压缩会话建议。
- **Codex API 服务**对 ≥ 8 MiB 的原生大请求在持续发包时按发包进展有界延展 `open_timeout`（最多额外 1 个窗口且不突破总超时与安全重试边界），并在 zstd 请求压缩时去掉冗余的整份明文拷贝以降低峰值内存。 [#3342](https://github.com/jlcodes99/cockpit-tools/pull/3342)
- **Codex 自动切号**将配额耗尽后遗留的 `systemError` 桌面会话视为非活跃空闲态，避免自动切号被永久拦截，并在等待空闲时记录暂缓原因日志。 [#3321](https://github.com/jlcodes99/cockpit-tools/issues/3321)
- **Codex API 服务**在开启会话亲和且携带完整内联对话跨供应商切模型时，允许重新路由到可用账号，不再返回 `409 account_binding_unavailable`。 [#3319](https://github.com/jlcodes99/cockpit-tools/issues/3319) · [#3331](https://github.com/jlcodes99/cockpit-tools/pull/3331)
- **Codex API 服务**在 Responses 转 Chat 时不再透传 `client_metadata`，并在严格校验的 Chat 上游明确拒绝可选提示字段时自动剔除后重试一次。 [#3329](https://github.com/jlcodes99/cockpit-tools/issues/3329) · [#3330](https://github.com/jlcodes99/cockpit-tools/pull/3330)
- **Codex API 服务**在 `GET /v1/cockpit/quota` 汇总中将配额窗口冷却中的账号计入冷却数，与路由和健康快照保持一致。 [#3322](https://github.com/jlcodes99/cockpit-tools/pull/3322)
- **Claude Desktop** 将隐藏 Electron 探测刷新出的 Cookie 持久化写回受管资料快照，避免后续静默刷新额度持续失败或触发冷却。 [#3318](https://github.com/jlcodes99/cockpit-tools/issues/3318) · [#3327](https://github.com/jlcodes99/cockpit-tools/pull/3327)
- **Claude CLI** 刷新额度时只从已绑定的 CLI 实例同步本地登录凭据，避免影响默认终端的独立登录。 [#3338](https://github.com/jlcodes99/cockpit-tools/issues/3338)
- **Antigravity 唤醒**在 Windows 未配置显式代理环境变量时复用系统手动代理及绕过规则，避免规则模式代理下语言服务器启动超时。 [#3326](https://github.com/jlcodes99/cockpit-tools/pull/3326)
- **T3 Code** 在 Windows 上兼容检测安装于 `t3code` 目录下的 `T3 Code (Beta).exe` 与 `T3 Code (Nightly).exe`。 [#3324](https://github.com/jlcodes99/cockpit-tools/issues/3324) · [#3328](https://github.com/jlcodes99/cockpit-tools/pull/3328)
- **CodeBuddy CLI** 在 Windows 上以读写权限打开控制台句柄，避免 Node CLI 误判非 TTY 而直接退出。 [#3316](https://github.com/jlcodes99/cockpit-tools/pull/3316)
- **Trae** 在 Windows 切号与冷启动实例时不再强制传入窗口参数，使 Trae 自身的 `window.startupWindowType` 设置正常生效。 [#3315](https://github.com/jlcodes99/cockpit-tools/pull/3315)
- **Windows 终端**在 `pwsh` 不在 `PATH` 时自动识别 Microsoft Store 别名与 `Program Files` 安装路径，并正确以交互控制台窗口启动。 [#3314](https://github.com/jlcodes99/cockpit-tools/pull/3314)

## [1.5.2] - 2026-11-26

### 新增

- **T3 Code** 账号总览新增「常用设置」，可切换客户端语言、调整隐私选项和拖动排列平台分组。重启 Cockpit Tools 后仍会保留自定义顺序。
- **T3 Code** 隐私设置支持单独开关禁止追踪、产品使用分析、连接追踪和 Agent 活动推送，也支持一键开启或关闭遥测。关闭遥测后，手机仍可配对并实时通信。禁止追踪、使用分析和连接追踪的选择适用于由 Cockpit Tools 启动的默认实例。
- **Codex 会话用量**有本地 API 服务指标时显示首字响应时间和输出速度（TPS），「今天」的趋势按小时统计。 [#3313](https://github.com/jlcodes99/cockpit-tools/issues/3313)
- **Codex API 服务**的请求详情可查看已记录的历史拒绝诊断，包括条目数量以及压缩和恢复信息。 [#3141](https://github.com/jlcodes99/cockpit-tools/issues/3141) · [#3295](https://github.com/jlcodes99/cockpit-tools/pull/3295)
- **Antigravity 会话用量**新增 API 等价参考费用、缓存节省、365 天活跃热力图及上下文与工具审计。可选钩子可在压缩后回灌近期上下文。
- **WorkBuddy** 额度卡片新增客户端日志来源，与主动探测一起展示限流信息。有数据时显示受影响的账号、模型及恢复时间。 [#3214](https://github.com/jlcodes99/cockpit-tools/issues/3214)
- **Codex 模型供应商**新增 TrustedRouter 预设。 [#3300](https://github.com/jlcodes99/cockpit-tools/pull/3300)

### 修复
- **Codex API 服务**在同一对话跨供应商切模型时，可用完整输入或有效检查点继续压缩上下文。 [#3319](https://github.com/jlcodes99/cockpit-tools/issues/3319)
- **Codex 自动切号**在新额度成功保存后触发评估，冷启动后后台服务暂未识别到运行中的 Codex 实例时也可评估。 [#3321](https://github.com/jlcodes99/cockpit-tools/issues/3321)
- **Codex API 服务**重试 HTTP 请求、重新建立 WebSocket 连接及执行 OAuth 生图请求时，使用当前尝试的准备时限。持续重试覆盖更多上游满载场景，包括长会话和压缩请求。 [#3304](https://github.com/jlcodes99/cockpit-tools/issues/3304) · [#3320](https://github.com/jlcodes99/cockpit-tools/pull/3320)
- **Codex API 服务**补齐 ChatGPT OAuth 批量生图的请求张数。旧版 `/v1/responses/compact` 入口兼容当前上游压缩协议，压缩后可继续对话。
- **Codex API 服务**保留 Responses 支持的 `include` 字段，Chat 流式回复保留各自独立的输出项。Claude Code 可通过网关发现、调用并续用延迟加载工具。文献检索被拒绝时，可用账号仍可用于其他请求。
- **Codex API 服务**续聊保留 IDE 和终端上下文。切换窗口时，无 `call_id` 的宿主消息可在受影响的路由上继续走 HTTP 续聊。 [#3308](https://github.com/jlcodes99/cockpit-tools/issues/3308)
- **Codex API 服务**在系统代理探测较慢或繁忙时避免集中返回 503 和 504，并记录路由决策供排查。 [#3310](https://github.com/jlcodes99/cockpit-tools/issues/3310)
- **Codex API 服务**在 ChatGPT OAuth 回报通用档位时，按实际请求的 Fast 或 Ultrafast 档位估算参考费用。 [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)
- **Antigravity 唤醒**兼容官方 2.35.x 语言服务器的启动方式，恢复 Flash 唤醒，并将上游升级提示记录为失败。 [#3303](https://github.com/jlcodes99/cockpit-tools/issues/3303)
- **Antigravity 切号**遇到导入的 OAuth 凭据缺少新版桌面客户端所需权限时，会记录诊断提示。 [#3288](https://github.com/jlcodes99/cockpit-tools/issues/3288)
- **Antigravity IDE** 切换模型后继续显示上下文和速度读数，并改进正文速度和流式速度的统计。
- **Codex 切号与项目修复**保留 Codex Desktop 26.1120 及以上版本的工作区分区和会话归属。 [#3221](https://github.com/jlcodes99/cockpit-tools/issues/3221)
- **Codex 多开实例**的内置浏览器应用该实例自定义的内网绕过规则。 [#3089](https://github.com/jlcodes99/cockpit-tools/issues/3089)
- **Windows 上的 Claude Desktop** 缺少授权导出时，可使用匹配的已登录资料刷新额度，支持客户端运行期间刷新。 [#3318](https://github.com/jlcodes99/cockpit-tools/issues/3318)
- **macOS 上的 Qoder** 等待钥匙串授权，同一次查询避免重复弹窗。刷新额度后，两处时间显示会同步更新。 [#3317](https://github.com/jlcodes99/cockpit-tools/issues/3317) · [#3305](https://github.com/jlcodes99/cockpit-tools/pull/3305)
- **WorkBuddy → Codex** 已接入账号可正常刷新额度，也可通过原生 API 服务发送文本请求。直接启动 Codex 时会提示支持的接入方式。 [#3298](https://github.com/jlcodes99/cockpit-tools/issues/3298) · [#3301](https://github.com/jlcodes99/cockpit-tools/pull/3301)
- **ZCode** 切换 BigModel OAuth 账号时正确选中当前供应方和套餐。 [#3296](https://github.com/jlcodes99/cockpit-tools/pull/3296)

### 变更
- **T3 Code** 账号总览对齐账号、额度、连接状态和操作列，并优化添加账号与设置弹框的布局。
- **侧边栏**在空间不足时滚动，平台条目保持可读。平台排序和常驻项仍可在「更多 → 管理平台布局」调整。 [#3292](https://github.com/jlcodes99/cockpit-tools/issues/3292)
- **WorkBuddy 与 ZCode** 的「接入 Codex」改用紧凑图标，悬停可查看完整操作名称。

## [1.5.1] - 2026-11-26

### 新增

- **中转站 → Gemini CLI**：选择已保存的密钥和它支持的 Gemini 模型，预览后即可写入本机并切换到 API Key 认证。写入时保留其他配置项和已有备份。 [#3104](https://github.com/jlcodes99/cockpit-tools/issues/3104)
- **T3 Code** 的「添加账号」可选择 Cockpit 的 Codex API 服务。账号选择器和总览都显示账号池合计的 5 小时、每周剩余额度，多账号合计超过 100% 时显示实际数值。
- **模型供应商**新增 TeamoRouter 预设，适用于 Codex、Claude Code 和 Claude Desktop。 [#3280](https://github.com/jlcodes99/cockpit-tools/pull/3280)
- **ZCode → Codex**：已启用个人 Start Plan 的 Z.ai OAuth 账号可接入原生网关。套餐信息缺失时会提示刷新额度，BigModel Coding / Team Plan 则提示使用项目 API Key 接入。 [#3272](https://github.com/jlcodes99/cockpit-tools/pull/3272)
- **WorkBuddy → Codex**：可用已保存的账号发送独立的纯文本请求。网关收到完整回复后返回文本，并在请求完成或取消后尝试清理临时会话。 [#3282](https://github.com/jlcodes99/cockpit-tools/pull/3282)

### 变更

- **Antigravity IDE** 的切号和实例启动弹框会提示，IDE 2.6 及以上版本的所有实例共用 Google 登录。 [#3232](https://github.com/jlcodes99/cockpit-tools/issues/3232)
- **Antigravity** 的 Gemini 4 Argon 模型改用 Gemini 共享额度，保留已有的自定义模型分组。自动切号、Antigravity 和 T3 Code 的输入栏都会忽略缓存中已停用的 Argon 额度，避免旧的 0% 影响显示或切号。 [#3271](https://github.com/jlcodes99/cockpit-tools/pull/3271)

### 修复

- **Codex 原生 API 服务**在新版认证（官方第三方授权）模式下完整识别 `response.failed`（含 `server_error` / `rate_limit_exceeded`）、扁平 SSE `error` 事件及 `reasoning.summary = "none"` 握手流中的 Subscription Sharing 额度耗尽错误，自动将该官方授权标记为冷却并切换到账号池中的其他可用账号，避免流中途断开与任务卡住。 [#2866](https://github.com/jlcodes99/cockpit-tools/issues/2866)
- **Codex 原生 API 服务**将会话续接检查点收敛为有界自包含热缓存，移除会无限增长的持久拆块历史归档表；启动时若检测到超大旧版 `identity.sqlite` 会自动保留活跃身份映射与最近会话并无损瘦身重建。后台维护在有活跃请求或前台占用连接时自动让路并限制单批耗时，服务运行期间不触发整库压缩。 [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044) · [#3289](https://github.com/jlcodes99/cockpit-tools/pull/3289)
- **WorkBuddy** 刷新未保存域名的账号时会使用官方认证端点的域名，已有企业域名仍优先使用。 [#2979](https://github.com/jlcodes99/cockpit-tools/issues/2979)
- macOS 的 **Claude Desktop** 账号页快捷设置现可直接开启「切号时同步 Code 会话列表」，与通用设置共用同一开关。 [#3102](https://github.com/jlcodes99/cockpit-tools/issues/3102)
- 在**「添加至 API 服务」**中，仅普通 ChatGPT 账号显示额度。API 密钥、中转站和 Grok 账号仍显示请求次数，隐藏容易误读的「5h 0%」或「共享额度 0%」。
- **macOS 上的 Codex Desktop 26.1120** 可再次加载原生下一步预测。 [#3278](https://github.com/jlcodes99/cockpit-tools/issues/3278)
- **Codex SSH** 能读取新版桌面端保存的连接和自动连接设置。冷启动时，即使主机已经重连，也能核验切换后的账号。 [#3286](https://github.com/jlcodes99/cockpit-tools/pull/3286)

## [1.5.0] - 2026-11-25

### 重磅更新 · T3 Code 账号管理

- **把 Cockpit 里已保存的账号一键添加到 T3 Code。** 打开「T3 Code → 账号配置」，选择受支持的账号，点击「添加账号」即可接入本机 T3 Code。支持 Antigravity、Codex、Claude Code、Grok、WorkBuddy、WorkBuddy AI、CodeBuddy、CodeBuddy CN 和 MiniMax Code。
- **集中管理已接入的账号。** 总览按平台展示账号、订阅和剩余额度，余额、积分和百分比按原单位显示。可添加并行账号、移除账号或设为默认。默认账号排到组内首位，相关提供方空闲时自动应用。也可以在总览里直接启动或重启 T3 Code。
- **在聊天中查看额度和上下文占用。** Antigravity 桌面版和 T3 Code 的底栏会随所选模型显示用量。T3 Code 中的 Antigravity 会话和通过 Cockpit Codex API 服务运行的 Codex 会话可直接查看上下文占用百分比和输出速度，其他提供方显示各自额度。Antigravity 会话底栏显示正文速度，点开可查看同一回复的正文速度、含思考总速度和流式速度。
- **在 Cockpit 配置 T3 Code。** 可设置界面语言、新对话的模型与推理强度、通知、启动路径和额度胶囊。本机 T3 Code 可使用 Cockpit 已配置的 CLI 路径，缺少运行环境时可从账号总览进入安装或路径设置。

### 新增

- **账号自动化**支持用 CLI 查询账号和额度、切换账号，并管理 Codex API 服务成员。脚本可直接读取结构化输出。
- **Codex 会话用量**可按模型、实例和项目筛选，也可从分类统计跳到对应请求。本机统计和官方累计用量分开显示，扫描期间仍可查看已有统计。
- **Codex SSH 同步**支持在远端使用本机 Codex API 服务和模型目录。切换账号时保留自动连接设置，退出同步时自动恢复远端配置。 [#3211](https://github.com/jlcodes99/cockpit-tools/pull/3211)
- **模型供应商**新增 AIGROW、Lazu 和 WorldRouter 预设，适用于 Codex、Claude Code 和 Claude Desktop。Codex 还新增 Atlas Cloud 预设，并支持绑定已保存的 ZCode API Key。 [#3223](https://github.com/jlcodes99/cockpit-tools/pull/3223) · [#3249](https://github.com/jlcodes99/cockpit-tools/pull/3249) · [#3258](https://github.com/jlcodes99/cockpit-tools/pull/3258) · [#3263](https://github.com/jlcodes99/cockpit-tools/pull/3263) · [#3243](https://github.com/jlcodes99/cockpit-tools/pull/3243)
- **Antigravity、CodeBuddy 和 CodeBuddy CN** 的启动预览可直接检测、选择和保存客户端路径，保存后可继续原来的启动操作。
- **WorkBuddy 和 WorkBuddy AI** 的账号卡片会提示 24 小时内到期的积分，悬停可查看明细。CodeBuddy CN 的账号卡片可按类别查看积分。 [#3247](https://github.com/jlcodes99/cockpit-tools/pull/3247) · [#3250](https://github.com/jlcodes99/cockpit-tools/pull/3250)
- **Qoder CN** 的账号可与国际版分开管理，凭据独立加密保存。 [#3193](https://github.com/jlcodes99/cockpit-tools/pull/3193)
- **macOS 菜单栏**新增紧凑双行额度布局，可在设置中切换并预览。 [#3253](https://github.com/jlcodes99/cockpit-tools/pull/3253)

### 变更

- **账号导航和筛选**支持全选标签、在侧边栏展示全部已选平台，并在窄窗口中换行排列筛选和操作按钮。 [#3248](https://github.com/jlcodes99/cockpit-tools/issues/3248) · [#3158](https://github.com/jlcodes99/cockpit-tools/pull/3158) · [#3191](https://github.com/jlcodes99/cockpit-tools/pull/3191)
- **大量账号导出**使用精简的 JSON 预览，复制和下载提供完整内容。 [#3192](https://github.com/jlcodes99/cockpit-tools/pull/3192)
- **Antigravity 账号**的列表和待授权账号 JSON 导入支持标签与备注，紧凑卡片可查看可用 AI 积分。暂时刷新不到套餐时，继续显示上次确认的套餐。 [#3202](https://github.com/jlcodes99/cockpit-tools/issues/3202)
- **Antigravity 自动切号**的「任一分组」条件按 Google 返回的实际共享额度组判断，额度分组变化会随刷新生效。
- **Codex 账号**导入 OAuth 账号时可先查额度，绑定时可单独筛选候选。Team 和 Business 账号用登录邮箱区分，账号卡片的拖拽排序在重启后也会保留。 [#3182](https://github.com/jlcodes99/cockpit-tools/pull/3182) · [#3227](https://github.com/jlcodes99/cockpit-tools/issues/3227) · [#3252](https://github.com/jlcodes99/cockpit-tools/pull/3252) · [#3230](https://github.com/jlcodes99/cockpit-tools/pull/3230) · [#3237](https://github.com/jlcodes99/cockpit-tools/pull/3237)
- **Codex 的双窗口套餐**可在账号卡片和 macOS 额度菜单查看 5 小时与每周剩余额度和重置时间，菜单栏状态也显示对应额度。 [#3203](https://github.com/jlcodes99/cockpit-tools/issues/3203) · [#3204](https://github.com/jlcodes99/cockpit-tools/pull/3204) · [#3219](https://github.com/jlcodes99/cockpit-tools/issues/3219) · [#3220](https://github.com/jlcodes99/cockpit-tools/pull/3220) · [#3225](https://github.com/jlcodes99/cockpit-tools/pull/3225)
- **Codex 模型管理**支持为自定义和第三方模型选择适用的推理档位，包括兼容模型的 `max` 和 `ultra`。绑定 API 服务或刷新模型目录时会保留选择，切回「跟随官方」可恢复官方档位。兼容的 Codex CLI 在绑定 API 服务后会自动加载模型目录。 [#3254](https://github.com/jlcodes99/cockpit-tools/issues/3254) · [#3265](https://github.com/jlcodes99/cockpit-tools/issues/3265) · [#3238](https://github.com/jlcodes99/cockpit-tools/pull/3238)
- **Codex 请求记录**区分本机与远端 API 服务，显示本机请求使用的账号和失败原因。桌面版与 API 服务使用一致的速度标签。 [#3228](https://github.com/jlcodes99/cockpit-tools/issues/3228) · [#3229](https://github.com/jlcodes99/cockpit-tools/pull/3229)
- **Codex API 服务**支持符合条件的 Team 和 Business 账号在套餐额度用完后继续使用工作区积分。过期和冗余的会话历史会自动清理，清除统计可释放相关日志和历史占用的空间。 [#3257](https://github.com/jlcodes99/cockpit-tools/issues/3257) · [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044) · [#3246](https://github.com/jlcodes99/cockpit-tools/issues/3246)
- **Codex 的 Windows 代理设置**可查看和编辑客户端代理环境变量，支持恢复原配置和按需检查代理的出口国家。 [#3171](https://github.com/jlcodes99/cockpit-tools/issues/3171) · [#3172](https://github.com/jlcodes99/cockpit-tools/pull/3172)
- **从源码构建桌面安装包**时，缺少界面入口或其引用的资源会直接停止构建并提示原因。 [#3284](https://github.com/jlcodes99/cockpit-tools/pull/3284)

### 修复

- 修复新版 ChatGPT 桌面客户端使用 API Key 时可能卡在启动页的问题。支持的模型可在客户端打开后通过原生菜单切换标准、快速和超快。
- Windows 同时打开 ChatGPT 和 Codex 时，修复其他应用进程误拦住 Codex 切号的问题。 [#3205](https://github.com/jlcodes99/cockpit-tools/issues/3205)
- Codex 会按工作区订阅显示到期时间，刷新失败时会注明待确认。重新授权时会核对已有账号，保护已由其他账号使用的邮箱。 [#3217](https://github.com/jlcodes99/cockpit-tools/pull/3217)
- Codex 能复制包含续接会话历史的实例，并修复新版客户端生成的会话索引。快速修复支持压缩历史文件，遇到已缺失的历史文件时会跳过对应会话。 [#3179](https://github.com/jlcodes99/cockpit-tools/pull/3179) · [#3260](https://github.com/jlcodes99/cockpit-tools/issues/3260) · [#3262](https://github.com/jlcodes99/cockpit-tools/pull/3262) · [#3259](https://github.com/jlcodes99/cockpit-tools/issues/3259)
- 修复 Codex 模型管理在应用启动时意外创建未使用的 Codex 配置目录的问题。 [#3244](https://github.com/jlcodes99/cockpit-tools/issues/3244) · [#3245](https://github.com/jlcodes99/cockpit-tools/pull/3245)
- Codex API 服务按成员优先级路由请求和搜索。支持的模型可通过本机 API 服务使用原生网页搜索。 [#3210](https://github.com/jlcodes99/cockpit-tools/issues/3210) · [#3215](https://github.com/jlcodes99/cockpit-tools/pull/3215)
- 修复部分 Codex Chat 中转压缩上下文失败，以及部分 API 服务请求提前结束时未正确报告中断的问题。 [#3190](https://github.com/jlcodes99/cockpit-tools/issues/3190) · [#3196](https://github.com/jlcodes99/cockpit-tools/pull/3196) · [#3188](https://github.com/jlcodes99/cockpit-tools/issues/3188) · [#3201](https://github.com/jlcodes99/cockpit-tools/pull/3201)
- **Codex API 服务**在普通请求首次发生网络错误后最多恢复 120 秒，连续失败 4 次也会结束并明确提示网络故障。Cockpit 管理的 Codex 连接由服务统一重试。回复已开始输出后若中途断开，需要手动重试。 [#3284](https://github.com/jlcodes99/cockpit-tools/pull/3284)
- Antigravity 的唤醒任务和手动测试会使用所配置的默认传输方式。通过独立版唤醒时使用选定账号，修复缺少认证提供方的报错。 [#3256](https://github.com/jlcodes99/cockpit-tools/pull/3256) · [#3255](https://github.com/jlcodes99/cockpit-tools/issues/3255)
- 刷新从 Claude CLI 导入的账号时，可使用官方 CLI 为同一账号和组织更新的登录凭据。 [#3226](https://github.com/jlcodes99/cockpit-tools/issues/3226)
- WorkBuddy 和 CodeBuddy CN 的模型探测可正常展示模型选择和测试结果，批量探测会跳过已下线的模型。 [#3231](https://github.com/jlcodes99/cockpit-tools/pull/3231) · [#3213](https://github.com/jlcodes99/cockpit-tools/issues/3213) · [#3216](https://github.com/jlcodes99/cockpit-tools/pull/3216)
- WorkBuddy 在 Windows 上识别正确的客户端启动程序。切号时可重新选择 `WorkBuddy.exe`，相关进程无法退出时会显示实际使用的程序路径。 [#3264](https://github.com/jlcodes99/cockpit-tools/pull/3264)
- 保存过 CodeBuddy CLI 启动配置后，可以正常删除 Codex 等平台的已管理实例。
- macOS 在外接屏重新打开应用时会恢复窗口尺寸。从托盘打开窗口也会遵循隐藏程序坞图标的设置，程序坞和托盘图标可独立设置。 [#3234](https://github.com/jlcodes99/cockpit-tools/issues/3234) · [#3235](https://github.com/jlcodes99/cockpit-tools/pull/3235) · [#3266](https://github.com/jlcodes99/cockpit-tools/pull/3266)
- macOS 无法从临时挂载位置自动更新时，会提示把应用移到「应用程序」后重试。 [#3183](https://github.com/jlcodes99/cockpit-tools/pull/3183)
- 修复 Arch Linux 使用 Mesa 26 时 AppImage 可能崩溃的问题。 [#3187](https://github.com/jlcodes99/cockpit-tools/issues/3187) · [#3218](https://github.com/jlcodes99/cockpit-tools/pull/3218)

## [1.4.2] - 2026-11-18

### 新增
- **Codex**：默认模型目录新增 GPT-6.2 Sol 和 GPT-6.2 Astra。API 服务按官方价格估算这两款模型的用量费用，并支持后台定期更新和手动刷新模型及价格。绑定 API 服务的兼容 Codex 桌面实例通过 Cockpit 重新启动一次后，可在运行中刷新模型选择器。
- **Antigravity**：查看本地会话的 Token 用量、趋势、分布和逐轮明细，估算值单独展示。
- **供应商预设**：为 Codex、Claude Code 和 Claude Desktop 新增 Requesty。
- **macOS 菜单栏**：可选择左键打开额度菜单或主窗口，右键始终打开额度菜单。 [#3129](https://github.com/jlcodes99/cockpit-tools/issues/3129)
- **Codex 会话续跑**：可为桌面和 CLI 实例指定本地会话和续跑提示。桌面版还可继续上次关闭前查看的会话。 [#897](https://github.com/jlcodes99/cockpit-tools/issues/897)
- **Codex API 服务**：可建立命名账号池并将客户端 Key 绑定到指定池。更改池成员后，关联 Key 同步使用新的账号范围。 [#1195](https://github.com/jlcodes99/cockpit-tools/issues/1195)
- **Codex API 服务**：客户端 Key 可按本地自然月统计 Token 并设置提醒。达到阈值后仍可继续请求。 [#1193](https://github.com/jlcodes99/cockpit-tools/issues/1193)
- **Codex API 服务**：用量统计和请求日志可查看输入字符数与 Token 用量，并按账号和高用量筛选日志。 [#660](https://github.com/jlcodes99/cockpit-tools/issues/660)
- **Codex 模型供应商**：新增 Ollama 本机与 Ollama Cloud 预设，可配置自定义额度查询。 [#1954](https://github.com/jlcodes99/cockpit-tools/issues/1954) · [#1421](https://github.com/jlcodes99/cockpit-tools/issues/1421)
- **Codex 快捷配置**：支持设置新子代理的默认模型与推理强度，也可选用本地系统指令文件。 [#1847](https://github.com/jlcodes99/cockpit-tools/issues/1847) · [#2277](https://github.com/jlcodes99/cockpit-tools/issues/2277)
- **WorkBuddy 会话管理**：工作区目录改名后，可按实例批量重绑会话，恢复主会话和子会话历史。 [#2426](https://github.com/jlcodes99/cockpit-tools/issues/2426)
- **Cockpit CLI**：支持列出和切换已保存的 Codex 账号。Codex 和 Cursor 可按唯一邮箱切换，支持 JSON 输出。Linux x86_64 与 aarch64 提供可在无桌面环境运行的独立 CLI 压缩包。 [#1897](https://github.com/jlcodes99/cockpit-tools/issues/1897) · [#1998](https://github.com/jlcodes99/cockpit-tools/issues/1998)
- **Windows ARM64**：提供原生 NSIS 安装包和自动更新。 [#2225](https://github.com/jlcodes99/cockpit-tools/issues/2225)
- **设置**：支持选择 Cockpit Tools 数据目录，重启后使用新路径。 [#1333](https://github.com/jlcodes99/cockpit-tools/issues/1333)

### 变更
- **版本发布**：缩短从推送版本标签到正式签名安装包可下载的等待时间。
- **Codex API 服务**：Free 账号筛选只隐藏尚未加入服务的账号，已加入的 Free 账号继续参与路由和模型目录生成。
- **Codex 模型设置**：默认档位与 Ultra 档位分别使用独立的下拉框。
- **Codex 桌面版**：默认 GPT 模型按官方选择器顺序排列。
- **Codex 账号**：单独刷新账号时，表格和卡片都在对应账号旁显示刷新结果。 [#3154](https://github.com/jlcodes99/cockpit-tools/issues/3154)
- **侧边栏**：经典布局最多显示 6 个入口，原始布局最多显示 3 个。入口超出可用高度时可滚动。
- **侧边栏**：可单独固定组内平台，例如直接打开 Codex API 服务。 [#3090](https://github.com/jlcodes99/cockpit-tools/issues/3090)
- **Codex 供应商卡片**：支持双窗口的套餐并排显示短周期和每周剩余额度。
- **WorkBuddy 和 CodeBuddy CN**：在已知额度重置时间后自动复测模型，同一账号的恢复状态在两个平台同步显示。
- **Codex**：使用模型供应商启动时，可从上游模型列表填充当前实例的模型选择器。已保存的手选清单继续优先。
- **Codex 设置**：原生下一步预测默认开启。旧版本升级时会开启一次，包括此前关闭的情况。升级后可在通用设置或快捷设置中手动关闭。

### 修复
- **Codex 桌面版**：自动识别官方客户端中的速度菜单和请求模块，修复客户端更新后 API 服务实例的速度菜单消失。GPT-6.2 Sol 可选择「超快」并按所选档位发送请求。
- 使用 Chat Completions 的 Codex 实例发送普通消息时，不再请求上游不支持的托管搜索。切换离开时恢复原搜索设置。 [#3176](https://github.com/jlcodes99/cockpit-tools/issues/3176)
- Codex API 服务在无状态 Responses 请求提供缓存键且未指定会话时，保持上游缓存会话稳定。 [#3025](https://github.com/jlcodes99/cockpit-tools/issues/3025)
- 智谱 Coding Plan 按额度窗口类型区分 5 小时额度和每周额度，每周额度先重置时也能正确显示。 [#3134](https://github.com/jlcodes99/cockpit-tools/issues/3134)
- API 服务后台保存用量时会保留较新的路由设置和 API Key 改动。 [#2991](https://github.com/jlcodes99/cockpit-tools/issues/2991)
- API 服务续接会话失败时，会区分历史缺失与需要原账号的加密历史。 [#2976](https://github.com/jlcodes99/cockpit-tools/issues/2976)
- API 服务代理地址会显示本地 HTTP 和 SOCKS5 代理的填写示例。 [#3118](https://github.com/jlcodes99/cockpit-tools/issues/3118)
- Windows 检测 Codex 进程时，确认进程已退出后会跳过其不完整的 CIM 记录。 [#3022](https://github.com/jlcodes99/cockpit-tools/issues/3022)
- Codex Native API 复用已归档的会话片段，避免重复压缩。关闭正文诊断后也会跳过仅用于诊断的正文序列化。 [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044)
- 同一 Claude Code 会话和子智能体的请求会复用 Codex Native API 映射后的上游会话标识。 [#3056](https://github.com/jlcodes99/cockpit-tools/issues/3056)
- macOS 和 Linux 上会在后台回收已退出的编辑器及目录启动子进程。 [#3166](https://github.com/jlcodes99/cockpit-tools/issues/3166)
- Cursor 套餐卡片将对应的订阅代码显示为 X Ultra 和 Super。 [#3094](https://github.com/jlcodes99/cockpit-tools/issues/3094)
- macOS 上切换 Qoder 账号时支持识别 Qoder App 钥匙串条目，CLI 切换前也会检查钥匙串是否就绪。 [#2992](https://github.com/jlcodes99/cockpit-tools/issues/2992)
- **Codex Desktop**：API 服务绑定 OAuth 账号时，支持在 Codex 26.1111 加载原生预测，关闭 Fast 后也能使用。
- Codex 按当前工作区补全 Team 和 Business 账号名称，资料不可用时会返回具体原因。 [#3107](https://github.com/jlcodes99/cockpit-tools/issues/3107)
- Codex API 服务的 WebSocket 开关会同步到接管记录、服务地址和密钥均匹配的默认 OAuth 配置。 [#3130](https://github.com/jlcodes99/cockpit-tools/issues/3130)
- OAuth 账号有请求正在运行时，完整的新额度查询也能恢复过期的额度记录。 [#3122](https://github.com/jlcodes99/cockpit-tools/issues/3122)
- DeepSeek Responses 回放会从已保存的摘要恢复推理正文，转发时移除已识别的推理占位符。上游拒绝缺少正文的历史时会报告具体原因。 [#3116](https://github.com/jlcodes99/cockpit-tools/issues/3116)
- macOS 切离 Claude Desktop OAuth 账号时，验证登录态确属该账号后，将已刷新的登录态存回该账号。 [#3120](https://github.com/jlcodes99/cockpit-tools/issues/3120)
- 切换 BigModel 账号时写入 ZCode 3.18 可恢复的用户资料，并保留客户端的提供商系列选项。 [#3147](https://github.com/jlcodes99/cockpit-tools/issues/3147)
- 支持从本地客户端或选中的 JSON 文件导入 ZCode 3.18 加密凭据，包括自定义数据目录。 [#3142](https://github.com/jlcodes99/cockpit-tools/pull/3142)
- Arch Linux 可从 Electron 安装包的元数据识别 Antigravity 2 版本，徽标会明确标注「桌面版」。 [#3180](https://github.com/jlcodes99/cockpit-tools/issues/3180)
- **Windows Codex**：修复从 Cockpit 启动时，实例的旧 `.env` 设置覆盖后台请求所用账号代理的问题。按客户端原设置启动时，会恢复原有代理配置并保留其他条目。 [#3171](https://github.com/jlcodes99/cockpit-tools/issues/3171)
- **Windows 托盘**：后台刷新不会再提前关闭已打开的托盘菜单，可以正常选择「退出」等操作。
- **Windows 托盘**：修复长时间运行、托盘菜单多次重建后，「退出」等菜单项点击无响应的问题。 [#3139](https://github.com/jlcodes99/cockpit-tools/issues/3139)
- **Antigravity 账号**：自动刷新额度时保留当前账号列表，避免页面切换到加载画面。 [#3113](https://github.com/jlcodes99/cockpit-tools/issues/3113)
- **Codex API 服务**：正确识别 SSE 和 WebSocket 的嵌套错误及重试时间。策略拒绝不会触发账号冷却，模型拥塞和账号额度耗尽分别走各自的重试逻辑。
- **Codex API 服务**：Rust 网关在一次请求内复用模型目录查询，并在建立连接时复用系统 TLS 根证书，减少大账号池的首字延迟。 [#3165](https://github.com/jlcodes99/cockpit-tools/issues/3165)
- **Windows Codex**：切号启动时，如果首次进程快照不完整，会在恢复本地项目状态前补查。确认目标实例已退出后可继续启动。 [#3153](https://github.com/jlcodes99/cockpit-tools/issues/3153)
- **Codex API 服务**：切换备用账号续接时保留 Goal 快照和写作块编辑结果，提高额度查询通道的识别可靠性，避免等待响应头超时后重发非流式图片请求。第三方 Responses 供应商不再收到托管工具搜索定义。
- **Codex 供应商卡片**：套餐进度条与数字统一显示剩余额度，并随剩余比例改变颜色。 [#3168](https://github.com/jlcodes99/cockpit-tools/issues/3168)
- **Qoder**：无邮箱时显示已保存的昵称，统一各处的额度百分比。
- **macOS 额度菜单**：浏览账号时底部图标保持稳定。
- **WorkBuddy**：支持通过事件流返回模型探测响应。
- **WorkBuddy 切号**：Windows 上通过目录联接共用同一会话目录的账号可正常切换。冷启动会先准备密钥再合并会话，读取失败时会提示原因。 [#3159](https://github.com/jlcodes99/cockpit-tools/issues/3159)
- **Antigravity 额度**：Gemini 4 Hydrogen 和 Flash 共用额度分组，Gemini 4 Carbon 单独分组。 [#3108](https://github.com/jlcodes99/cockpit-tools/issues/3108)
- **Antigravity 账号卡片**：紧凑视图把时间选择器放在独立一行，点击时不会误选卡片，并可查看已记录的额度刷新时间。 [#3109](https://github.com/jlcodes99/cockpit-tools/issues/3109)
- **Codex 账号**：OpenAI 邮箱变更后，可从原账号重新授权。匹配到同一用户和工作区时，更新邮箱并保留原账号和备注。 [#3167](https://github.com/jlcodes99/cockpit-tools/issues/3167)
- **WorkBuddy**：修复 Windows 粘贴大 JSON 导入账号时弹框卡住的问题。导入失败后可以继续编辑原文并重试。 [#3177](https://github.com/jlcodes99/cockpit-tools/issues/3177)

### 移除
- **CodeBuddy 和 CodeBuddy CN**：「应用多开」只显示桌面实例，仍可从各自的账号总览启动官方 CLI。
- Codex 重置卡统一改为手动确认后兑换，升级后停用原自动规则与后台兑换。手动重试仍有防重复扣卡保护，官方历史、本地使用记录和此前的自动兑换活动仍可查看。 [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)

## [1.4.0] - 2026-11-15

### 修复

- **Codex API 服务**：WebSocket 长会话续接时用更小的分段预载历史，并减少重复上传。遇到额度拦截且有兼容账号可用时可恢复，预载结果未知时不会自动重放。
- **深色模式可读性**：提高账号分组、搜索提示、标题、订阅和配额标签、Codex 导入错误及 API 统计和计价状态、多开和唤醒状态、中转站密钥输入提示的对比度。
- **弹框与页面交互**：将中转站密钥删除和 MFA 导入错误提示从浏览器原生弹窗替换为应用内确认弹框与内联错误提示，密钥删除失败时保留弹框并在框内提示；修复部分遮罩误关闭问题与加载图标边框伪影；移除账号子弹框重复的返回关闭按钮；修复 Codex 本地访问成员行和普通平台应用多开列表的横向溢出问题。
- **Codex 会话备份**：会话修复和历史清理会保留历次备份。
- 对齐账号配额空态及授权提示中的图标和文字。
- **Codex 会话修复**：启动前会话维护和手动历史索引修复取消固定时长、记录数和文件大小上限。写入失败时仍会回滚。
- **Codex 本地项目**：本地项目修复取消记录数、文件大小和处理时长限制，实例启动时也会完成本地项目修复。
- **Codex API 服务**：「添加至 API 服务」弹框在较矮的窗口中也能滚动查看全部账号和分页，取消与保存按钮始终可见。
- **Windows 上的 Codex API 服务**：原生网关停止后，子进程不会继续占用服务端口。 [#2850](https://github.com/jlcodes99/cockpit-tools/pull/2850)
- **Codex API 服务**：选中的用量时间范围页签随当前主题配色。 [#2115](https://github.com/jlcodes99/cockpit-tools/pull/2115)
- **Antigravity 账号授权**：添加或授权同一账号时可重建缺失的账号文件，并保留原账号 ID。 [#2854](https://github.com/jlcodes99/cockpit-tools/pull/2854)
- **Codex API 服务**：按套餐排序调度时，将已过期的 OAuth 订阅按免费套餐处理。 [#2174](https://github.com/jlcodes99/cockpit-tools/pull/2174)
- **Codex API Key**：保存密钥时保留供应商协议和 WebSocket 支持设置。 [#1980](https://github.com/jlcodes99/cockpit-tools/pull/1980)
- **经典侧栏**：收起时导航图标保持居中，展开时长标签不会挤压图标。 [#2384](https://github.com/jlcodes99/cockpit-tools/pull/2384)
- **Codex API 服务**：OpenCode 请求携带会话标识且未明确指定身份或续聊时，原生 HTTP 网关可保持同一会话。 [#3046](https://github.com/jlcodes99/cockpit-tools/pull/3046)
- **Codex API 服务**：检测无响应的网络连接并重新连接，让后续请求可以继续。 [#3106](https://github.com/jlcodes99/cockpit-tools/pull/3106)
- **Codex SSH**：切号后恢复目标账号的自动连接设置，并刷新匹配的远程会话。 [#3097](https://github.com/jlcodes99/cockpit-tools/pull/3097)
- **Claude**：正确区分 Pro 和 Max 套餐，并显示对应的额度窗口。 [#3031](https://github.com/jlcodes99/cockpit-tools/pull/3031)
- **CodeBuddy CN**：在账号摘要中显示剩余积分和资源包到期信息。 [#3023](https://github.com/jlcodes99/cockpit-tools/pull/3023)
- **Codex 供应商配置**：模板提供默认值时，保留明确设置的模型上下文窗口和压缩阈值。 [#3091](https://github.com/jlcodes99/cockpit-tools/pull/3091)
- **Codex API 服务**：在受影响的 Codex 路由上，重复内联图片以未压缩方式发送，保留完整请求内容。 [#3084](https://github.com/jlcodes99/cockpit-tools/pull/3084)
- **Codex 供应商切换**：快捷切换弹框位于最上层且未提交切换时，可按 Escape 关闭。 [#2111](https://github.com/jlcodes99/cockpit-tools/pull/2111)
- **智谱 Coding Plan**：兼容新版积分额度与旧版 Token 额度响应，显示对应的额度窗口。 [#3126](https://github.com/jlcodes99/cockpit-tools/pull/3126)
- **Codex API 服务**：菜单栏和托盘汇总 5 小时额度时，排除周额度已耗尽账号的剩余额度。 [#3112](https://github.com/jlcodes99/cockpit-tools/pull/3112)
- **MiniMax Code**：共用账号的凭据由客户端续期，Cockpit 读取并保存新凭据，避免客户端登录失效。 [#3092](https://github.com/jlcodes99/cockpit-tools/pull/3092)
- **Codex 会话用量**：汇总、增量统计和单会话 Token 计数均支持压缩会话日志。 [#3079](https://github.com/jlcodes99/cockpit-tools/pull/3079)

### 新增

- **WorkBuddy AI 国际版**：支持浏览器授权、账号导入、自动刷新积分和一键切换桌面客户端账号。
- **Antigravity**：从账号或多开实例启动时，可选择 Antigravity、Antigravity IDE 或 Antigravity CLI。两个入口共用上次选择的客户端，显示启动路径，并支持补填桌面路径后重试。快捷设置可分别编辑两个桌面客户端的路径。旧版 IDE 尚未初始化时，账号页和多开实例会引导先启动一次，并说明初始化后可切号、绑定账号或使用已绑定账号。桌面客户端可选择对应的实例，CLI 可指定工作目录。
- **CodeBuddy 和 CodeBuddy CN**：均可从各自的账号总览启动官方 CLI，并在对应版本的「应用多开」中管理 CLI 实例。每个实例保留绑定账号、工作目录和独立配置。CodeBuddy CN 记住上次选择的桌面版或 CLI。
- **Codex 代理**：可按代理来源设置 DNS 覆写和 IPv6，自定义 DNS 服务器，保存后已绑定代理的新连接会使用新设置。
- **Codex 供应商额度**：查询 OpenCode Go 的 5 小时、周和月额度，以及兼容 codex-proxy-rs 服务的日、周预算。 [#1938](https://github.com/jlcodes99/cockpit-tools/pull/1938) · [#3019](https://github.com/jlcodes99/cockpit-tools/pull/3019)
- **供应商预设**：Codex 新增 UberLLM。Codex、Claude Code 和 Claude Desktop 新增 Runcrate。 [#3075](https://github.com/jlcodes99/cockpit-tools/pull/3075) · [#2952](https://github.com/jlcodes99/cockpit-tools/pull/2952)
- **MiniMax 预设**：Codex、Claude Code 和 Claude Desktop 可选择 MiniMax-M3.1-Flash。 [#2865](https://github.com/jlcodes99/cockpit-tools/pull/2865)
- **Antigravity 自动切号**：可在通用设置和平台快捷设置中分别设定 5 小时及周额度的切号阈值。 [#3101](https://github.com/jlcodes99/cockpit-tools/pull/3101)
- **模型探测**：WorkBuddy 和 CodeBuddy CN 支持按账号与模型组合批量探测，逐项查看结果，也可从单个账号卡片发起。 [#3096](https://github.com/jlcodes99/cockpit-tools/pull/3096) · [#3064](https://github.com/jlcodes99/cockpit-tools/pull/3064)

### 变更

- **Codex 重置卡**：可开启「积分优先」。周额度达到阈值后，确认积分不可用才自动用卡；临期规则独立生效。
- **客户端启动**：桌面版或 CLI 缺少启动路径时，可在当前流程中配置并继续。账号已经切换时只重试启动客户端。WorkBuddy AI 国际版使用独立的桌面启动路径。
- **平台布局**：支持通过拖拽预览或键盘调整平台、分组和组内条目的顺序。在列表外松手会取消本次拖拽。
- **CLI 启动**：Codex、Antigravity 和 CodeBuddy 使用更宽的启动弹框和更高的命令区域，集中显示账号、工作目录、终端和自定义命令。Antigravity 记住上次使用的目录，CodeBuddy 按账号或命名实例记忆。
- **Codex CLI**：从账号页首次启动时，仅继承默认实例的配置，不再复制桌面会话历史。
- **Antigravity**：Antigravity 和 Antigravity IDE 重启时立即发送关闭信号，确认旧进程退出后继续启动。
- **Codex 设置**：通用设置和快捷设置都在下一步预测开关旁说明额外 API 用量、重启时机和保持 Cockpit Tools 运行的要求。
- **界面控件与弹框体验**：将 Codex、应用多开、唤醒测试/任务、悬浮卡片、MFA 及最近使用等页面的原生下拉框与文本排序箭头统一替换为定制下拉组件与矢量图标；为下拉菜单补充焦点恢复与顶层 Esc 关闭逻辑，键盘导航会跳过禁用选项；约束弹框高度并支持内容区滚动与固定底部操作栏，确保矮窗口下按钮始终可达；优化平台布局恢复默认与删除分组的确认提示文案。
- **双主题与页面布局优化**：完善 Codex 账号卡、Codex API 服务弹框、Aurora 风格账号页、中转站密钥模型标签、唤醒验证筛选徽章、悬浮卡片浅色主题与使用说明悬停态的主题适配；优化侧边栏与仪表盘筛选换行、通用设置与快捷设置控件对齐；将 Codex API 日志次要筛选、Codex 启动预览维护诊断工具及多平台 Token/JSON 导入示例收纳为可折叠区块；统一多平台卡片与表格视图（Antigravity 紧凑模式套餐标识、Qoder/Claude/CodeBuddy 套件列展示与操作按钮、对齐各平台工具栏归属页签）。

### 文档

- 新增韩文 README，并更新巴西葡萄牙语 README 的支持平台列表。 [#2681](https://github.com/jlcodes99/cockpit-tools/pull/2681) · [#2610](https://github.com/jlcodes99/cockpit-tools/pull/2610)

## [1.3.84] - 2026-11-14

### 修复

- **Codex API Key 启动**：恢复第三方 Responses 供应商的默认直连。此前由自动模式接入本地实例网关的账号，下次通过 Cockpit 启动时会恢复使用供应商原始地址。手动选择实例网关和需要协议转换的账号仍可使用网关。

## [1.3.83] - 2026-11-13

### 变更

- **Codex 中的 DeepSeek**：从账号启动、模型供应商实例和 API 服务使用 DeepSeek 原始模型 ID 和统一的思考档位，默认 `max`，保留已保存的有效档位。绑定官方 DeepSeek 的实例继续支持使用旧模型 ID 续聊。
- **中转站密钥**：保存的密钥支持快捷添加到 Grok CLI，弹框会预填密钥、地址和可用模型。 [#3104](https://github.com/jlcodes99/cockpit-tools/issues/3104)
- **Codex 额度趋势**：支持自定义日期范围，并汇总期间的 5 小时和周额度消耗，累计消耗以带符号的百分比展示，额度重置不抵扣已消耗额度。明细展示记录时间、剩余额度及变化。历史存储支持设置记录与清理规则、默认账号。新装和升级后均默认仅在额度变化时记录，可手动关闭。账号选择器沿用账号总览的订阅套餐样式。
- **Antigravity 账号额度**：卡片和列表使用更紧凑的额度布局，悬停重置时间可查看完整信息。
- **Codex 额度恢复提醒**：通用设置和快捷设置均可查看启用状态、管理 PushPlus Token。
- **账号选择**：在分组、自动切号、多开、代理设置和 WorkBuddy 模型测试中显示订阅套餐标识，样式与对应平台的账号总览一致。
- **设置**：Codex 通用设置和各平台快捷设置中的额度阈值、刷新间隔等选项使用统一的下拉控件，Codex 快捷设置中的 API 与代理选项也采用统一行布局。

### 修复

- **Codex API 服务中的 DeepSeek**：修复思考模式下并行工具调用完成后无法继续对话的问题。网关保留整批工具调用，并在批次后发送工具结果。
- **Grok 额度**：刷新收到空账单时保留上一次有效额度，并显示刷新失败。 [#2819](https://github.com/jlcodes99/cockpit-tools/issues/2819)
- **Claude CLI**：刷新额度前会采用同一账号在绑定实例中已经续期的凭据，避免使用失效的旧凭据。刷新失败会计入失败数。 [#3105](https://github.com/jlcodes99/cockpit-tools/issues/3105)
- **Claude 兼容接口**：仅含签名的推理使用隐藏思考块，避免出现空的思考行，同时保留续聊凭据和后续工具调用。 [#3086](https://github.com/jlcodes99/cockpit-tools/issues/3086)
- **GitHub Copilot 授权**：请求 Copilot Token 被拒绝时，授权弹框显示 GitHub 返回的原因和状态码。 [#3103](https://github.com/jlcodes99/cockpit-tools/issues/3103)
- **Codex API 服务**：包含内置浏览器标签页记录的会话，可在原账号不可用时凭完整历史切换账号续聊。 [#3099](https://github.com/jlcodes99/cockpit-tools/issues/3099)
- **Codex API 服务**：原生网关的连接和流空闲超时提示会显示并跳转到对应的文本或生图超时设置。 [#3088](https://github.com/jlcodes99/cockpit-tools/pull/3088)
- **Codex API 服务**：通过 API 服务启动的实例在首次读取、后台刷新和实时更新额度时，统一向客户端提供可用额度视图，不再因登录的 OAuth 账号订阅额度或混合模式兼容开关拦截提交；真实上游用量及图像额度不变。
- **弹框**：窗口较矮时，Codex SSH 同步、账号测智确认、实验模型编辑、通知图片预览和自动切号账号选择可滚动。Trae 和 WorkBuddy 自动签到设置在点击遮罩时保持打开。

## [1.3.82] - 2026-11-12

### 新增

- **Antigravity 唤醒**：手动测试和单个任务可以选择「无客户端唤醒」，直接连接 Cloud Code。默认使用语言服务器。
- Codex API 服务支持选择 Key，预览并应用 Claude Code 用户配置。按该 Key 的模型目录合并环境变量，并保留加密备份供恢复。 [#1721](https://github.com/jlcodes99/cockpit-tools/issues/1721)
- Codex API 服务的模型规则可按服务目录预填 Claude Code 别名，保存前可检查或编辑草稿。同一上游模型的多个别名均可显示。 [#1721](https://github.com/jlcodes99/cockpit-tools/issues/1721)
- **Codex API 服务请求详情**：逐次展示 Responses 上游在成功响应中回报的模型，和发送的模型不同时给出提示。 [#2408](https://github.com/jlcodes99/cockpit-tools/issues/2408) · [#2506](https://github.com/jlcodes99/cockpit-tools/issues/2506)
- **Antigravity 账号**：可按上次成功切号时间排序，列表也展示该时间。 [#1419](https://github.com/jlcodes99/cockpit-tools/issues/1419)
- **Antigravity 账号**：可在列表展开单个账号，查看各模型的剩余额度和重置时间。 [#1410](https://github.com/jlcodes99/cockpit-tools/issues/1410)
- **Cursor 账号导入**：Token / JSON 导入支持粘贴 Cursor 浏览器会话令牌。 [#1574](https://github.com/jlcodes99/cockpit-tools/issues/1574)
- **Codex 模型供应商测试**：单条和批量测试均可指定模型，分别显示首字和总耗时，批量完成后按成功状态和总耗时排序。 [#1799](https://github.com/jlcodes99/cockpit-tools/issues/1799) [#988](https://github.com/jlcodes99/cockpit-tools/issues/988)
- **仪表板**：在同一个分页视图查看各平台的账号和已有额度明细，入口按钮与页头其他按钮样式一致。 [#1841](https://github.com/jlcodes99/cockpit-tools/issues/1841)
- **Codex 标签分组**：可单独或全部收起分组，并拖拽或用上下按钮调整顺序。列表、卡片和紧凑视图共用排序。 [#1906](https://github.com/jlcodes99/cockpit-tools/issues/1906)
- **Codex 额度重置唤醒**：可设置所选额度窗口重置后等待多少分钟再唤醒。已有任务仍在重置后直接执行。 [#2654](https://github.com/jlcodes99/cockpit-tools/issues/2654)
- **Antigravity 唤醒任务**：按下次执行时间排列已启用的任务，可同时查看下次和上次执行时间。 [#2515](https://github.com/jlcodes99/cockpit-tools/issues/2515)
- **Codex 模型管理**：可从当前目录勾选并追加模型，保留已保存的模型名称、顺序和默认模型。添加模型时可直接从已配置的供应商拉取可用模型。 [#2558](https://github.com/jlcodes99/cockpit-tools/issues/2558)
- **Codex 额度趋势**：按账号、日期和分钟采样间隔查看日、周、月额度历史。图表显示所选采样的时间和剩余额度，明细按时间倒序分页，可筛选只看变化。历史存储支持设置记录间隔、账号范围、仅记录变化、保留天数和自动清理周期，可查看记录数和磁盘占用，并预览后按账号或日期清理历史。 [#2846](https://github.com/jlcodes99/cockpit-tools/issues/2846)
- **Codex CLI 供应商切换**：目标配置写入后，可在提示中重启该配置正在运行的 CLI 后台进程，加载更新后的账号和模型列表。 [#2722](https://github.com/jlcodes99/cockpit-tools/issues/2722)
- **Cursor Grok Bot 用量**：账号卡片和表格显示有额度账号的 Sand 已用比例和重置时间。 [#2135](https://github.com/jlcodes99/cockpit-tools/issues/2135) [#2256](https://github.com/jlcodes99/cockpit-tools/issues/2256)
- **Codex 额度恢复提醒**：可配置 PushPlus，在额度刷新发现短周期或周额度回升至 90% 及以上时发送提醒。 [#1610](https://github.com/jlcodes99/cockpit-tools/issues/1610)
- **Codex 重置卡自动使用**：桌面通知显示自动用卡的结果。同一请求重试时仅提示一次结果未确认，结果确认后再通知。 [#2965](https://github.com/jlcodes99/cockpit-tools/issues/2965)
- **托盘图标**：通用设置可隐藏托盘或菜单栏图标，后台任务继续运行。隐藏后可从 Dock 或任务栏恢复最小化的窗口。 [#2173](https://github.com/jlcodes99/cockpit-tools/issues/2173)
- **Codex 账号池唤醒**：可在启动时、按计划或手动依次唤醒 API 服务账号池中未暂停的订阅账号。任务执行时读取当前成员，批次完成后刷新额度。 [#2192](https://github.com/jlcodes99/cockpit-tools/issues/2192) [#1777](https://github.com/jlcodes99/cockpit-tools/issues/1777)
- **Codex 供应商接入方式**：API Key 供应商可在启动预览选择实例网关或 CDP 注入。可直接鉴权的 Responses 供应商还可直连上游，显示真实模型 ID。 [#2723](https://github.com/jlcodes99/cockpit-tools/issues/2723) [#2651](https://github.com/jlcodes99/cockpit-tools/issues/2651) [#2516](https://github.com/jlcodes99/cockpit-tools/issues/2516)
- **Codex 重置历史**：在重置次数明细中分页查看与官方客户端一致的近 30 天发放和使用记录；新增独立本地使用记录，保存本工具后续手动和自动重置的时间、触发原因及真实结果。同一请求重试更新原记录，不回填旧数据。
- **macOS 菜单栏 Codex 额度**：显示当前账号或 API 服务账号池的周剩余百分比；另有额度窗口时并排显示。 [#1087](https://github.com/jlcodes99/cockpit-tools/issues/1087)
- **macOS Antigravity 菜单栏**：在通用设置或 Antigravity 快捷设置中固定模型或额度窗口，弹出菜单会显示账号实际返回的 5 小时和周额度。 [#1879](https://github.com/jlcodes99/cockpit-tools/issues/1879) [#2324](https://github.com/jlcodes99/cockpit-tools/issues/2324)
- **添加 Codex API Key 账号**：可按供应商名称、请求地址或已保存的 Key 名称搜索供应商。 [#1797](https://github.com/jlcodes99/cockpit-tools/issues/1797)
- **Claude CLI 账号**：可直接写入 Claude Code 与 VS Code 扩展共用的全局配置，无需启动终端。通过此方式切号时，本地项目历史保留在同一配置目录。 [#1883](https://github.com/jlcodes99/cockpit-tools/issues/1883) [#2869](https://github.com/jlcodes99/cockpit-tools/issues/2869) [#1864](https://github.com/jlcodes99/cockpit-tools/issues/1864)
- **Codex SSH 切号同步**：支持选择多台 SSH 同步目标，切号后在后台逐台更新。同一实例恢复已保存的 SSH 项目分组，凭据写入并校验后刷新匹配的远程桌面连接，分别展示文件同步和连接刷新结果。 [#3065](https://github.com/jlcodes99/cockpit-tools/pull/3065) [#2350](https://github.com/jlcodes99/cockpit-tools/issues/2350)
- **WorkBuddy 模型探测**：向指定账号和模型发送简短消息，读取实际回复，并在账号卡片展示最近探测结果。可从账号的实时模型目录选择或输入模型 ID。默认删除测试会话，删除失败会在弹框内提示。 [#3064](https://github.com/jlcodes99/cockpit-tools/pull/3064)
- **Codex 代理管理**：可为内网 MCP 等目标配置直连主机。支持主机名和 IP 网段，匹配后绕开托管代理。 [#3029](https://github.com/jlcodes99/cockpit-tools/issues/3029) [#988](https://github.com/jlcodes99/cockpit-tools/issues/988)
- **Codex API 服务请求日志**：显示并可筛选 TCP 对端 IP 和连接来源。已通过认证但被本地策略拒绝的请求也会记录，不计入上游用量。 [#1862](https://github.com/jlcodes99/cockpit-tools/issues/1862)
- **Codex API 服务调度**：可优先使用 5 小时额度最早重置的可用账号。 [#2329](https://github.com/jlcodes99/cockpit-tools/issues/2329)
- **Codex API 服务模型映射**：可为账号池中的官方 OAuth 账号分别设置实际发送的上游模型名。 [#2017](https://github.com/jlcodes99/cockpit-tools/issues/2017)
- **Codex 批量导入**：预览可显示已查询到的剩余额度，并可设置最低百分比以跳过低于阈值的账号。 [#1165](https://github.com/jlcodes99/cockpit-tools/issues/1165)
- **Codex API Key**：可单独设置思考深度上限，超限或无法确认档位时在转发前拒绝。既有 Key 默认不限。 [#3063](https://github.com/jlcodes99/cockpit-tools/issues/3063)
- **Codex 中转模型发现**：添加或启用未配置模型目录的 API Key 中转账号时，在后台查询上游模型。查询完成后启动的实例网关可使用这些模型。 [#2128](https://github.com/jlcodes99/cockpit-tools/issues/2128)

### 修复

- **Codex API 服务模型价格**：GPT-5.6 Luna 的长上下文输出价显示为每百万 token 1.8 美元，自动计算的价格不再显示浮点尾差。
- **窗口布局**：顶部推广条独占一行、居中随内容收缩，最宽为主内容区的 70%。文案过长时显示省略号，悬停可看全文。仪表盘标题和按钮及 Antigravity 工具栏在空间不足时换行，账号页和设置页的页签可横向滚动。
- **macOS 和 Windows 的 Codex**：从多开 Codex 的终端打开 Cockpit Tools 时，默认实例切号和启动 API 服务会使用默认实例的配置，避免串用多开目录或误关其他实例。
- **Codex 速度控件**：适配新版 ChatGPT 桌面客户端，恢复 API Key 模式的原生速度菜单，并按所选档位发送请求。在同一 Codex WebSocket 会话内切速时，按新档位重新握手连接上游。
- **Codex 唤醒任务**：任务卡片直接显示失败原因，分别提示确认超时和拒绝执行。发出请求前的任务失败不再计为账号失败。
- **Antigravity 账号卡片**：切换时间在操作按钮上方单独显示。
- 旧版 Codex 供应商 API Key 缺少模型目录时，编辑或启用账号仍会保留账号已保存的模型。 [#2128](https://github.com/jlcodes99/cockpit-tools/issues/2128)
- Kiro 企业设备码授权不再因上一轮登录关闭或结果迟到而中断。 [#2878](https://github.com/jlcodes99/cockpit-tools/issues/2878)
- Codex API 服务请求失败且未返回成员诊断时，继续按各账号自身状态显示可用性。 [#2440](https://github.com/jlcodes99/cockpit-tools/issues/2440)
- Antigravity 已查询或缓存配额摘要时，缺失的额度窗口独立展示，不再用模型额度填补。 [#2411](https://github.com/jlcodes99/cockpit-tools/issues/2411)
- Claude 登录窗口根据页面跳转和 Claude Cookie 变化更新状态，账号资料仍在加载时也能检测到登录完成。 [#1881](https://github.com/jlcodes99/cockpit-tools/issues/1881)
- Codex 火山方舟 Coding Plan 预设在套餐端点提供 GLM-5.3 选项。 [#1966](https://github.com/jlcodes99/cockpit-tools/issues/1966)
- Codex 重新授权时如果浏览器返回了其他账号，或授权会话已不存在，可以在当前弹框刷新授权链接。 [#1993](https://github.com/jlcodes99/cockpit-tools/issues/1993)
- **Antigravity 仪表盘**：Gmail 账号显示邮箱用户名，并沿用隐私脱敏。 [#2044](https://github.com/jlcodes99/cockpit-tools/issues/2044)
- **Codex 账号导入**：导入后在后台刷新额度，保存结果无需等待额度接口。 [#2334](https://github.com/jlcodes99/cockpit-tools/issues/2334)
- **GitHub Copilot 切号启动**：默认 VS Code 实例按编辑器的窗口恢复设置重新打开。未配置路径时先检测已安装的 VS Code。 [#697](https://github.com/jlcodes99/cockpit-tools/issues/697)
- **日志查看**：刷新日志时只扫描一次目录，减少文件较多时的重复读取。 [#1715](https://github.com/jlcodes99/cockpit-tools/issues/1715)
- **Codex 切号进度**：仅切号时，客户端凭据写入成功后立即完成该步骤，本地项目检查显示在同步配置阶段。 [#2063](https://github.com/jlcodes99/cockpit-tools/issues/2063)
- **Codex 浏览器授权**：在返回授权链接前保持回调端口已绑定。Windows 拒绝端口访问时在授权弹框内说明原因，并提示可用的设备授权方式。 [#2758](https://github.com/jlcodes99/cockpit-tools/issues/2758)
- **Codex API 服务**：旧网关错误标为客户端取消的上游超时会按真实原因记录，客户端主动取消也不会因此重启共享网关。 [#967](https://github.com/jlcodes99/cockpit-tools/issues/967)
- **Codex 订阅状态**：账号检查确认已降为 Free 时更新套餐，清除旧付费到期时间，并跳过付费订阅查询。账号检查本身的授权错误仍按原流程处理。 [#2776](https://github.com/jlcodes99/cockpit-tools/issues/2776)
- **Codex API 服务诊断**：Cloudflare 的 HTML 502／504 网关错误显示状态码和 Ray ID，不再误报为验证挑战。 [#2472](https://github.com/jlcodes99/cockpit-tools/issues/2472)
- **Antigravity 后台自动切号**：定时额度刷新与自动切号由宿主调度，最小化或关闭到托盘后仍按已保存的周期和目标客户端运行。 [#2291](https://github.com/jlcodes99/cockpit-tools/issues/2291)
- **Antigravity 自动切号**：Claude、Gemini 或 Argon 的配额窗口达到阈值时也能触发切号。只使用本次成功获取的窗口，继续支持旧版模型配额，并跳过已耗尽的候选账号。 [#2199](https://github.com/jlcodes99/cockpit-tools/issues/2199)
- **网页查询服务**：保存后立即生效，已启用的服务会随应用再次启动。设置页显示实际监听的本机地址，可直接打开报表。 [#2226](https://github.com/jlcodes99/cockpit-tools/issues/2226)
- **Codex 实例启动**：启动时跳过跨实例会话全量合并。自动同步开启后，在关闭实例且所有实例均已停止时合并。同步设置和手动确认会提示可能复制大型会话文件。 [#1023](https://github.com/jlcodes99/cockpit-tools/issues/1023) [#993](https://github.com/jlcodes99/cockpit-tools/issues/993)
- **Codex 供应商网关**：DouBaoSeed、火山方舟 Coding Plan 和小米 MiMo 账号未保存模型目录时，使用对应官方端点的默认模型。 [#1168](https://github.com/jlcodes99/cockpit-tools/issues/1168)
- **Codex 账号分组**：从分组移动选中的账号时，会将它们移入目标分组，并保留其他分组中的归属。 [#1309](https://github.com/jlcodes99/cockpit-tools/issues/1309)
- **Linux Claude Desktop**：切号写入配置后，使用已配置的可执行文件启动客户端。 [#2497](https://github.com/jlcodes99/cockpit-tools/issues/2497)
- **Windows Claude Desktop**：启动目标检测排除后台辅助进程，并优先列出已注册的 Microsoft Store 启动入口。 [#2518](https://github.com/jlcodes99/cockpit-tools/issues/2518)
- **Antigravity 配额**：模型列表返回 403 且上游未明确限制账号时，继续查询配额摘要，并保留自动刷新。 [#2835](https://github.com/jlcodes99/cockpit-tools/issues/2835)
- **Cursor 用量**：账号卡片、表格和悬浮卡片显示 The X Subscription 的周用量、重置时间、额外用量余额、本月额外用量、月度上限和自动充值状态。旧套餐显示实际返回的额度及按需用量。 [#2180](https://github.com/jlcodes99/cockpit-tools/issues/2180)
- **Codex 模型目录**：将旧版可见性字段的 `show` 转为 `list`，避免客户端读取目录时失败。 [#936](https://github.com/jlcodes99/cockpit-tools/issues/936)
- **Codex 启动**：受管模型目录缺失时从备份恢复。切换模型目录时，先保存新配置，再清理旧目录。 [#1693](https://github.com/jlcodes99/cockpit-tools/issues/1693) [#1687](https://github.com/jlcodes99/cockpit-tools/issues/1687)
- **Codex API 服务启动**：配置端口被占用或被系统保留时，自动改用可用端口启动。 [#1719](https://github.com/jlcodes99/cockpit-tools/issues/1719)
- **Codex 中转额度**：重新读取账号列表时保留已查询余额，支持接入 New API 或 Sub2API 用量的 Chat 账号，并区分暂无可查询额度和等待查询。 [#1749](https://github.com/jlcodes99/cockpit-tools/issues/1749)
- **Codex Responses 网关**：上游明确因函数缺少 Schema 根类型而拒绝请求时，若能唯一定位该函数，以对象类型重试并保留原有约束。 [#1808](https://github.com/jlcodes99/cockpit-tools/issues/1808)
- **Codex 实例复制**：默认实例的 `vendor_imports/skills` 为文件或失效链接时，保留原路径并完成复制。 [#1828](https://github.com/jlcodes99/cockpit-tools/issues/1828)
- **Codex 多开实例**：删除实例时在后台探测进程并移动目录，确认弹框会显示处理状态。目录处理失败时保留实例登记。 [#1909](https://github.com/jlcodes99/cockpit-tools/issues/1909)
- **Codex 账号切换与启动**：仅刷新凭据失效时，仍可使用有效的访问凭据切号和启动，保留重新授权提示。 [#2040](https://github.com/jlcodes99/cockpit-tools/issues/2040) [#1728](https://github.com/jlcodes99/cockpit-tools/issues/1728)
- **macOS Qoder 多开**：按所选客户端和资料目录识别主进程，避免因目录包含空格或辅助进程关键词而无法确认实例启动。 [#2176](https://github.com/jlcodes99/cockpit-tools/issues/2176)
- **Windows WorkBuddy 切号**：停止客户端遇到错误时重新检查同一实例，处理升级期间替换的进程。确认目标实例停止后继续切号。 [#2757](https://github.com/jlcodes99/cockpit-tools/issues/2757)
- **Codex 账号测智**：选择账号和查看结果时显示账号名称与工作区标识，方便区分使用同一邮箱的凭证。 [#2424](https://github.com/jlcodes99/cockpit-tools/issues/2424)
- **Windows Codex 包检测**：注册探测返回唯一有效结果时，PowerShell 的额外输出不会导致启动失败。 [#2755](https://github.com/jlcodes99/cockpit-tools/issues/2755)
- **Windows Codex 启动**：Windows 拒绝替换旧版速度状态文件时，按已写入 `config.toml` 的速度继续启动，并保留原状态和备份。 [#1764](https://github.com/jlcodes99/cockpit-tools/issues/1764)
- **Codex 模型供应商**：卡片显示当前选中的 Key 名称。编辑含多个 Key 的供应商时，直接打开所选 Key 的模型设置，并可从卡片打开目标实例的 `config.toml`。 [#2208](https://github.com/jlcodes99/cockpit-tools/issues/2208)
- **Codex OAuth 启动**：保留用户为内置 OpenAI 配置手动设置的回环 `openai_base_url`，例如本机 Headroom 代理。 [#1216](https://github.com/jlcodes99/cockpit-tools/issues/1216)
- **Codex API 服务账号池**：并发导入并添加同一供应商的不同 API Key 时保留各自的账号。保存时如果当前列表暂缺已选账号，会保留弹框与勾选，避免误删池内账号。 [#1704](https://github.com/jlcodes99/cockpit-tools/issues/1704) [#1705](https://github.com/jlcodes99/cockpit-tools/issues/1705)
- **CodeBuddy CN 与 CodeBuddy 切号**：开启会话共享时，零字节工作区索引不会阻塞切号。正常会话继续迁移，无法恢复索引信息的工作区保留原有历史与账号归属。 [#2640](https://github.com/jlcodes99/cockpit-tools/issues/2640)
- **唤醒任务备份**：恢复配置时，使用 API 服务账号池的 Codex 唤醒任务会保留启用状态。 [#1527](https://github.com/jlcodes99/cockpit-tools/issues/1527)
- **Codex Spark 调度**：API 服务路由允许使用 Spark 时，在调用 Key 的账号范围内选择 Spark 额度可用的订阅账号。 [#1385](https://github.com/jlcodes99/cockpit-tools/issues/1385)
- **Codex 原生网页搜索**：API 服务没有可用 OAuth 账号时，可通过支持该端点的 API Key 供应商转发独立搜索请求，沿用调用 Key 的账号和模型权限。 [#1973](https://github.com/jlcodes99/cockpit-tools/issues/1973)
- **Codex 生图请求诊断**：请求详情区分请求的图片模型、发往上游的图片模型及实际使用的 Responses 主模型。上游结束但未出图时单独标记错误，并保留上游回报的用量。 [#2343](https://github.com/jlcodes99/cockpit-tools/issues/2343)
- **Codex API 服务测试**：选择生图模型后，通过独立图片接口发送提示词，并在测试弹框里预览生成的图片。 [#2818](https://github.com/jlcodes99/cockpit-tools/issues/2818)
- **Antigravity 定时唤醒**：对成功回复的账号刷新额度，并根据服务端返回的数据更新重置时间。 [#2847](https://github.com/jlcodes99/cockpit-tools/issues/2847)
- **Codex 额度重置唤醒**：后台额度刷新完成后更新下次执行时间。唤醒成功但主额度重置时间仍缺失或已过时，短暂等待后复查一次。 [#2223](https://github.com/jlcodes99/cockpit-tools/issues/2223)
- **Codex 实例网关接入 DeepSeek Responses**：转发时将已记录的工具结果放回对应调用之后，并将缺失的函数调用结果标记为不可用，让会话可以继续。 [#2433](https://github.com/jlcodes99/cockpit-tools/issues/2433)
- **Cursor 配额查询失败**：在感叹号弹框内重新查询失败的账号，查询恢复的账号会移出本次待删除名单。 [#2491](https://github.com/jlcodes99/cockpit-tools/issues/2491)
- **Windows Codex API 服务激活**：服务已经激活、客户端启动已发出但主进程尚待确认时，启动弹框保留待确认状态，可检查运行状态而无需再次启动。 [#2409](https://github.com/jlcodes99/cockpit-tools/issues/2409)
- **Codex API 服务统计**：切换统计区间后，旧区间较晚返回的手动刷新结果不会覆盖当前区间的总量。 [#2429](https://github.com/jlcodes99/cockpit-tools/issues/2429)
- **OpenCode Go 会话**：原生网关为同一对话的 Responses、Chat 和上下文压缩请求发送一致的会话标识。同一请求换账号重试时沿用已生成的会话头，并原样转发客户端提供的会话头和提示词缓存键。 [#2367](https://github.com/jlcodes99/cockpit-tools/issues/2367)
- **Codex 多开模型管理**：恢复默认使用实例绑定账号的供应商模型目录。应用或关闭模型管理时直接在模型弹框内保存。独立实例的模型目录不会进入全局 API 服务目录。 [#2478](https://github.com/jlcodes99/cockpit-tools/issues/2478)
- **OpenCode Go 识图**：预设补齐支持图片输入的 DeepSeek V4.1 Flash。旧的默认模型目录自动补齐该型号，自定义目录和显式识图设置继续保留。 [#2479](https://github.com/jlcodes99/cockpit-tools/issues/2479)
- **Codex API Key 模型授权**：可查看目录中尚未加入白名单的模型并补充授权，也可选择跟随当前及未来模型目录。保存策略后生效。 [#2568](https://github.com/jlcodes99/cockpit-tools/issues/2568)
- **Codex 混合模型路由**：实例目录保留各供应商模型已设置的上下文窗口并派生压缩阈值。不同渠道的同名模型分别使用各自配置，实例显式设置的覆盖仍然生效。 [#2446](https://github.com/jlcodes99/cockpit-tools/issues/2446)
- **Codex 实例 Skills**：重启时保留实例独立的 `skills` 和 `vendor_imports/skills` 目录，包括空目录和与默认 Skills 内容相同的副本。 启动时复用已有且指向正确的共享 Skills 链接。 [#2611](https://github.com/jlcodes99/cockpit-tools/issues/2611) [#1581](https://github.com/jlcodes99/cockpit-tools/issues/1581)
- **Codex 桌面额度栏**：账号池为空时显示暂无额度数据，实际用完额度的账号仍显示 0%。 [#2576](https://github.com/jlcodes99/cockpit-tools/issues/2576)
- **Codex 切号联动 OpenCode**：通过 OpenCode V2 的凭据命令同步并激活所选登录。OpenCode V1 继续使用登录文件。 [#2682](https://github.com/jlcodes99/cockpit-tools/issues/2682)
- **Codex API 服务续聊**：中转站给完整消息、推理摘要或自定义工具调用写入通用 ID 后，切回 ChatGPT 订阅仍可续聊，保留已保存的历史、工具结果和服务端引用。 [#2792](https://github.com/jlcodes99/cockpit-tools/issues/2792) [#2145](https://github.com/jlcodes99/cockpit-tools/issues/2145) [#2543](https://github.com/jlcodes99/cockpit-tools/issues/2543) [#2090](https://github.com/jlcodes99/cockpit-tools/issues/2090)
- **macOS 默认 Codex 实例**：桌面客户端继承指向标准 `.codex` 目录的 `CODEX_HOME` 时，也能识别为正在运行的默认实例。 [#2140](https://github.com/jlcodes99/cockpit-tools/issues/2140)
- **Windows VS Code 中的 Codex 切号**：找不到桌面端且运行中的 Codex 进程属于 VS Code 扩展时，可以直接切换账号。 [#2813](https://github.com/jlcodes99/cockpit-tools/issues/2813)
- **托盘窗口恢复**：主窗口关闭期间收到恢复请求时，等旧窗口关闭后再恢复，应用保持可响应。Windows 上尚未完成的聚焦操作不会再重新打开已关闭的窗口。 [#2793](https://github.com/jlcodes99/cockpit-tools/issues/2793)
- **Antigravity 启动路径**：桌面版与 IDE 分别保存和探测启动路径，补齐路径后重试原客户端。 [#2967](https://github.com/jlcodes99/cockpit-tools/issues/2967) [#1001](https://github.com/jlcodes99/cockpit-tools/issues/1001)
- **Codex GPT-6.1 Sol 上下文**：API 服务默认使用 500K 上下文窗口，并更新仍使用旧默认值的受管模型目录。 [#2886](https://github.com/jlcodes99/cockpit-tools/issues/2886)
- **ChatGPT 套餐授权**：回调校验失败时在授权弹框内提示，并保留本次授权以便提交正确的回调链接。 [#2872](https://github.com/jlcodes99/cockpit-tools/issues/2872)
- **WorkBuddy 签到**：签到请求失败且服务端返回 HTML 错误页时，显示实际的 HTTP 状态码。 [#2908](https://github.com/jlcodes99/cockpit-tools/issues/2908)
- **Claude Code 接入 Codex API 服务**：使用 ChatGPT 订阅调用时恢复稳定的提示词缓存键，按所选账号、模型、会话及代理隔离。 [#2863](https://github.com/jlcodes99/cockpit-tools/issues/2863)
- **Codex Ultra 推理**：可为支持 Ultra 的模型选择其实际请求档位，重建受管目录或刷新 API 服务后仍生效。 [#2728](https://github.com/jlcodes99/cockpit-tools/issues/2728)
- **Antigravity 唤醒**：修复 Cockpit Tools 启动后首次唤醒时本地网关 TLS 初始化失败。 [#2837](https://github.com/jlcodes99/cockpit-tools/issues/2837)
- **Windows Codex 关闭**：按已匹配的 ChatGPT 主进程 PID 关闭客户端，避免 Chromium 子进程树阻塞退出；关闭命令失败时复查目标是否已退出。 [#2868](https://github.com/jlcodes99/cockpit-tools/issues/2868)
- **Codex API 服务启动**：单独启用服务供外部客户端使用时，已打开的 Codex 桌面客户端继续运行。 [#2921](https://github.com/jlcodes99/cockpit-tools/issues/2921)
- **Linux Antigravity 切号**：已经退出但仍在进程表中的子进程不会阻塞关闭或重启客户端。 [#2642](https://github.com/jlcodes99/cockpit-tools/issues/2642)
- **CodeBuddy CN 会话共享**：切号时按客户端保存的最新消息时间合并，恢复同一会话的较新进度。 [#2925](https://github.com/jlcodes99/cockpit-tools/issues/2925)
- **Antigravity 本地账号导入**：Antigravity 和 Antigravity IDE 页签分别读取对应客户端的登录状态。 [#2914](https://github.com/jlcodes99/cockpit-tools/issues/2914)
- **Codex 下一步预测**：API 服务绑定 OAuth 账号后，开启原生预测的本地会话仍可生成建议。采样沿用会话已有的供应商和模型。 [#2960](https://github.com/jlcodes99/cockpit-tools/issues/2960)
- **Codex API 服务续聊**：会话无法安全重建且原归属账号不可用时，Codex HTTP 客户端停止重复请求，并提示如何继续。 [#3071](https://github.com/jlcodes99/cockpit-tools/issues/3071)
- **Codex 请求速度**：请求日志和详情展示请求档位。网关调整档位时，展示原请求档位和实际发送的档位。 [#2935](https://github.com/jlcodes99/cockpit-tools/issues/2935)
- **Codex 托管代理**：Codex 进程的 HTTPS 请求走 HTTP CONNECT，修复桌面客户端指定自定义 CA 文件时模型和工作区请求无法连接的问题。 [#2910](https://github.com/jlcodes99/cockpit-tools/issues/2910)
- **Windows 上的 Antigravity**：切号时若凭据管理器可能已满，会提示如何腾出空间；单条凭据过大时，会明确提示 2,560 字节的上限。 [#2924](https://github.com/jlcodes99/cockpit-tools/issues/2924)
- **ZCode 自定义数据目录**：切号将登录设置保存到 ZCode 实际读取的位置。复制默认实例时保留该设置，并使用新实例的数据目录。 [#3014](https://github.com/jlcodes99/cockpit-tools/issues/3014)
- **Codex 授权保活**：默认配置仍持有同一个 OAuth 刷新令牌时，由官方客户端续期，避免稍后启动的 CLI 或 app-server 读到已失效的令牌。 [#2970](https://github.com/jlcodes99/cockpit-tools/issues/2970)
- **Antigravity 唤醒**：IDE 未内置语言服务器时，手动测试、唤醒验证和定时任务可使用 Antigravity 桌面版自带的语言服务器。找不到语言服务器时，显示已检查的目录。 [#2977](https://github.com/jlcodes99/cockpit-tools/issues/2977)
- **Windows Codex 切号**：确认默认桌面实例的官方后台服务退出后再写入新凭据，避免旧进程延迟刷新覆盖新登录。
- **Codex API 服务生图**：配置的 `gpt-image-2.5` 来源可用时，模型列表会返回兼容名 `gpt-image-2`，客户端可发现该名称并向已配置的生图模型发起请求。 [#2861](https://github.com/jlcodes99/cockpit-tools/issues/2861) [#1700](https://github.com/jlcodes99/cockpit-tools/issues/1700)
- **Antigravity 额度**：仅在额度摘要返回 Gemini 4 Argon 周窗口时显示该周限。模型额度与 5 小时额度不会再被显示成周限。 [#3017](https://github.com/jlcodes99/cockpit-tools/issues/3017)
- **WorkBuddy 与 CodeBuddy CN 悬浮卡**：按账号页的积分分类展示合计，同一分类下的多份赠送包一并计入。 [#1068](https://github.com/jlcodes99/cockpit-tools/issues/1068)
- **Windows 悬浮卡片**：显示时按目标屏幕的缩放比例定尺寸，换屏或窗口尺寸变化后可按内容重新缩小。 [#3008](https://github.com/jlcodes99/cockpit-tools/issues/3008)
- **WorkBuddy 切号**：同时安装 WorkBuddy AI 时，切号使用国内版客户端。路径扫描会排除安装元数据明确标记为国际版的客户端。 [#3067](https://github.com/jlcodes99/cockpit-tools/issues/3067)
- **Codex 重置卡自动使用**：服务端明确未扣卡且触发条件相同时短暂退避。用卡记录展示生效规则、实际查到的剩余卡数和额度，以及服务端返回的已用卡片编号和重置窗口数。 [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)
- **主窗口尺寸**：开启窗口记忆后，从托盘退出会保存最后的位置和大小；重启时若恢复为最大化，取消最大化后仍会回到保存的尺寸和位置。 [#2984](https://github.com/jlcodes99/cockpit-tools/issues/2984)
- **Codex 历史修复**：预览列出序号重复的压缩历史。完整修复会在写入前检查，独立索引修复可继续处理其他会话并保留受影响的历史。([#2986](https://github.com/jlcodes99/cockpit-tools/issues/2986))
- **Codex 本地项目**：可单独预览和恢复项目及会话归属。启动时暂缓恢复会提示原因、可读取的状态文件大小和继续操作的入口。([#3034](https://github.com/jlcodes99/cockpit-tools/issues/3034))
- **Codex 混合模型路由**：第三方 Responses 请求超时或提前断开、无法确定是否已执行时，直接返回上游错误，避免重复生成。([#2551](https://github.com/jlcodes99/cockpit-tools/issues/2551))
- **Codex 会话迁移**：可导出包含分支或回退记录的完整聊天历史，并导入其他实例或电脑。导出和导入预览会逐条提示不可迁移的会话。 [#2465](https://github.com/jlcodes99/cockpit-tools/issues/2465)
- **Codex API 服务额度**：Cockpit Tools 和 Codex 桌面客户端的额度面板均可显示查询到的供应商额度和真实单位，提示查询失败、过期或数据缺失。供应商额度与订阅账号额度分别显示。 [#2890](https://github.com/jlcodes99/cockpit-tools/issues/2890)
- **Trae 工作台**：账号页、设置和托盘统一显示 TraeWork 与 TraeWork CN，已有账号和客户端路径可继续使用。 [#1965](https://github.com/jlcodes99/cockpit-tools/issues/1965)
- **Codex API 账号池**：连续三次上游服务故障后暂停该账号十分钟，跨模型累计。兼容账号可接手。模型别名没有兼容账号时返回可重试错误。 [#3060](https://github.com/jlcodes99/cockpit-tools/issues/3060)
- **Linux 主窗口**：使用直角窗口和应用内的最小化、最大化、还原与关闭按钮，从托盘重新打开后同样可用。 [#1914](https://github.com/jlcodes99/cockpit-tools/issues/1914)
- **界面翻译**：修复设置、账号排序和标签、签到、会话管理、模型路由、供应商用量及账号启动和导入提示缺少翻译的问题。([#2083](https://github.com/jlcodes99/cockpit-tools/issues/2083))
- **Grok 额度刷新**：账单未返回可用额度且任务额度请求失败时，继续显示上次查到的额度。
- **Grok Heavy**：账单套餐过期时显示实时订阅套餐，并从旧版账单响应中读取每周用量和 GrokBuild 用量。([#1805](https://github.com/jlcodes99/cockpit-tools/issues/1805))
- **Grok CLI 用量**：只取得任务额度时，明确提示 CLI 用量暂不可得。([#2607](https://github.com/jlcodes99/cockpit-tools/issues/2607))
- **Codex 账号总览**：切换到 API 服务等操作的成功提示在五秒后自动消失，错误提示会保留。 [#2146](https://github.com/jlcodes99/cockpit-tools/issues/2146)
- **经典侧栏**：折叠或展开侧栏时，导航项高亮背景随侧栏同步调整宽度。 [#2383](https://github.com/jlcodes99/cockpit-tools/issues/2383)
- **macOS 菜单栏**：主窗口关闭到托盘后，仍可通过菜单栏退出 Cockpit Tools。
- **macOS 菜单栏**：左键点击状态图标即可查看额度，可从额度菜单打开主窗口。 [#1638](https://github.com/jlcodes99/cockpit-tools/issues/1638)
- **Claude Desktop 登录**：后台资料探测使用临时副本，失败时保留已保存的登录 Cookie 和上次导出的登录数据。 [#3076](https://github.com/jlcodes99/cockpit-tools/issues/3076)
- **Codex 会话续聊**：向官方 Codex 转发历史时移除旧格式的消息和自定义工具通用 ID，保留工具调用关联和加密推理。 [#1773](https://github.com/jlcodes99/cockpit-tools/issues/1773)
- **Codex 供应商模型目录**：第三方与混合路由使用标准 Responses，只有模型的所有可用路由均为支持 Lite 的官方 Codex 后端时才声明 Responses Lite。 [#1868](https://github.com/jlcodes99/cockpit-tools/issues/1868)
- **Codex 终端工具**：第三方模型映射到 GPT‑5.6 Sol 等仅限 Code Mode 的壳位时，客户端会提供标准终端工具。纯官方路由保留原工具模式。 [#1934](https://github.com/jlcodes99/cockpit-tools/issues/1934) [#2104](https://github.com/jlcodes99/cockpit-tools/issues/2104)
- **Windows Codex 桌面启动**：从 Cockpit Tools 启动默认实例和多开实例时，由桌面客户端自行选择引擎，避免继承的 `CODEX_CLI_PATH` 指向旧版 CLI。
- **Codex 供应商网关**：向第三方 HTTP API 转发时保留没有 `call_id` 的客户端页面上下文和任务回执，支持旧会话续聊与 WebSocket 转 HTTP，并保留真实工具调用的关联和附带图片。从本工具启动 Codex 时，第三方 Responses 供应商默认使用实例网关。 [#3078](https://github.com/jlcodes99/cockpit-tools/issues/3078) [#3069](https://github.com/jlcodes99/cockpit-tools/issues/3069) [#1787](https://github.com/jlcodes99/cockpit-tools/issues/1787)
- **Codex API 服务超时**：在「超时与重试」中设置 HTTP 请求正文和 WebSocket 分片接收时限。界面范围与网关实际生效值一致，保存时保留已有的上游连接超时。 [#3066](https://github.com/jlcodes99/cockpit-tools/issues/3066)
- **Claude CLI 菜单栏额度**：macOS 菜单栏额度可单独选择 Claude CLI，显示当前 CLI 账号的额度。 [#3041](https://github.com/jlcodes99/cockpit-tools/issues/3041)
- **macOS Codex 本地 API**：开启系统代理时，从 Cockpit 启动的 Codex 桌面端和 CLI 仍直连本机 API，保留现有代理绕过设置。 [#2825](https://github.com/jlcodes99/cockpit-tools/issues/2825)
- **Codex 工作区名称**：Team 和 Business 账号在总览中优先显示已保存的工作区名称，登录邮箱跟在名称后面。工作区名称缺失时显示登录邮箱。 [#2875](https://github.com/jlcodes99/cockpit-tools/issues/2875)
- **Codex API 请求日志搜索**：账号筛选支持按供应商名称和账号显示名称查找。 [#2290](https://github.com/jlcodes99/cockpit-tools/issues/2290)
- **macOS Antigravity 切号**：切号和切换实例只管理当前系统用户的 Antigravity 进程，其他登录用户运行的实例不再阻断操作。 [#2912](https://github.com/jlcodes99/cockpit-tools/issues/2912)
- **macOS Codex CLI 切号**：Codex 为过长实例路径使用短控制套接字时，切号后仍可提示重启正在运行的后台进程。 [#2621](https://github.com/jlcodes99/cockpit-tools/issues/2621)
- **Codex API 服务续聊**：保留 Companion Page 上下文，原账号不可用时，有符合条件的备用账号即可继续原对话。 [#3074](https://github.com/jlcodes99/cockpit-tools/pull/3074) [#3072](https://github.com/jlcodes99/cockpit-tools/issues/3072)
- **Codex API 服务工具通知**：同一次自定义工具调用连续返回多条结果后，可切换到符合条件的备用账号继续对话。已保存的历史保留原始消息、图片和进度通知。 [#3085](https://github.com/jlcodes99/cockpit-tools/pull/3085)
- **Qoder IDE 兼容性**：识别新版与旧版安装，导入、切号和启动使用同一资料目录。Windows 新资料目录先由客户端初始化再切号，并区分资料目录与启动失败。支持设备凭据续期和组织账号隔离，企业管理的额度不再显示为零。 额度刷新返回 HTTP 401 时先续期设备凭据并重试，新凭据仍被拒时提示重新授权。 [#2374](https://github.com/jlcodes99/cockpit-tools/issues/2374)
- **Codex Responses Lite**：工具搜索未指定执行方式或指定由服务端执行时，改由客户端执行，延迟加载的 MCP 工具仍可被发现。 [#3053](https://github.com/jlcodes99/cockpit-tools/pull/3053) [#3012](https://github.com/jlcodes99/cockpit-tools/issues/3012)
- **Codex API 服务请求头**：请求上游时剔除入站代理和 CDN 路由请求头，包括携带客户端 IP 的请求头。 [#2836](https://github.com/jlcodes99/cockpit-tools/pull/2836)
- **Claude Desktop 实例目录**：启动时使用所选实例的数据目录，检查两种目录结构下的 Cookie 数据库锁。 [#3032](https://github.com/jlcodes99/cockpit-tools/pull/3032)
- **CodeBuddy CN 额度明细**：可用的资源包排在前面，并优先展示即将到期的资源包。 [#2691](https://github.com/jlcodes99/cockpit-tools/pull/2691)
- **ChatGPT 桌面客户端适配**：恢复新版 macOS 和 Windows 客户端的原生续写、运行中接管的 API 服务额度兼容，以及符合条件的自定义供应商 Ultra 推理档。保留原生语音会话 ID 并校验通话目标，用量状态栏和 DeepSeek 余额跟随新版输入区底栏。 [#3059](https://github.com/jlcodes99/cockpit-tools/issues/3059)
- **Codex API 服务速度和额度**：默认及多开实例使用 API 服务启动时统一采用服务内选定的速度，适配新版 macOS 和 Windows 客户端的原生速度切换。桌面订阅额度用尽后，当前 Key 范围内有可用备号且请求可安全重试时，API 服务可继续发送。 [#2720](https://github.com/jlcodes99/cockpit-tools/issues/2720)
- **Codex 切号后的本地侧栏**：在同一实例内保留可核验的本地项目置顶、颜色、图标、会话排序和旧版会话置顶。云项目与远程侧栏状态继续按账号隔离，官方客户端重新创建账号归档后仍可恢复旧账号状态。
- **Codex 实例切换**：指定实例可仅切换账号或模型供应商。供应商网关随目标实例启动，停用 API 服务后恢复原账号的本地项目状态。项目准备推迟时，在切换或服务操作中提示如何重试。 [#1871](https://github.com/jlcodes99/cockpit-tools/issues/1871) [#1776](https://github.com/jlcodes99/cockpit-tools/issues/1776) [#2188](https://github.com/jlcodes99/cockpit-tools/issues/2188)
- **Codex API 服务会话标识**：会话映射仅作用于 Codex 官方账号。第三方供应商保留原始会话 ID、线程 ID 和提示词缓存键。
- **Codex API 服务密钥隐私**：账号总览隐藏密钥时，提示气泡和无障碍描述也不再包含完整值。
- **2FA 密钥恢复**：已保存密钥和近期查询迁入本地数据库加密保存。升级时保留已有记录，旧列表为空或无法读取时，从最近一份包含已保存密钥的本地备份自动恢复。迁移中断后可以续跑。自动轮转和修改保留天数时会保留可能用于恢复的旧备份，直到迁移完成并确认本机恢复检查点就绪。配置备份以原有 v1 格式导出并还原已完成迁移的列表。主库文件缺失时，可在 2FA 页面校验并恢复本机加密检查点。
- **APIKEY.FUN 已保存密钥**：自动将已有密钥迁入应用加密存储，WebView 存储变化后仍可使用。保存后在后台更新本机加密备份，主文件缺失时可在密钥管理页校验并恢复。可单独导出旧版密钥列表格式的明文 JSON。
- **唤醒历史**：Antigravity 和 Codex 的唤醒历史改用本地数据库。历史页会先显示可用记录，剩余旧记录在后台恢复。Codex 唤醒任务和执行结果独立于历史加载。迁移期间旧任务文件无法读取时，已保存的任务规则和可用的运行状态仍可使用。
- **Codex 唤醒执行状态**：升级时保留旧任务的最后运行时间和结果。已认领的定时任务即使在执行中途退出，重启也不会为同一计划时段再次发起请求。 停用正在运行的额度重置唤醒会取消尚未完成的请求，重启后不会重复执行同一次额度重置事件。 [#2539](https://github.com/jlcodes99/cockpit-tools/issues/2539) [#2347](https://github.com/jlcodes99/cockpit-tools/issues/2347)
- **Antigravity 唤醒**：升级时保留任务规则和最后运行时间。任务页、自动刷新和数据导出共用本地配置，已认领的定时或配额重置唤醒在重启后不会重复发起。
- **Antigravity 唤醒验证**：账号的最新验证结果和批次历史迁入本地数据库。旧记录在后台恢复时会先显示已有结果，已显示批次可在迁移期间删除，删除后不会重新出现。
- **账号分组**：各平台的分组、成员顺序和 Codex 配额刷新策略迁入本地数据库。升级时保留旧分组，页面编辑、导入和数据导出读取同一份数据。
- **Antigravity 账号索引**：桌面端和 CLI 共用本地账号索引与当前账号引用。升级时保留已有账号 ID 和排序，旧文件留存，迁移不会恢复已删除的账号。
- **Codex 账号索引**：桌面端和 CLI 共用本地数据库中的账号摘要和当前账号引用。升级时保留账号顺序、订阅到期时间和旧索引文件。
- **平台账号索引**：Claude、CodeBuddy、CodeBuddy CN、Cursor、GitHub Copilot、Grok、MiniMax Code、Qoder、WorkBuddy、ZCode 和 Zed 将账号摘要保存在本地数据库。后台迁移期间旧索引仍可读取，完成后原文件继续保留。
- **账号身份恢复**：Kiro、Windsurf 和 TRAE 的账号索引与身份字段迁入本地数据库。后台会补齐缺失身份，保留较新的账号更新和删除结果。
- **界面偏好保存**：Codex 顶部页签、额度显示、导入偏好和隐私模式会在 WebView 存储变化后保留。配置备份会保存已迁移的偏好。
- **运行偏好保存**：升级后保留 Antigravity 客户端选择、唤醒兼容模式、账号刷新间隔和单账号例外、代理和卡片时间显示，以及 Claude CLI 最近使用的目录。
- **布局偏好保存**：WebView 存储变化后仍保留平台布局、侧栏模式、分页大小、记住筛选开关、自定义布局图标和紧凑分组外观。配置导出包含这些设置，平台布局导入保存成功后立即更新桌面布局。
- **账号页筛选记忆**：已保存的筛选、排序和视图选项随应用数据保留，升级时会在后台恢复，清除后的筛选不会从旧存储重新出现。
- **账号页显示偏好**：升级后保留选中的账号分组、Codex 和 Claude 布局、各平台接入提示的折叠状态及实例排序。Antigravity 和 Codex 会保留自定义账号排序开关和顺序，Antigravity 的实例账号选择器沿用相同的排序偏好。Codex 也会保留 API 服务显示偏好、最近选择的唤醒模型、代理导入协议、模型供应商排序和 CLI 最近使用的工作目录。
- **本地显示偏好和游戏记录**：升级后保留悬浮卡最近的平台和打砖块积分记录。配置备份使用应用已保存的语言设置。
- **账号首屏缓存**：账号列表可先显示缓存中的展示数据。账号编辑和 Codex 启动预览从本地存储读取凭据时显示加载状态，读取失败可在弹框内重试。
- **CLI 账号存储**：共享账号模块沿用桌面端的账号详情加密格式，能读取旧明文详情，并在保存时加密。CLI 可迁移 Cursor 和 GitHub Copilot 的旧索引，并重建缺失的 Cursor 索引。恢复未完成时会提示，并显示已有可用账号。
- **实例绑定**：桌面端和 CLI 共用本地实例登记。现有绑定和启动设置在后台迁移，目录清理根据当前登记保护仍在使用的实例。
- **平台当前账号**：各平台的当前账号引用独立写入本地数据库。升级保留已有映射，并发切号和旧引用清理不会覆盖较新的选择。TRAE 各版本的账号页、总览和自动刷新按同一份当前账号解析结果工作。
- **Codex 重置卡执行记录**：请求标识、待确认用卡、冷却时间和执行记录保存在本地数据库，升级和重启后可继续使用。迁移期间可照常编辑规则。记录达到上限时，优先保留成功用卡记录。 [#3054](https://github.com/jlcodes99/cockpit-tools/pull/3054)
- **签到历史**：WorkBuddy、MiniMax Code 和 TRAE 中国版的签到历史迁入本地数据库，保留已有记录、同日合并和保留期限。历史页先显示可用记录，其余旧记录在后台恢复。WorkBuddy 同时导入仍可读取的早期 WebView 历史。
- **自动签到进度**：WorkBuddy、MiniMax Code 和 TRAE 中国版升级时保留各账号的调度时间和已签到日期。修改时间窗口时保留当天已完成的进度，TRAE 手动和自动签到复用原有设备标识。
- **Antigravity 切号历史**：桌面端和命令行共用本地数据库。后台迁移时，桌面端先显示已有记录，并随迁移推进更新。
- **Antigravity 额度悬浮卡**：分别显示各个已返回的额度窗口，包含账号实际返回的周额度。 [#2933](https://github.com/jlcodes99/cockpit-tools/issues/2933)
- **Codex 打开会话**：多份文件共用同一会话 ID 时，按所选实例的会话索引打开当前文件。 [#2841](https://github.com/jlcodes99/cockpit-tools/issues/2841)
- **Codex 中转切换**：按新供应商配置刷新实例模型列表，并保留已有会话和归档。 [#2457](https://github.com/jlcodes99/cockpit-tools/issues/2457)
- **Codex 供应商图片输入**：所选模型不支持图片时，纯文本仍走所选模型，带图请求发给已配置的识图模型。 [#1830](https://github.com/jlcodes99/cockpit-tools/issues/1830)
- **Codex API 模式会话**：客户端重启后保留 API 模式会话列表，需要时恢复本地侧栏索引。 [#1754](https://github.com/jlcodes99/cockpit-tools/issues/1754)

### 变更

- **Antigravity 唤醒**：统一使用新版语言服务器启动方式。手动测试、定时任务和账号验证无需选择 IDE 版本。
- **Codex API 服务上游故障**：连续三次上游服务失败后，将受影响的账号与模型路由暂停十分钟。每次失败请求只计数一次，成功请求会重置连续失败次数。 [#3061](https://github.com/jlcodes99/cockpit-tools/pull/3061)
- **Codex 余额开关**：关闭后隐藏中转站余额，并停止自动和手动余额查询。 [#3070](https://github.com/jlcodes99/cockpit-tools/issues/3070)
- **Codex API 服务生图**：生图模型设置会提示默认模型为 `gpt-image-2.6`。

## [1.3.81] - 2026-11-09

### 修复

- **Codex 切号后的项目可见性**：只切号后手动打开 ChatGPT，同一实例中可核验的本地项目仍可显示。项目分组优先于会话维护恢复，避免大量历史会话阻断分组显示。项目归属使用的 OAuth 用户和工作区与 macOS、Windows 官方客户端一致。
- **Codex 订阅有效期**：Cockpit Tools 运行期间每小时自动查询 OAuth 账号的订阅有效期，支持在旧日期到期前更新续订结果。各账号按到期时间的分秒错峰查询，无有效期时使用账号固定的刷新时刻。
- **Codex 重置卡自动使用**：同一账号自动用卡成功后，至少等待 30 分钟才可再次自动用卡，重启 Cockpit Tools 后仍继续计时。 [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)
- **Codex 会话索引修复**：个别会话文件或祖先历史缺失不再阻断所选实例中其他会话的索引修复；保留受影响数据，并在预览和修复结果中列出受影响 ID 与缺失来源。
- **Codex 大型会话日志**：历史索引预览和修复不再受单文件、单条记录或累计读取量的固定字节上限限制，分块扫描会话日志，无需将正文完整载入内存。
- **Codex 凭据同步**：即使进程探测返回的是桌面界面数据目录，也能从官方默认认证目录同步同一账号的更新凭据。 [#3052](https://github.com/jlcodes99/cockpit-tools/pull/3052)
- **Codex API 服务端口恢复**：从报错弹框选择清理当前端口，或切换到随机可用端口。清理失败后可在同一个弹框直接换端口。

## [1.3.80] - 2026-11-07

### 新增

- **GPT-6.1 Terra**：补齐默认实例与多开实例模型清单、API 路由、唤醒预设、模型测试、默认图片输入能力和模型名称显示；保留自定义模型清单，鹈鹕测试支持 Ultra 推理档位。
- **Codex API 生图**：增加 GPT Image 2.6 Sunburst、Flare 的原生 OAuth 图片接口路由，使用独立图片鉴权，API 服务的默认生图模型为 GPT Image 2.6。可在 API 服务的「模型与能力」直接设置生图模型及来源，并选择 2.6 Flare 或 Sunburst。通过独立图片接口转发复杂度、SVG／GIF 输出和标注编辑，并将 JSON、表单编辑输入转换为 Codex 原生图片引用。Codex OAuth 独立图片请求不再受无关对话模型的禁用设置影响，也不再发送无效的尺寸参数；API Key 和 Responses 的尺寸处理保持原有行为。
- **Codex Chat 供应商**：支持客户端工具发现，以及生成可复用摘要的远程上下文压缩。
- **Codex 重置卡自动使用**：在重置次数入口展示自动使用状态，从重置卡明细直接编辑当前账号规则，或设置公共默认规则；支持一次保存到所有账号并覆盖已有自定义及关闭配置。默认临期提前 1 小时、周剩余额度阈值 5%，不覆盖已保存规则。关闭的设置仍可查看，提供实时触发预览；应用运行期间按临期时间或周剩余额度阈值后台使用重置卡，提供执行记录并防止重复扣卡。
- **Codex 卡片排序** 拖拽账号卡片即可保存自定义顺序，保留当前筛选或分页之外的账号位置；备份包含排序及启用状态，导入时按账号身份恢复。 [#3037](https://github.com/jlcodes99/cockpit-tools/pull/3037) · [@zhbCloud](https://github.com/zhbCloud)
- **2FA 管理与迁移** 分区展示查询面板和动态码，支持按账号或类型搜索、筛选后全选及批量删除；可将所选或全部已保存账号导出为本地生成的迁移二维码，支持分页预览和 SVG 下载，适用于 SHA1、6 位、30 秒的 TOTP 凭据。JSON 备份继续导出全部已保存记录。 [#3037](https://github.com/jlcodes99/cockpit-tools/pull/3037) · [@zhbCloud](https://github.com/zhbCloud)
- **模型供应商密钥操作** 编辑已有 API Key 时可显示或隐藏密钥，并一键复制当前完整值；重新打开编辑框或切换密钥时默认隐藏。

### 修复

- **Codex API 启动**：在 macOS、Windows 上通过本工具启动未绑定 OAuth 的 API 服务或 API Key 实例时，保留已完成的新手引导状态及本地项目，无项目的实例同样生效；同一实例切换账号后保留本地项目与会话归属，多个项目共用目录时也能正确恢复。保留真正首次使用的引导，切回 OAuth 时恢复对应账号状态。
- **Codex 历史会话排序**：完整修复补写本地会话目录时保留最近活动顺序，并纠正此前修复中按最后更新时间排序的会话记录。
- **Codex API 额度冷却**：额度刷新确认账号恢复可用后解除旧额度冷却，保留查询期间的新限额及其他类型冷却。 [#3030](https://github.com/jlcodes99/cockpit-tools/pull/3030) · [@thinker1008-commits](https://github.com/thinker1008-commits)
- **Codex Windows 网关端口**：已保存的实例供应商网关端口被系统拒绝绑定时自动重新分配，保留原网关密钥。 [#3040](https://github.com/jlcodes99/cockpit-tools/pull/3040) · [@thekfjie](https://github.com/thekfjie)
- **Codex Windows 项目分组**：桌面切号后保留当前实例中可核验的本地项目和分组，保留目标账号原有排序，云项目和远程会话继续按账号隔离；修复历史索引备份刷新失败。 [#3039](https://github.com/jlcodes99/cockpit-tools/pull/3039) · [@thekfjie](https://github.com/thekfjie)
- **Codex 重置结果**：按服务端实际兑换结果提示，未使用重置卡时不再误报成功；结果不确定时重试沿用同一请求标识。 [#3024](https://github.com/jlcodes99/cockpit-tools/issues/3024)
- **Codex 模型图片输入**：自定义模型清单保存、实例接管和目录重建时保留实际路由的图片输入能力，尊重逐模型开关。 [#3035](https://github.com/jlcodes99/cockpit-tools/issues/3035)
- **Codex API 路由**：请求排队等待并发名额期间，账号进入冷却后会释放其名额并尝试符合条件的备号，不重新计算等待时限；保留续聊账号归属，无可用账号时返回可重试错误。
- **Codex API 满载恢复**：遇到账号短暂冷却或并发名额占满时，可安全重试的请求会继续等待并重新检查可用备号。等待期间保持客户端 WebSocket 连接，恢复后原对话无需再次发送消息即可继续。
- **Codex API 兼容**：保留输出预算，规范化 item ID 非法字符，清理 WebSocket 回放中的输出专属元数据，并在响应中恢复调用方原始指令。HTTP 续聊未指定工具选择时，不再重复上一轮的强制调用。原生 Lite 路由不支持的强制内嵌生图现返回明确错误，并保留原模型和协议。减少长历史和工具流参数复制，并区分图片输入能力与 Codex 专用的原始细节元数据。
- **Codex 切号**：全局状态为空或损坏时保留项目登记及恢复备份，速度设置仍正常保存，不再重建并覆盖异常状态。
- **Codex 订阅刷新**：订阅未到期时也可手动刷新有效期，账号卡片、表格、紧凑视图和启动预览入口保持一致。
- **平台布局**：批量开关保持单行，中转站与平台行的控制列正确对齐；通过表头复选框统一启用或禁用平台；历史选择超过当前布局上限时显示实际已选数量。

## [1.3.79] - 2026-11-05

### 新增

- **平台启用控制** 可单独停止不用平台的自动刷新、令牌保活、唤醒和签到，并保留手动操作。 [#2402](https://github.com/jlcodes99/cockpit-tools/pull/2402) · [@qxo](https://github.com/qxo)
- **减少动画** 统一减少装饰动画、阴影和滤镜，保留加载反馈与账号状态。 [#2964](https://github.com/jlcodes99/cockpit-tools/pull/2964) · [@lcpdeb](https://github.com/lcpdeb)
- **Codex 模型目录** 从上游更新模型目录，保留有效缓存与本地配置，新模型可随目录更新提供。 [#2669](https://github.com/jlcodes99/cockpit-tools/pull/2669) · [@jiabaoliu101](https://github.com/jiabaoliu101)
- **TRAE 国内版签到** 增加签到状态、手动领取、自动签到和执行记录，按国内版与 SOLO 国内版账号处理。 [#2729](https://github.com/jlcodes99/cockpit-tools/pull/2729) · [@eye-gu](https://github.com/eye-gu)
- **账号时间** 区分成功切号时间与配额刷新时间，支持卡片显示偏好；历史未知时间显示暂无记录。 [#2403](https://github.com/jlcodes99/cockpit-tools/pull/2403) · [@qxo](https://github.com/qxo)
- **Codex 原生下一步预测** 适配 Vite 与新版 Rspack 客户端，本地 API 连接可启用原生预测，建议通过 Tab 接受到草稿，沿用当前模型和提供方并产生额外用量。 [#2938](https://github.com/jlcodes99/cockpit-tools/pull/2938) · [@HTExplicit](https://github.com/HTExplicit)
- **MiniMax Code** 新增账号授权、本地导入、首次切号启动与独立多开；按官方接口显示昵称、套餐及积分余额，区分零余额与查询失败。支持手动签到、自动签到和执行记录，重复签到不重复累计；刷新积分保留有效 Token，实例启动与停止互不影响。 [#2919](https://github.com/jlcodes99/cockpit-tools/pull/2919) · [@SkyblueeeLabs](https://github.com/SkyblueeeLabs)
- **Codex 本地项目恢复** 保留宿主内置项目恢复流程，并提供 Windows 独立审计、恢复及回滚脚本。 [#2955](https://github.com/jlcodes99/cockpit-tools/pull/2955) · [@harryzhou0106-svg](https://github.com/harryzhou0106-svg)
- **Codex Windows 沙箱恢复** 提供按需运行的诊断与权限修复工具，支持备份和回滚。 [#2982](https://github.com/jlcodes99/cockpit-tools/pull/2982) · [@ws-cczj](https://github.com/ws-cczj)
- **PR 构建** 共享前端构建产物并复用编译缓存，使用 CI 编译配置验证各平台可执行文件。 [#1771](https://github.com/jlcodes99/cockpit-tools/pull/1771) · [@khanra17](https://github.com/khanra17)
- **发布构建** 共享构建输入、复用原生 macOS 产物生成 Universal 包，并提供仅生成验收产物的运行模式。 [#1774](https://github.com/jlcodes99/cockpit-tools/pull/1774) · [@khanra17](https://github.com/khanra17)
- **WorkBuddy 积分明细**：从账号页打开积分概览，查看有效期内和已过期的积分记录、剩余积分及到期时间。账号卡片以紧凑布局突出余额。弹框切换页签或翻页时保留已加载的记录，可查看最近 5 条消耗记录并前往官网查看完整明细。
- **Codex API 满载恢复**：可开启持续重试，等待上游模型恢复后继续可安全重放的请求。账号统计按上游尝试记录满载次数，包含重试或换号后成功的请求。
- **Antigravity 桌面切号**：使用系统凭据切换桌面账号时，同步已初始化的原生 `agy` CLI 会话。

### 变更
- **Codex API 额度换号**：确认额度耗尽后，即使关闭冷却也会排除该账号。可安全续接的请求可超出重试账号数切换至可用备号，会话亲和保留备号供调度。
- **OpenAI 用量配置**：账号与模型供应商支持独立配置可选的管理员查询 Key，调用 API Key 继续用于模型请求。用量卡片明确标注组织统计，提供配置和重试入口；未配置查询 Key 时不再提示权限不足，查询失败不影响模型调用。金额未返回时明确提示无记录，不再显示为零；小额消费保留有效精度。
- **模型供应商删除**：删除 Codex 模型供应商时连带删除关联的 API Key 账号，包含凭据失效或缺失的异常账号；单个、批量及测试结果删除入口保持一致。
- **Codex 额度重置**：成功提示简化为“已重置额度”，不再限定额度窗口。
- **API Key 代理**：API 服务请求现在遵循各 API Key 账号的代理设置，支持独立代理、继承统一代理和明确不使用代理；桌面客户端与 API 请求共用同一账号代理入口。

### 修复
- **Cockpit 网关**：共享 API 服务按实际监听设置声明 WebSocket 能力。HTTP/SSE 与 WebSocket 的 Responses 请求统一在网关处理完请求体后开始计首响，跳过保活和限额通知。
- **WorkBuddy 积分刷新**：恢复积分查询，按官方分类展示套餐基础积分、套餐赠送积分、平台奖励积分和购买积分。修复旧数据中企业 ID 为空的个人账号刷新，并从匹配的账号资料更新昵称。
- **Antigravity IDE 2.6+ 切号**：同步切换桌面、IDE 和已初始化 `agy` 的共享登录。启用切号启动时，重新打开正在运行的另一端客户端，并刷新已识别的 macOS App Hub 会话。
- **Antigravity IDE 登录**：共享模式下可从 macOS 钥匙串导入当前账号，独立 IDE 实例切号时会刷新上一个账号遗留的状态。
- **Cursor X Subscription**：显示官方每周额度重置时间，与月度账单周期分开。
- **Claude Windows 客户端**：识别微软商店版实际使用的登录目录，切号时写入客户端读取的资料。
- **Codex 网关兼容**：普通 Responses 保留托管工具，Lite 保留工具命名空间。请求日志记录生效的推理档位，发送前确认本地额度不足时可换到可用账号，短暂的用量日志写入超时不再立即中断服务。本机和局域网地址分开展示。
- **Antigravity 账号**：写入 IDE 客户端凭据后再更新当前账号。即使配额查询失败，也保存已获取的 Google Cloud 项目和服务条款信息，并在 Google 返回新刷新令牌时保存新令牌。
- **Codex API 服务**：ChatGPT 官方授权失效后，账号可通过本地网关加入 API 服务。
- **Codex 切号重启**：普通关闭超时后自动结束残留的 app-server 进程，继续切号与重启，无需手动点击重试。
- **代理状态**：内核就绪后，订阅卡片不再显示过期的内核未安装、版本不匹配或安装忙碌提示；真实的连接、配置和订阅错误仍会保留。

## [1.3.78] - 2026-11-01

### 变更

- **官方客户端兼容**：账号登录、切号和额度展示对齐当前 Claude、Kiro、Cursor、Qoder、ZCode、WorkBuddy、Devin 与 TRAE 客户端；支持 Devin ACU／美元用量、TRAE 积分计费及无限积分额度。
- **Codex 代理订阅**：通过 Mihomo 1.19.33 原生执行 Clash/Mihomo 配置，支持本地与加密节点集合、转换表达式、下载代理、DNS 及订阅规则；支持本地资源目录、带鉴权的 HTTP(S) 订阅与跳转。刷新失败时保留分组选择和上次可用配置，无关规则集合下载失败不再阻断单节点和分组。
- **Codex 速度控制**：API Key 与 API 服务接入自动启用原生速度控件，不再提供独立开关；保留受支持的超高速选项，关闭模型管理时保留原有模型来源。

### 新增

- **Codex 设备限制**：按操作显示明确的官方设备限制错误，暂停受影响操作的重试，并提供本地记录、手动重试和官方帮助入口；清理本地记录不代表释放服务端设备名额。
- **Kiro 企业凭据**：支持导入已有的微软 External IdP 凭据，并通过对应认证服务刷新。
- **APIKEY.FUN 双十一活动**：11 月 1 日至 11 日展示专属推广区、导航标识和活动链接，到期自动恢复常规内容。

### 修复

- **Kiro JSON 导入**：兼容 KiroAccountManager 的嵌套凭据与仅 Refresh Token 导出格式，保留认证类型和区域，导入后后台刷新登录态与额度；先保存新凭据再查询额度，防止旧刷新请求覆盖较新凭据或恢复已删除账号。
- **Claude 订阅与切号**：识别当前组织的真实订阅标签，包括 Free；兼容新版桌面登录 Cookie，同步恢复账号身份与 OAuth 缓存，清理旧登录态，并在下次切号时恢复中断的配置写入。
- **Cursor 切号**：同步替换凭据，清理旧 Refresh Token 和账号缓存，写入失败时保留原有登录数据。
- **Qoder 额度与切号**：区分个人与企业额度，同步保存凭据和两类缓存，凭据访问期间保持界面响应；不再把 1% 使用率误判为 100%。
- **WorkBuddy 额度**：完整读取付费／免费资源包，按日额度使用当天余额；不完整的刷新结果不再覆盖已有余额缓存。
- **Kiro 额度错误**：使用当前额度接口，不再把功能不支持或限流误判为账号封禁。
- **ZCode 登录**：BigModel 与 Z.ai 使用官方网页中转和统一桌面回调，同时兼容旧 Z.ai 回调。
- **额度标签**：Devin 按实际计费模式和日／周额度显示设置展示；Copilot 按量计费额度不再误标为高级请求次数。
- **Codex 授权提示**：移除由登录页观察推断的“客户端需授权”标识及手动清理入口；历史观察记录不再影响账号展示，真实凭据失效仍正常提示。

## [1.3.77] - 2026-10-31

### 新增
- **Cockpit 网关**：通过地址和 API Key 接入局域网共享服务，提供专属账号样式，沿用服务端模型、思考档位与生图能力；可查看自身 Key 的预算、用量趋势和请求明细，不暴露上游账号。
- **Key 预算**：支持按服务端计价的美元用量预算，可设置总额或日、周、月周期，以及每日消费、图片请求数和并发上限。
- **请求日志**：支持按会话筛选 API 服务日志，从 Codex 用量详情查看对应记录，并区分生图与改图请求。

### 变更
- **本地数据性能**：优化大数据量下的账号加载、日志查询与 Codex 用量统计，历史数据自动在后台整理。
- **OpenAI 用量卡片**：统计口径说明移入用量详情，卡片与表格保持简洁。

### 修复
- **Codex 思考档位**：修复新版客户端 API 模式下受支持模型不显示 Ultra 的问题，保留用户档位设置；需启用原生 Fast 控件。
- **API 服务续聊**：修复更换 API Key 后携带历史或响应引用续聊失败的问题，权限与用量按当前 Key 计算。
- **更新说明**：使用本地保存和安装包内置的更新记录，不再依赖 GitHub API 可用性。

## [1.3.76] - 2026-10-30

### 新增
- **Anthropic 接入**：Codex 模型供应商和 API 服务支持 Anthropic Messages，可配置鉴权、获取或手动填写模型，并使用 Claude 模型对话。支持流式回复、工具调用、网页搜索及上下文压缩；APIKEY.FUN 的 Anthropic 账号可查看余额和用量，实际能力取决于上游服务。
- **OpenAI 官方 API 用量**：使用现有 API Key 查询按 UTC 统计的消费金额、请求数和 Token；缺少用量读取权限时提供管理员密钥配置指引。官方消费不显示为剩余余额。
- **Codex 项目与会话修复**：快速修复可恢复当前本地项目和会话归属；完整修复还支持历史快照和会话索引恢复，保留云项目、凭据与聊天正文，并提供本地备份和中断恢复。感谢 @harryzhou0106-svg 提供恢复参考（[#2955](https://github.com/jlcodes99/cockpit-tools/pull/2955)）。
- **我的皮肤**：保存、切换、重命名、更换和删除本地背景图片，每张皮肤独立保存显示参数；恢复默认不会删除已保存的皮肤。
- **请求诊断**：无需记录请求正文即可查看请求、历史、工具和指令的体积，以及账号满载恢复情况，便于排查大请求失败。
- **macOS 正式包签名**：Apple Silicon、Intel 和 Universal 正式包支持 Developer ID 签名与 Apple 公证，签名版本可正常安装，无需手动移除隔离属性。

### 变更
- **API 服务**：统一使用 Rust 引擎，原有引擎选择自动迁移，保留账号、密钥、端口和会话历史；实例网关和供应商测试也使用 Rust，安装包不再依赖 Go sidecar。
- **API 协议兼容**：增强 Responses、HTTP/SSE 和 WebSocket 对话兼容性，支持连接恢复、续接与 steering，改善工具调用、压缩响应、旧式请求和用量统计的处理；已产生输出或工具执行迹象的请求不会被自动重放。
- **账号与供应商管理**：账号总览和模型供应商共用完整编辑器，可分别配置供应商默认模型和单个 Key 的模型，保留账号绑定和模型同步设置。已有供应商在后台同步时仍可使用，保存失败可在弹框内重试。
- **账号用量展示**：官方 OpenAI API 账号展示今日消耗、请求和 Token，并按官方地址提供独立标签与筛选；其他供应商保留余额和额度展示。详情继续展示上游提供的用量、套餐和模型统计；额度查询失败且无缓存时显示失败提示。
- **账号卡片**：APIKEY.FUN 卡片采用金色品牌名称和钥匙背景，Codex 账号订阅标识靠右对齐。
- **更新记录**：打开更新记录或更新弹框时读取 GitHub Release 最新说明，远端修改或删除在下次获取后生效；加载失败可在弹框内重试。
- **项目主页**：APIKEY.FUN 赞助商链接更新为 apikey.fan，保留赞助商名称和邀请参数。

### 修复
- **Codex 速度控件**：适配新版 ChatGPT/Codex 客户端，恢复模型菜单中的原生 Fast 控件；额度提示暂不兼容时，速度控件仍可独立启用。
- **API 服务续聊与换号**：响应未完成、断线重连、服务重启或重试失败后，可恢复已验证的完整历史；原账号额度耗尽时，在安全条件满足且有可用账号时自动换号。续接引用失效或 GPT 拒绝可定位的推理密文时，可在输出前安全恢复并重试；保留指令、可读摘要和配对工具结果，避免重复执行。
- **API 服务额度与满载恢复**：原账号额度重置时间已知时，可在等待预算内重新检查；满载时优先尝试可用账号，无替代账号时可进行有限的同账号重试。超过预算或无法安全重试时返回相应错误，不误报账号绑定失效。参考 [#2962](https://github.com/jlcodes99/cockpit-tools/pull/2962)。
- **API 服务连接恢复**：识别 HTTP/2 TLS 断流并清理故障连接；同一路径短时间连续失败时暂时使用 HTTP/1.1，再恢复自动协议协商。保留代理设置和已输出的工具调用，不自动重放已执行操作。
- **API 服务续接兼容**：识别旧式 `session_id`、合法的桌面和终端宿主工具结果，以及已验证历史中省略的空工具参数，减少续聊和换号时的历史误判，同时保留调用方与账号隔离。
- **Codex 模型**：官方 DeepSeek 账号使用原生 Responses 并保留思考档位，兼容第三方供应商后续 DeepSeek 型号；为 GPT-6.1 Terra 补齐 Ultra 推理档位。启用供应商模型同步时可恢复被受管速度目录接管的模型列表，保留用户自定义目录及模型上下文设置。
- **Codex 统计与启动**：补齐续写和分叉会话漏算的 Token；仪表盘按实际存在的额度窗口推荐账号。启动预览打开后若实例配置变化，启动和重启使用当前配置，不覆盖过期草稿。
- **后台刷新与编辑**：供应商卡片刷新时保持可见和滚动位置；API 服务调度、价格、超时、模型规则、Key、端口、代理、分组选择和 OAuth 绑定的未保存编辑不再被后台刷新重置，保存失败在当前弹框内提示。
- **Antigravity 额度与唤醒**：悬浮窗完整显示已有额度窗口，修正用量趋势图的日期命中和提示位置；自动唤醒的模型列表与请求参数对齐官方客户端，覆盖 Gemini 3.8 Flash、Gemini 4 Argon 和 Claude 5.5 各档位。


## [1.3.75] - 2026-10-27

### 新增
- 在 API 服务模型中加入 GPT-6.1 Terra，并支持标准、快速、Flex 和长上下文价格的费用估算。
- 新增应用背景设置：提供四款渐变预设、本地图片选择与预览，支持调整强度、模糊和图片位置。尚无图片时“自定义”卡片显示加号，点击即可选图；修改立即生效并在本机自动保存，仅保留“恢复默认”操作，不改变账号卡片和控件样式。
- 根据实际 API 地址为 Codex 账号卡片应用对应主题，包括 APIKEY.FUN、ai.ahzm.top 和 yunmoor.com，保留卡片内容与操作。
- 账号卡片与仪表盘在原有位置使用统一的额度时间样式显示 Codex 最近重置到期时间，临近到期时突出提醒；到期明细持久缓存，按账号分散在约 6 小时刷新，并限制请求并发，打开详情时立即更新共享缓存。感谢 @iamvicliu（[#2724](https://github.com/jlcodes99/cockpit-tools/pull/2724)）。
- 补充 Antigravity 的 Gemini 4 Argon、Gemini 3.8 Flash 和 Claude 5.5 模型及分组，保留旧模型、档位区别和自定义分组设置；默认自动切号仅检查当前账号实际返回的模型分组。感谢 @Chain813（[#2915](https://github.com/jlcodes99/cockpit-tools/pull/2915)）。

### 修复
- 修复 Windows 等平台本地 API Key 账号使用客户端默认模型列表时，Sol 6.1 与 Astra 缺少超高速选项的问题；保留模型列表和自定义目录，选择与请求继续使用原生速度流程。
- 修正 New API 账号卡片额度条与剩余额度文字方向相反的问题，让进度条与可用／总额度使用相同口径。感谢 @specetator（[#2923](https://github.com/jlcodes99/cockpit-tools/pull/2923)）。
- 取消单个 API 请求时，不再因取消消息被误判为超时而重启共享 Sidecar、打断其他请求。感谢 @limaomei-pixel（[#2909](https://github.com/jlcodes99/cockpit-tools/pull/2909)）。
- 将展开后的协作工具调用恢复为声明中的命名空间与名称，避免子代理协作出现不支持的工具调用错误。感谢 @jamie950315（[#2901](https://github.com/jlcodes99/cockpit-tools/pull/2901)）。
- 防止共享客户端模型目录中的第三方模型被分配给不支持它们的 ChatGPT 账号，同时保留官方 Reserve 模型调用能力。感谢 @jamie950315（[#2902](https://github.com/jlcodes99/cockpit-tools/pull/2902)）。
- Gemini 流式响应中的参数错误仅使当前请求失败，不再错误冷却账号；调用方仍能看到原始上游错误。感谢 @jamie950315（[#2904](https://github.com/jlcodes99/cockpit-tools/pull/2904)）。
- Kiro 企业账号设备授权与 Token 刷新使用 AWS IAM Identity Center 要求的 JSON 请求格式。感谢 @peisencn（[#2799](https://github.com/jlcodes99/cockpit-tools/pull/2799)）。
- Claude Desktop Gateway 切换账号时保留用户的隐私、权限、网络限制及模型设置，写入失败时保留原有可用配置；切号在后台执行，不再等待旧网关的进行中请求结束。感谢 @fflow2023（[#2907](https://github.com/jlcodes99/cockpit-tools/pull/2907)）。
- Antigravity 额度请求在缺少旧版安装元数据时使用后台探测的版本缓存，保留协议版本下限。感谢 @moyuan10086（[#2900](https://github.com/jlcodes99/cockpit-tools/pull/2900)）。
- 数据管理设置首次进入后保留已挂载内容，减少反复切换页签引起的备份扫描，其他页签不提前加载数据管理内容。感谢 @xhrxgr（[#2740](https://github.com/jlcodes99/cockpit-tools/pull/2740)）。
- 注入的速度菜单使用官方客户端内置的超高速说明翻译，避免被英文文案覆盖；保留速度档位选择和请求参数。
- 取消本地开发任务时同步清理开发版应用与前端服务，避免窗口残留和终端继续输出日志，同时保留其他应用实例。
- 减少 Windows 进程查询暂时不可用时的 Codex 启动误报：优先确认启动器返回的进程，会话检查无法安全开始时保留历史并跳过本次维护；启动结果不明确时显示待确认并提供只读状态检查，检测到目标实例运行后转为成功，避免引导重复启动。
- 统一 Codex 启动路径缺失时的引导，覆盖账号切换、API 服务、实例、CLI 和原生菜单入口。路径弹框置于其他弹框上方，支持选择程序、检测运行中应用及设置切号后自动启动；保存后继续原操作，取消或失败时不重复启动。

### 变更
- “修复会话索引”支持在 Codex 客户端和 CLI 运行时直接执行：备份并重置异常索引，保留聊天记录，提交前检查并发变化，并提示完成后重启客户端。
- 清空已发布公告，客户端成功刷新后不再显示旧公告或自动弹出公告。


## [1.3.74] - 2026-10-24

### 修复

- 适配新版 Codex 客户端，恢复未绑定 OAuth 的 API 服务及 OAuth/API 混合配置中的原生速度控件和额度提示；保留官方、远程和图片等模式的发送限制。
- 修复压缩 Codex 会话头的列表显示和恢复，支持独立压缩会话的导出与同步，保留源历史不变。
- 补齐 Astra 原生提问弹框和 clock 工具能力，保留当前 Astra/Sol 的自动审核要求，不重置已保存的模型、推理或上下文偏好。
- 多个输入框或模型菜单同时打开时，注入的模型、速度、额度和会话指标跟随当前会话；新会话不再沿用其他会话的标识与选择缓存。
- 恢复、导入会话时保留并发写入的新历史，追加会话索引而不覆盖新记录，并支持安全重试补索引；尊重官方客户端对分支引用历史的删除保护，删除未确认时保留恢复备份。
- 修正 Codex 会话快速连续勾选时选中数量与批量操作状态不同步的问题；固定计数区域宽度，移除操作栏切换状态时的淡入淡出动画。
- 修复 Rust 与 Go API 服务中部分旧会话、工具历史及新版消息被本地完整性检查提前拒绝的问题；保留工具调用兼容、账号权限和防重复执行限制，并保留上游返回的原始错误。
- 修复 Codex 启动预览中「CLI 启动」重复打开当前预览或被预览遮挡的问题；携带已确认配置进入工作目录和终端选择弹框，失败时在预览内提示。
- Antigravity 切号时保留 macOS 钥匙串已有访问授权，避免每次重设凭据访问权限导致反复要求输入密码。
- API 服务 Rust 引擎连接失败时展示本次请求使用的代理，区分连接超时、本地代理不可达和明确的代理认证失败，不再笼统提示上游未授权；保留账号及上游真实拒绝原因。
- Codex 用量弹框遇到本地临时读取失败时有限重试，Cockpit 重新连接后恢复查询，并保留已确认数据和分页位置；减少用量统计查询中的重复计算。
- Windows 启动 Codex 时优先使用已配置的客户端路径，兼容官方 MSIX 安装；按目标程序解析包身份，避免无效的 StartApps AppUserModelId 阻断启动。仅在确认客户端尚未启动的失败后查找其他已注册客户端，启动结果不明确时避免重复启动。
- 修复 OAuth 授权后带 UTF-8 BOM 的 Antigravity 账号文件解析失败、较新备注可能被旧备份覆盖的问题；恢复前验证加密备份，恢复失败或中断时保留有效备份，保留并发保存的新数据，密钥缺失时明确报错且不生成替代密钥。
- 修复 Antigravity 桌面版回退到本地 Token 文件时可能沿用旧账号的问题；切号同步系统凭据与桌面回退文件，保留 `id_token`，回退文件同步失败时明确报错。
- 修复 Codex 账号卡片的请求数、Token 用量和费用随额度重置时间更新而反复闪烁的问题；后台刷新时保留已确认统计，不清空无关账号或窗口，额度窗口真正重置时清除对应旧统计。

### 新增

- 会话管理和启动预览新增独立的“修复会话索引”入口，用于修复编辑消息和聊天分支问题：检查所选会话及祖先历史，在原始记录完整且目标客户端已退出时，备份并重置越界的分页索引，由客户端重新生成，保留聊天记录、账号和 Provider 设置。
- API 服务调度选项和成员设置新增「会话 ID 映射」开关，默认开启；关闭后向上游保留客户端原始 Session-Id 和 Thread-Id。开启和关闭均通过弹框说明标识隔离与潜在缓存复用的取舍，不再常驻说明文字；确认后保存设置才生效。

### 变更

- Antigravity 配额查询对齐官方客户端 v2.25.0，新增 `Gemini 4 Argon (Weekly)` 额度窗口获取，并将账号卡片与列表中的额度展示调整为与 Codex 一致的单列逐行进度样式（依次展示 `Claude (5h)`、`Claude (Weekly)`、`Gemini (5h)`、`Gemini (Weekly)`、`Gemini 4 Argon (Weekly)` 五行进度）。
- Antigravity 增量授权参数对齐 Antigravity-Manager v4.9.8，保留语音转写权限；换票与刷新使用原生 OAuth 请求头，凭据剩余有效期不超过 15 分钟时提前刷新，`invalid_grant` 短暂退避重试一次后再报告失败；授权回调兼容 IPv4 和 IPv6 本地回环地址。

## [1.3.73] - 2026-10-22

### 变更
- API 服务 Rust 引擎取消文本请求的 5 分钟总时长限制、完整响应的 32 MiB 上限、输出项的 8 MiB 累计上限，以及 Chat 转换的 32 MiB／4096 项上限；Codex 流事件限制由 8 MiB 调整为单行 50 MiB。
- 图片 API 响应上限由 32 MiB 提高至 96 MiB，图片上传的 64 MiB 限制由单次请求累计调整为单文件计算；独立图片 API 保留 5 分钟总时长限制。
- 取消 WebSocket 等待客户端首条消息的 30 秒限制，Chat 供应商流限制由 8 MiB 调整为单行 4 MiB，账号并发等待队列新增最多 100 个请求的上限。
- 恢复 API 服务绑定账号的可选 OAuth 额度预留，包括 5 小时与周阈值、安全垫、保护状态及两种服务引擎的请求拦截。新绑定默认不勾选“保留 OAuth 额度”，已有绑定保留已保存的选择；若旧版本已清除预留设置，需要重新开启。
- API 服务客户端底部与概览共用当前会话的平均输出速度和按输入 Token 加权的平均缓存命中率，停止生成后保留；请求记录区分请求与返回的速度档位。
- 加快近期 API 请求记录的打开与刷新，新请求采用带索引的摘要并即时更新弹框；保留已有请求历史，不做批量重建。

### 修复
- Windows 与 macOS 的 Codex API 服务会话改为在当前页面启用额度兼容，无需重载窗口或等待后续页面加载；修正订阅额度耗尽对发送按钮的误拦截，隐藏对应耗尽提示，停用增强时恢复本地额度缓存。
- 底部与概览的输出速度、缓存命中率统一保留一位小数，直接舍弃后续位数，不四舍五入；99.99% 显示为 99.9%。
- 减少 Codex 切号后的重复账号刷新与统计，后台刷新期间保留已确认数据；限制启动前会话检查的耗时，并在启动弹框内明确提示超时或恢复失败。
- 后台刷新失败或切换弹框页签时保留已确认的请求记录，区分无记录、未关联会话与服务不可用，并拒绝旧会话或旧服务绑定的迟到结果。
- 数据库短暂读取失败时保留已核实的会话平均速度与缓存测量，缓存验证过期后及时失效，切换服务绑定或会话时不沿用旧测量。

## [1.3.72] - 2026-10-21

### 新增
- **API 服务官方优先、本地兜底**：优先使用已绑定的 ChatGPT 官方授权，遇到可恢复且可安全重试的故障后，尝试同账号本地 OAuth 通道或允许的其他账号。保留明确选择的“仅本地”、对话与工具历史、账号权限和额度限制；官方通道使用默认速度，本地回退保留请求的速度。请求详情展示实际通道及恢复结果。
- **账号测智**：“鹈鹕测智”更名，新增糖果推理、不同考点的公开精选题，以及数学、代码追踪、长文账本和依赖规划固定答案题。题名明确考点，参考解法默认展开，逐字段展示结果并区分格式符合与最终答案正确性。退役题目保留原题干与判分规则供历史记录查看；支持纯文本与 HTML 并排比较，未完成请求不计分，本地结果不等同于官方榜单成绩。
- **API 服务用量概览**：紧凑、清晰的弹框按所选模型类别展示 GPT 账号额度、DeepSeek 余额或 Grok 配额，同时显示当前会话指标和服务统计。请求记录可切换当前会话／全部服务并继续加载，保留滚动位置；账号名称、已知套餐标签、请求与实际上游模型、授权通道、Token 和性能与 API 服务口径保持一致。GPT API Key 账号数独立于请求统计读取，按当前服务和 Key 的账号范围计数，切换会话或断连保留已确认数量；弹框收窄至 660px，请求记录紧凑排版，必要时在列表内横向滚动。余额按供应商、计入余额的账号数和金额对齐展示，两页共用按概览内容自适应的高度，上限 700px 且不超过窗口高度的 85%，指标单位缩小，概览合并重复模型，点击弹框外部可关闭。无法关联或缺少有效计时的数据保持未知，历史派发依据不完整时标记为已核实统计。
- Codex 启动预览常驻“重新授权”入口，账号未出现授权失败时也可主动授权，覆盖原账号凭据。

### 变更
- API 服务额度、速度和缓存改为统一浅色底状态条，左侧以单个紫色小圆点点缀；速度显示蓝色，额度按显示值沿用账号总览配色：≥80% 绿、≥40% 黄、≥10% 橙、低于 10% 红，无数据显示“—”，点击可查看详情并刷新。 客户端输出速度统一使用 API 服务的首响后耗时口径，按当前会话近期有效请求加权，无法关联会话或缺少有效计时时显示“—”。
- API 服务客户端隐藏 ChatGPT 订阅额度提示；普通账号仍保留原生提示及真实限制。

### 移除
- 取消 API 服务启动、页面进入和普通账号添加时的官方授权自动提示；成员管理仍可手动授权，批量加入时继续处理正常账号并报告逐项失败，保留已保存的接入方式。
- 移除两种 API 服务引擎的 OAuth 额度保留、阈值和安全垫；旧保留设置不再参与调度，真实额度耗尽、Key 范围和账号并发限制继续生效。

### 修复
- 修正 Windows 更新包的安装格式标识，避免自动更新误选安装包类型。
- API 服务绑定的 Codex 客户端恢复原生听写入口与转写流程，遵循客户端原生能力和设置，不再接管听写；保留通用音频 API 与实时语音。
- Rust 与 Go API 请求在流握手后收到额度错误时也可自动恢复，覆盖未绑定官方授权的账号；先冷却耗尽的通道，再尝试安全回退，并遵守上游恢复时间，保留对话和工具安全校验。已产生输出或执行状态不明的请求不重放；未发送的候选不记失败、不占上游重试次数。
- 修复混合模式下绑定的 ChatGPT 额度耗尽后，独立 API 会话的发送按钮仍被禁用的问题；保留未保存草稿、富文本、活动对话及真实额度限制。
- Cockpit 管理的 Codex 实时语音连接在重新接管后同步当前 API 服务端口，保留自定义语音地址。

## [1.3.71] - 2026-10-20

### 新增

- **API 服务支持 ChatGPT 官方第三方授权**：绑定原 Codex 账号，在官方授权与本地网关之间选择，保留原账号资料和额度。支持授权管理、自动续期和“不再提醒”；移出服务仍保留授权，测智与唤醒优先使用已绑定授权。官方通道受模型和工具权限限制，不支持生图。
- **Codex 自动额度同步**：活跃本地 OAuth 账号每 5–30 秒自动刷新额度，无需启动 API 服务；沿用账号禁用、套餐和分组筛选设置。
- **OAuth 额度保护**：自动执行安全垫、临界区并发限制和请求前后额度确认，展示额度新鲜度与保护状态。
- **API 服务自动能力兜底**：账号不支持所需能力时，在当前 Key 授权范围内寻找兼容账号；仅在明确未执行且历史可安全重放时切换。
- **Codex 速度**：恢复标准、快速、超高速三档，保留默认设置并保存用户选择；超高速费用按标准档 6 倍估算。
- **默认开启 Codex 客户端增强**：纯 API Key 账号无需绑定 ChatGPT OAuth，即可使用官方速度菜单和麦克风录音、取消与重试；档位按模型能力显示，听写通过当前实例的转写 API 回填草稿，也可主动选择发送。原生控件在干净的新启动页面自动加载；启动加载、菜单交互和临时忙碌只延后加载，在安全的启动窗口内自动重试，保留正在使用的窗口和未发送草稿。混合模式下，绑定的 ChatGPT 订阅额度耗尽后仍可继续本地 API 对话。额度徽章在录音和窄窗口下自动让位。通用设置与 Codex 快捷设置共用配置，说明文字对齐，保留用户明确关闭的选择；实际能力与费用仍取决于供应商。
- 鹈鹕测智结果卡片支持快捷编辑和展示账号标签。

### 变更

- 改善安装包构建缓存，减少 macOS Universal 安装包的重复编译。
- API 服务新绑定 OAuth 账号默认保留 30% 的 5 小时额度和 10% 的周额度，保留已有设置；接近保留值时加快额度确认。
- 代理订阅自动更新并按需检查健康状态；沿用节点已声明的证书例外，普通 TLS 节点继续校验证书。
- OAuth 切号自动保留经本地记录验证且有效的外部桥接。
- 改善工具协议、流式响应和子智能体历史兼容，相关适配自动生效，无需额外开关或兼容模型名单。

### 修复

- 打包和验证后自动卸载临时 DMG 卷；卸载失败时保留临时文件并明确报错。
- 修复额度不足换号、重启或切换引擎后，部分宿主消息和旧工具历史无法继续对话的问题。
- 保留 TLS 故障详情并重建受影响的连接池，不强制重新授权或重放已部分输出的工具调用。
- 修复 Windows 代理进程退出后残留占用端口，以及从 SUBST 驱动器或链接目录构建时重复 React 导致的启动白屏。
- 修复模型配置保存与弹框菜单布局；统一 GPT-6 Astra、Sol、Luna 默认上下文为 272,000 tokens、最大 872,000 tokens，保留用户设置。
- 仅调整图片能力时保留 Responses 原生路径和各 API Key 独立配置。
- 启用客户端注入的受管 Codex 实例，其前端语音调用同样通过 Cockpit 代理。
- 修复更新下载重复启动、进度回退的问题。

## [1.3.70] - 2026-10-16

### 修复

- 修复 API 服务部分追问和子智能体续接失败的问题，改善重启、切换引擎和账号后的会话续接。
- 移除 API 服务对话请求的固定大小限制，改善大历史续接与读取中断的错误提示。
- 修复 Rust API 服务重启后可能因代理配置尚未就绪而返回 503 的问题。

## [1.3.69] - 2026-10-16

### 新增

- **Rust 原生 API 服务**：新增 Rust 原生引擎，新安装及首次升级默认切换至 Rust，仍可选择 Go。
- **Grok 与 Cursor**：展示服务端原始套餐值。Grok 补齐 4.7 型号能力与计费，两种 API 引擎均支持客户端工具发现、连续对话和子智能体，适配搜索与思考响应，并在后台更新兼容的请求版本。Grok 识别 The X Subscription 共享额度与实际重置周期，兼容旧套餐，不把购买余额或产品消耗占比当作独立额度；新授权补齐官方 CLI 支持的 workspace 权限。
- **Antigravity 桌面切号**：WebSocket 请求可明确指定桌面客户端，仅写入凭据或要求重启；未指定目标的旧请求保留原有 IDE 行为。

### 变更

- 顶部导航默认独立展示各平台，Codex API 服务仍与 Codex 保持分组；展开其他未自定义的内置分组，保留自定义分组和布局设置，仍可在顶部布局中手动分组。
- 移除 API 服务操作中的反代风险提示及对应确认步骤。
- **Go API 服务**：优化稳定性，改善账号切换、会话续接和错误处理。
- 更新 Codex 内置模型与默认配置，移除 GPT-5.5。

### 修复

- Windows 默认实例启动与切号使用同一自定义 `CODEX_HOME`，避免启动后读到其他目录的账号。
- Grok 设备授权缺少完整链接时使用服务端验证地址；缺少数据共享偏好时按官方 CLI 默认退出收集，保留明确偏好。用量不足 100% 时不再因四舍五入显示耗尽。
- Codex 上下文设置在当前弹框内展示配置冲突与重新载入入口；失败保留草稿，成功同步更新取消时恢复的配置。
- Codex 启动预览的模型管理展开菜单时保持弹框和操作按钮稳定，模型列表内部滚动。
- Codex 桌面代理在连续端口不可用时尝试分散候选，保留账号端口归属，说明恢复失败原因，不静默修改运行中客户端的端口。

## [1.3.68] - 2026-10-13

### 新增

- 内置网关支持选择兼容 Images API 的 API Key 账号作为生图来源。按 `gpt-image-2` 或 `gpt-image-2.5` 模型族筛选，并在账号行选择包含后缀的完整上游型号，其他自定义型号按完整 ID 匹配；支持同步单张图片生成与编辑，使用所选供应商及型号，对话继续沿用原有路由。
- 从已保存账号目录发现的生图型号及手动添加的型号会在本地保留，直到手动删除，删除后不会自动加回。账号行使用适配长名称和小窗口的紧凑型号下拉，缺少型号时可跨分页和筛选定位账号。型号目录操作超时后可重试；在用型号不能删除，实例网关准备期间删除会提示稍后重试。
- API Key 生图校验参考图片、蒙版及返回图片，阻止从本机或内网地址下载；公网 CDN 跳转在校验目标地址后仍可使用。图片获取失败或取消后，仍记录上游已返回的用量。

### 变更

- Codex API Key 账号统一显示自定义名称或请求地址的主机名，缺失时使用供应商名称或本地化账号标签。账号视图、启动预览、生图来源选择、请求记录、托盘菜单及额度通知沿用同一命名规则。
- 添加 Codex API Key 账号时默认选择「自定义」，请求地址留空；赞助供应商加载完成后不再自动选中供应商。
- 生图主模型设置增加醒目说明，明确其用于官方生图转发，与出图模型选择区分；保留官方主模型变化时的手动更新入口。
- Codex 推理档位在编辑器、保存／导入配置及生成的客户端目录中统一按 Low → Medium → High → XHigh → Max → Ultra 排列，并保留有效的显式默认值及旧配置的隐含默认值。
- API 服务请求详情区分可识别的流打开超时、流中空闲超时与客户端取消；记录中的超时阈值可定位到「超时与重试」对应字段，其他 HTTP 504 保留上游诊断。默认超时及重试策略保持不变。
- API 服务重启入口明确为「仅重启 API 服务」，说明会保留 Codex 窗口，但正在进行的 API 请求可能中断。重复点击不再重复排队重启，失败后可重试。

### 修复

- API 服务切换标准／快速后，无需重启网关，后续 HTTP 请求与同一 WebSocket 连接的新请求使用新默认档位；正在进行的请求保留原档位，客户端显式档位仍优先。运行中的服务未确认更新时，提示偏好已保存并可重试。
- API 服务请求记录使用无前缀的快速／标准短标签，快速采用橙色闪电样式；详情分别保留请求档位与上游原始回报。Codex OAuth 响应中的 `default` 不再把快速请求覆盖为标准，缺少档位证据时保持未确认。因关闭 WebSocket 而被拒绝的握手保留诊断，不再计为推理失败。
- API 服务快捷面板打开时优先显示用量统计；请求正文记录设置移至服务配置区末尾，并默认折叠，保留既有统计卡片布局及记录开关状态。

## [1.3.67] - 2026-10-11

### 新增
- API 服务与 API 账号卡片使用普通账号相同的代理按钮、预览和设置，支持跟随统一代理、选择独立代理或不使用代理。保留已有配置，设置控制启动的 Codex 桌面客户端出口，网关上游仍使用各自配置；所选代理准备失败时明确提示并阻止启动。
- Codex Responses WebSocket 支持转发中断请求，并在同一连接继续对话；HTTP 转发只中断对应响应，已知已结束回答（包括本地中断的 HTTP 回答与等待转发中断期间已结束的回答）的迟到中断会安全忽略，不会误停新回答，中断转发期间仍能及时处理客户端消息与断开。上游因托管工具等限制拒绝中断时，会保留原始错误，当前回答可继续完成，后续对话仍可进行。
- API 服务请求日志与详情显示受支持成功流式请求的近似输出 Token 速度，排除首响等待；已完整结束的回复在客户端随后断开时保留有效测量，中途取消或未完整结束的回复不测速度。当前日志页按有效样本计算加权速度，未测速度会说明短输出、缺少用量或计时、失败及取消等原因。

### 变更

- Codex 顶部导航以主内容区为中心，在宽窗口中按可见页签收拢，避免尾部多余留白；会话管理收紧搜索筛选和日常操作，仅在存在会话时展示批量操作，禁用的删除操作使用中性样式。顶部排序支持本地保存失败提示与重试，并纳入配置备份。
- 恢复 Codex 账号卡片、清单、启动预览及 API 服务页的标准／快速选择。API 默认速度与账号速度分别保存，切号时将账号速度同步到目标实例，并写入客户端当前 profile。正确转发 Fast 请求别名，避免协议转换丢失客户端明确选择的标准档或将其统计为快速。默认保持标准档；请求显式档位与已有会话的独立速度设置优先。
- Codex 会话可见性修复执行计划中的 rollout 文件时间校正，仅统计实际完成项；时间回滚保留当前文件内容，包括修复期间追加的历史。
- API 服务新 OAuth 绑定默认保留 5 小时及周额度各 10%；绑定弹框以轻量行内摘要展示当前保留比例并支持编辑，已有保留比例及关闭状态保持不变。
- API 服务请求日志按固定列对齐请求来源、账号、Token 用量、估算价值和性能；代理与请求 ID 列可按需显示并保存偏好，小窗口通过横向滚动保持字段对齐，固定操作列使用不透明背景。刷新期间保留当前列表或空状态，不再显示加载文案过渡；刷新失败时仍保留已有日志。
- API 服务请求详情采用紧凑的耗时与速度卡片、层次清晰的账号尝试记录和独立快照区域，并适配小窗口布局；页面标题、速度控件和卡片操作保持清晰，避免互相挤压。
- API 服务新配置默认每个账号允许 2 个并发请求；已有配置的限制保持不变，包括 0（不限制）。

### 修复

- 关闭应用内全局代理后恢复启动时继承的代理与绕过环境变量，首次以关闭状态启动时也保留原有环境。
- Codex API 服务在取消或连接关闭与上游失败同时发生时保留已确认的限流冷却，包括首个流事件尚未输出的情况，及时停止向已取消的客户端输出，并避免影响较新的凭据。
- Codex OAuth 续聊与本地上下文压缩回放搜索历史时补齐仅使用缓存的搜索工具声明，兼容 Responses Lite，并保留明确指定的工具选择。
- Codex OAuth HTTP 请求遇到明确拒绝的历史推理或压缩密文时仅恢复重试一次，保留消息、推理摘要和工具结果；明确的错误目标不会清理未匹配的密文，Unicode 错误文本也能安全处理。被拒密文按账号、实际认证请求头与会话隔离，后续请求避免重复发送；恢复成功后的首响耗时包含重试等待。
- Codex Chat 兼容请求缩短超长工具调用 ID，按原 ID 保持调用与结果配对，拒绝孤立结果误绑定，并避免与已有 ID 冲突。
- 使用 Chat 兼容供应商的实例网关在收到有效结束原因后支持正常 EOF，并保留末尾用量；未结束的候选回答、残缺函数参数、上游报错、读取失败与取消请求不会误判为完整回答，转换后的 Responses 事件保持正确的 SSE 分隔，空工具参数在各结束事件中保持一致。
- Codex 紧凑账号视图在窄窗口保留账号名称和操作按钮，账号表格横向滚动不再受样式加载顺序影响，固定操作列不再透出底层文字。弹框内下拉菜单显示在所属弹框上方并适配视口，备份管理的关闭操作在滚动时保持可见。唤醒任务校验定位到错误字段；唤醒、OAuth 绑定、数据迁移、Codex 启动预览、公告和 API 服务使用风险提示弹框将键盘焦点保留在最上层，关闭后返回原控件；启动预览子弹框返回实际打开它的入口，点击遮罩丢失焦点后 Tab 会回到最上层弹框，Escape 按显示层级关闭当前弹框，即使低层弹框后打开也不会误关底层，待确认的唤醒请求显示在其他弹框上方。无效数据文件导入会明确提示 JSON 格式错误，不再误提示为空。状态、CLI、诊断和备份目录说明遵循所选语言及实际行为。
- 备份目录加载失败后仍可更换；旧备份不可读时可保留原文件，仅切换到可写目录，恢复选择在重启后保留，不移动账号或应用配置数据。备份读取过慢时显示可重试的超时提示，不再一直显示加载中。
- Codex 账号授权过期、无效或被服务端撤销时，卡片、表格和紧凑视图保留重新授权入口，保存的错误提示不含原始错误码时也可重新登录。强制刷新 Token 遇到网络失败时，不再把仍有效的授权误报为已过期，也不会在没有授权失败依据时引导重新授权。
- 关闭 Responses WebSocket 传输后，已有 Codex 会话可自动回退 HTTP，保留上下文继续聊天，无需新建对话。
- Codex 普通 OAuth 账号池的语音控制连接与通话创建统一使用同一本地网关，避免 404 失败，并保留用户明确设置的语音地址。
- 切换 Codex 对话后，额度与供应商余额徽章跟随当前可见输入区，位置及所选模型展示保持与当前对话一致。
- API 服务在账号暂时读取失败时保留账号池与 Key 绑定，并自动限次重试恢复配置；部分账号不可读时，正常账号继续服务，受影响的 Key 保留原账号范围，账号重新保存后自动恢复。配置和凭据未变化且经本地核验的运行中服务可继续使用，恢复进度可见，恢复后清除旧提示；需要手动处理时提示检查账号与 Key 绑定。停用会取消恢复，已删除账号、撤销的 Key 和收紧的访问范围不会回退到旧配置。
- Codex OAuth 账号选择“不使用代理”后，重启桌面客户端会直接联网，不再依赖 Cockpit 本地转接；退出 Cockpit 不再导致这些直连启动的客户端断网。
- 原生 Clash/Mihomo 订阅节点保留原始参数，不再使用 Cockpit 自行维护的协议或参数白名单，由已安装内核在测速和使用时判断兼容性。测速失败可重试，内核配置错误与连接失败分别提示，此前被拒绝的订阅缓存会提示刷新；继续保留本地文件访问、系统路由与持久化网络集成边界。
- 订阅下载区分 TLS 连接失败、链接被拒绝和跳转受限，避免把其他网络错误误提示为跨站跳转。
- Codex 后台刷新配额、订阅或凭据时保留账号已保存的代理选择，切换节点、恢复跟随和禁用代理不会被覆盖。
- Codex 历史修复与同步保留原始 rollout 字节和分页游标；已停止的实例可以接收相同历史的新增内容，不替换已有字节。拒绝无法安全重建的分页链部分转移、分叉合并、运行中目标的历史更新及旧日志备份覆盖。
- Codex 会话导入拒绝清单与 rollout 会话 ID 不一致的包；批量导入后续会话保存索引失败时，保留此前成功导入会话的索引，仅移除当前失败会话的暂存文件。
- 设置为需要确认的 Codex 定时唤醒在确认后才发送；取消、关闭确认、超时和重启均不会发送或重放已认领请求。
- 删除导入或旧实例时保留原目录；注销实例时整目录移入回收站须匹配实例所有者，并有本应用创建目录的来源记录。
- Grok OAuth 对话转发使用当前稳定版客户端版本，避免旧固定版本被上游拒绝；配额查询在本机 Grok CLI 版本检测失败时使用相同的新兜底版本。
- 客户端主动取消的 API 服务请求不再记成网关错误：请求日志按 499 与「客户端取消」归类，不再与网关故障混淆。
- API 服务的模型不可用错误遵循所选语言，各请求路由使用一致的说明。
- 账号并发或用量冷却等重试类错误会带上可安全透出的 `Retry-After` 重试时间，客户端可据此退避而不再盲目重试。

## [1.3.66] - 2026-10-07

### 新增

- API 服务请求日志支持首响耗时和请求详情，展示账号尝试轨迹及失败阶段；可选在本地记录有限长度的客户端与上游请求快照，默认关闭，支持单独清除已存正文。记录开关在并发保存配置及重启后保持用户选择。
- Codex Chat 兼容回复支持流式及非流式搜索 URL 引用，使用标准 Chat Completions 引用格式，文本位置兼容多段内容和 Unicode 字符。
- 语音反代支持 Codex backend 通话与控制连接路由、听写转写及 OpenAI 兼容音频接口。OAuth 账号使用 ChatGPT 转写服务并支持 JSON／纯文本返回及对应的内容类型；API Key 供应商可转发转写、翻译、语音合成及上游支持的流式响应，保留音频与语言提示，并沿用既有账号范围。混合账号池为语音合成和翻译选择 API Key，保留 OAuth 绑定限制；旧音频请求的迟到失败及重试暂停不会使新凭据失效。
- Codex 模型管理支持每模型默认推理档位，以及模型、价格、别名和路由配置的 JSON 导入导出；导入先预览冲突并说明字段缺失、格式无效或不受支持的问题，默认保留已有配置，不包含账号凭据或 API Key，导入价格后在后台更新历史费用估算。
- API 服务账号池失败记录显示可复制的请求 ID 与失败时间，便于对照日志排查；不同 API Key、模型和请求类型的诊断分别保留，无关请求成功或迟到结果不会清除较新的失败。
- 通用设置与 Codex 设置弹框支持在 OAuth 切号时可选保留已安装的 Codex Web GPT 桥接；仅保留经本地集成记录验证的桥接，默认关闭。
- API 服务账号池异常显示相关账号及具体筛选原因，区分账号范围不匹配、凭据映射失败、绑定账号未加载及未进入当前请求候选池；客户端同步收到本地化的范围筛选错误说明。
- 账号池异常新增“检查绑定／检查配置”和逐条“清除记录”；公开 Key 可直接定位到对应策略，生图、内部和实例请求进入账号页并提示对应检查方向。清除仅移除诊断记录，保留账号认证、额度及调度状态，后续失败时重新显示异常。
- 生图转发支持单独设置主模型，与图片工具模型分别配置；留空沿用 gpt-5.5，所选 OAuth 账号需支持该主模型的 image_generation。
- Codex 额度设置支持选择参与平台及分组定时刷新的 OAuth 套餐；默认仍全选，手动刷新、当前账号刷新、Token 保活及其他账号类型沿用原有行为。
- 日志支持内容搜索及可选的正则表达式，可与日志级别组合筛选并复制匹配条目；筛选在可取消、带超时的后台任务中执行，日志读取在后台进行并限制等待时间，失败提示保留在日志弹框内。
- 通用设置新增可选的 OLED 配色，深色模式使用纯黑背景，浅色模式使用白色背景；保留既有默认配色和其他主题。
- Codex 会话用量新增按本地日期计算的“今天”范围及每日估算费用，沿用既有内置模型价格；包含未计价模型的日期明确显示无法估算，保留已保存范围及近七天默认值。
- 额度悬浮窗新增极简额度样式和背景强度调节，与通用设置同步；文字保持清晰，默认保留原完整卡片及背景。
- Codex 会话导入支持可选的项目路径映射，便于在电脑之间迁移聊天；更新执行目录及对应权限路径，保留消息原文，并在客户端支持时归入已有目标项目。不填写映射时保留原导入行为。
- 启动页设置支持分别选择 Antigravity APP 和 Antigravity IDE。

### 安全性

- 更新 TLS 与 QUIC 依赖，覆盖已公开的 OpenSSL 缓冲区安全、证书撤销解析和流重组内存耗尽问题。

### 修复

- Codex API 网关在刷新或旧请求迟到完成时保留较新的凭据，刷新期间隔离被拒 Token，并保留仍有效的额度冷却。
- Codex WebSocket 在激活阶段正确返回上游断链错误，客户端切换上下文窗口时重新建立响应链；Chat 兼容流区分完整结束与输出截断。
- Codex 转发保留兼容供应商的推理状态和请求的搜索来源。
- Codex 自动切号与额度预警按实际窗口时长匹配短周期及周额度阈值，支持周额度位于主窗口的仅周额度账号；忽略缺失窗口，未返回时长时沿用原字段映射。
- API Key 转发补齐内置模型能力查询，避免 GPT-6.1 Sol 的 Responses Lite 请求丢失推理上下文而失败。
- OAuth 账号缺少身份 Token 元数据时，写入客户端凭据仍可从访问 Token 补齐账号 ID；保留已有有效账号 ID，不影响独立访问 Token 登录。
- API 服务在首个有效输出前识别明确的账号额度耗尽或停用错误，并在授权候选范围内尝试其他账号；已经产生有效输出的请求保持原有处理，避免重复执行。
- WebSocket 客户端在等待上游首响时断开，会及时取消请求并释放账号并发槽位，避免静默上游继续占用资源。
- 自动识别带自定义端口的 HTTPS 代理订阅链接，避免误判为普通代理信息而无法导入。
- 自建代理组选择成员时保留展示不可用的订阅节点及原因，并提供单节点证书选项授权；明确授权后即可添加成员，弹框保持打开且保留已编辑内容。
- Codex 同优先级可用账号在各 API Key 范围与模型内均匀轮询，账号临时退出或重新进入池时仍正确推进；不同 Key 和模型不再相互占用轮次，保留既有路由优先级。账号范围先于额度保留及备用选择生效，避免范围外账号阻止授权备用账号被选中，或造成误导性的范围错误提示。
- Codex Token 在途刷新结束时保留较新的授权、账号编辑与额度数据；旧刷新响应与错误不再覆盖新凭据或误标新授权，已删除账号不会被刷新结果恢复。
- 编辑供应商 API Key 时保留接入模式、模型设置及账号记录，并保持默认实例、多开实例、模型路由及 API 服务账号绑定有效；引用更新失败时保留原账号，支持重试。
- 同一供应商下不同 API Key 分别保存模型目录、上下文设置与识图能力，保存一把 Key 不再覆盖其他 Key 的模型配置。
- Codex 启动恢复设置在通用设置及 Codex 设置弹框中一致保存与回读，关闭后不再悄悄恢复为开启。
- 混合模型路由恢复不再把 API 服务或供应商网关绑定当作 OAuth 账号，避免误报绑定账号不存在。
- 供应商网关启动失败时保留原客户端配置，避免留下不可用的本地地址；停止网关时记录实例、端口及原因，便于排查连接失败，正常停止的网关不再计为异常。
- Windows 默认 Codex 启动不再继承受管实例的配置目录与用户数据目录参数。
- 账号暂时不可用时保留 API Key 声明的账号范围，包括部分账号缺失的情况；无法解析任何公开 Key 时保留上次网关配置和认证文件，避免写出不可用配置。
- 账号卡片、启动预览和设置统一显示公开 API 服务状态；停用时确认端口释放，即使停止失败也尝试恢复客户端配置，失败在当前设置弹框内显示并可重试。
- 复制 Codex 实例后使用副本自己的会话历史和本机项目映射，包含已提交的 SQLite WAL 数据、无目录项目及历史索引过期的旧副本；历史不完整时拒绝发布副本，复制在后台执行且不占住实例登记锁，取消后不登记实例。
- macOS 关闭 Codex 时直接向选定实例请求退出，避免模拟按键权限报错及切换前台窗口，并保留该实例后台进程的清理。
- CLI 刷新凭据兼容未返回 id_token 的响应，保留轮换后的 access_token 和 refresh_token；有旧身份信息时继续保留，桌面启动仍执行凭据预检。
- 设置保存等待磁盘或配置锁时，已有配置仍可读取；保存失败保留上次成功设置，配置锁等待超时后可重试。
- Codex OAuth 完成后保存授权前填写的密码、2FA 等账号信息；本地保存失败时保留弹框并支持重试，无需重复授权，也不清空已有信息。
- Codex API 请求在 Rust 转发及 Chat 协议转换时保留客户端明确指定的并行工具设置；携带 Responses Lite 标记的请求继续遵守串行要求，Chat 请求未指定时保留 Lite 模型的默认串行行为。
- 重启后保留已选择的 Antigravity 客户端和分组默认平台，避免安装探测或布局兼容处理改回 IDE。
- Antigravity 自动切号沿用所选 APP / IDE 客户端，APP 使用与手动切号相同的系统凭据写入及启动流程。
- macOS 会话同步、恢复等操作支持新版 ChatGPT / Codex 内置 CLI 路径，并保留旧版客户端兼容。
- Codex 周配额及重置时间排序按实际配额窗口计算，支持仅有周额度的账号，并将缺失额度放在末尾。
- Windows Claude 切号备份兼容源文件的 EFS 加密属性，避免因目标目录无法保留该属性而中断；文件内容及原文件保持不变。
- Linux 托盘可见内容未变化时跳过菜单重建，减少 GNOME AppIndicator 重复更新；失败更新可重试。
- Codex 启动预览在账号详情超过窗口可用高度时保留标题及启动按钮，正文在弹框内滚动；Token 到期展示区分请求授权与身份信息，不再仅因 id_token 到期显示授权危险状态，刷新说明明确 id_token 仅在上游返回时更新。
- Codex 实例启动时保留与默认配置不同的独立 Skills、规则及 `AGENTS.md` 指令，避免被默认实例内容替换。
- Claude Cookie 数据库存在待恢复 SQLite 日志时，通过临时副本读取，不修改原始配置；允许未登录时打开验证窗口。
- 实例供应商网关和固定供应商路由遵守已配置的账号并发及等待限制，并发槽位保留至响应结束；按绑定账号与上游模型遵守供应商 Retry-After 暂停时间。
- 将已明确撤销的 Codex access_token 标记为需要重新授权，停止在切号及配额请求中重复使用；获取新凭据后恢复。
- 自动网关模型目录保留用户在「模型管理」中明确配置的模型，支持比内置清单更新的模型。
- API 服务请求费用估算遵守用户明确编辑的长上下文价格，包括配置了 Priority 价格的模型上的 Standard、Flex 请求；未编辑及旧配置继续使用既有倍率。
- 单账号刷新显示成功或具体失败原因，完成后恢复刷新按钮状态。
- 补齐所有支持语言中的账号分组「全部」页签翻译。
- 会话操作识别运行中的 Codex 默认桌面实例，不再要求受管实例目录参数。

## [1.3.65] - 2026-10-02

### 变更

- Codex Pro 套餐标签统一显示为 PRO 100、PRO 200、PRO 500，优先采用官方档位。各档位使用更清晰的配色，PRO 500 增加轻量扫光与星芒效果，并跟随系统减少动态效果偏好。

### 修复

- 修复 Codex 官方登录凭据回收和 Windows 安全认证存储切号问题；最终导入失败时保留凭据，支持重试导入。
- 减少大量 Codex 账号批量导入时的卡顿和重复资料查询，避免资料刷新覆盖较新的账号信息。
- 优化 Windows 下 Codex 的切号与启动速度，减少进程探测超时和重复等待，并修复启动时弹出黑色终端窗口的问题。
- 修复默认实例从账号切换到 API 服务后无法启动的问题；绑定保存失败时会停止启动并提示错误。

## [1.3.64] - 2026-10-01

### 变更
- 公共数据目录入口统一使用 `.cockpit_tools` / `.cockpit_tools_dev`；已有安装自动建立兼容链接，保留已有账号及运行中实例路径，无需手动迁移。Codex 模型供应商预览显示实际配置的存储路径。

### 修复
- 修复 Windows Codex 因历史进程 ID 已退出或被其他程序复用而无法切号、启动的问题，保留对 ChatGPT 进程的实例归属保护。
- 修复 Windows 默认 Microsoft Store 实例启动时，配置的代理未可靠传入 Codex 子进程的问题。
- 修复 Codex 模型供应商 Responses 流式回复积压到生成结束才显示的问题，回复事件现在会及时送达客户端。

## [1.3.63] - 2026-09-30

### 新增

- 新增 GPT-6.1 Sol 官方价格估算，覆盖缓存读取/写入、Fast/Flex 档位和长上下文费率。
- 内置模型目录、唤醒/鹈鹕测智选择、供应商测试候选和网关原生模型识别新增 GPT-6.1 Sol，保留已有默认模型选择；GPT-6.1 Sol 在唤醒任务和鹈鹕测智中支持 `ultra` 推理档位。
- 模型供应商提供“鹈鹕测智”入口，复用现有弹框，支持选择已保存的供应商、API Key 和模型；结果标明来源，共用历史和重试。测试使用独立临时网关，重试时重新读取已保存的凭据。

### 修复

- 模型供应商对话测试的本地 Responses 网关与唤醒统一使用默认模型 `gpt-5.6-luna`，供应商目录包含该模型时优先选择；保留手动指定模型及供应商自身的上游模型。
- 手动刷新配额失败时现在会提示本地代理错误，不再没有任何反馈。
- Windows 上扫描 Antigravity 元数据时不再探测 WSL 路径，避免顺带启动 WSL 或长时间卡住。
- 其他批次更新时鹈鹕测智结果不再自动跳走，重试失败项会继续停留在当前批次。
- 窄窗口下 Codex 账号工具栏按钮不再挤压搜索和筛选输入框。

### 变更

- 清理 5.5 之前的 GPT 内置模型、供应商测试候选和网关旧兼容槽位，DeepSeek 改用当前型号槽位；历史日志保留原有价格计算。
- Windows 构建提供包含宿主应用和资源的 `x64-portable.zip` 便携包；需要 WebView2，用户数据仍保存在正常的 Windows 用户目录。
- Codex 代理显示样式在代理预览中选择，移除通用设置和快捷设置的重复入口。

## [1.3.62] - 2026-09-29

### 修复

- 修复 Codex 模型供应商协议切换无法保存、明确删除的 API Key 被账号同步加回，以及图片能力和视觉路由配置无法正确回读的问题。
- 修复混合路由编辑模型 ID 时输入中断、取消后模型选择未恢复的问题；上下文配置需确认启用模型管理后保存。
- 修复部分 DeepSeek Responses 工具搜索请求被拒，以及 reasoning ID 在协议转换中被错误改写的问题。
- 修复外部账号导入错误推断或覆盖 API 地址的问题，保留包内明确指定的上游地址。
- 修复 Antigravity 同邮箱账号重新导入不能原位更新的问题，保留旧 ID、备注及已有绑定；读取失败时不再覆盖原账号。
- 修复 Antigravity 网页验证状态被旧配额清除、验证链接可能指向其他登录账号，以及部分免费账号配额查询失败的问题。
- 修复分组编辑覆盖 Codex 配额刷新策略、并发保存覆盖成员及读取失败后错误写入的问题。
- 修复 API 服务自动恢复账号时提前清除额度耗尽和冷却状态，以及启动时凭据刷新引起的读取竞争；凭据采用原子写入，停止刷新时等待在途任务退出。
- 修复混合模型实例入口的账号范围被全局 API 服务成员规则错误清理的问题。
- 修复 new-api 用量误用额度计数或猜测货币单位，以及 Antigravity 个人账号误走企业配额接口的问题。
- 修复代理繁忙被误报为账号配额异常的问题；本地读取支持短暂重试，闲置代理运行记录可安全回收。
- 修复 Windows 商店版 Codex 多开启动及账号隔离问题、键盘与输入法卡死，以及路径探测意外启动 WSL 的问题。
- 修复 Ghostty 启动 Codex CLI 时工作目录和环境变量不生效的问题；macOS 凭据变更后提示仍持有旧账号的 CLI 后台服务。
- 修复 Claude OAuth 刷新覆盖较新凭据的问题，并将轮转 Token 同步到绑定的 CLI 配置，钥匙串访问设有超时。
- 修复删除实例时误处理共享或自定义目录、定时唤醒重复执行，以及已停用任务继续运行的问题。
- 修复 TOTP 弹框关闭后仍刷新倒计时、下拉菜单背景透明及部分控件颜色不随主题变化的问题。
- 修复窄窗口下 API 服务标题被按钮遮挡的问题。
- 修复新版 Xcode 的 Swift runtime 查找及安装包未齐时提前公开更新的问题。

## [1.3.61] - 2026-09-27

### 新增

- Codex 账号页在测智旁新增紧凑布局的回收站，删除账号后在本地保留并支持恢复，可单个或全部导出为可重新导入的 JSON；彻底删除与清空时可选择先导出，取消或导出失败时保留账号。恢复不会自动切号、启动客户端或恢复任务及 API 服务绑定。
- Codex 代理预览支持主动检测当前运行节点的延迟，账号卡片与预览同步显示毫秒数及检测时间。
- Cockpit 重启或升级后会恢复仍在运行的 Codex 桌面所使用的原代理入口；端口冲突可在代理预览中查看并重试，无需重启桌面，也不需要独立常驻服务。
- Codex 账号卡片新增“简略、摘要、详细”三档代理展示，摘要单行展示节点与延迟，详细信息采用节省空间的紧凑行布局，并靠底显示在操作栏上方；可在 Codex 设置、通用设置及代理预览中同步切换，默认保留简略，所有样式均保留原位置的“代理”按钮。
- Codex API 请求日志新增请求时的代理节点或直连信息，覆盖官方账号的普通与流式请求，切换代理后仍保留历史记录；仅记录代理入口时会在悬停说明中注明最终节点未知，旧日志显示“未记录”。
- 数据管理新增实例残留扫描与手动永久清理入口，保护已登记实例和运行中客户端使用的目录。
- 代理管理列表支持拖拽排序，也可通过“上移 / 下移”调整，重启后保留所选顺序。

### 变更
- 代理列表的“分配”按钮统一打开分配弹框，订阅节点可在弹框内选择后再分配给账号或统一代理。
- 分配代理的账号列表新增订阅标识，颜色及标签样式跟随 Codex 账号页的统一设置。
- 移除 Codex 账号工具栏的“导出失败账号”专用按钮；失败账号可移入回收站后统一导出，删除确认同步提示可恢复和导出。
- CodeBuddy 展开的额度明细支持在账号卡片内滚动，避免长列表撑高整个页面。感谢 [@xhrxgr](https://github.com/xhrxgr)（[#2608](https://github.com/jlcodes99/cockpit-tools/pull/2608)）。
- API Service 现在会传递生图接口的结构化失败和上游断流错误，不再把未完成响应合成为成功；Codex 代理取消和 WebSocket HTTPS 代理处理也已与当前上游行为对齐。
- Chat 与 Responses 请求会保留支持的 `service_tier` 值（`priority`、`ultrafast`），并删除不支持的值。
- Codex 官方账号请求会携带与当前模型和服务等级一致的路由信息；API Key 透传行为保持不变。
- 新建自定义代理策略的健康检测间隔默认为 30 秒，可在高级设置中调整；保留已保存策略及订阅自带的检测间隔。
- Codex 桌面在没有账号代理且启用全局代理时，同时向 Chromium 注入全局代理参数；含认证凭据的代理地址保留原有环境变量注入方式。
- Codex 同一账号的账号请求、API 服务与桌面转接共用固定代理入口和选路内核，避免各通道独立选出不同节点；切换出口时已有连接可继续传输。
- 不再写入 Codex 已移除的远端压缩开关，也不再仅凭保存该配置就报告已启用本地压缩。
- Codex 代理预览与账号代理设置支持“跟随统一、独立代理、不使用代理”三种模式；解除代理后不再自动使用统一代理，已接入本地转接的桌面保留入口，新连接按新模式连接。
- Codex 代理预览中的运行记录、近期请求和代理日志按内容向下展开，可通过弹框主体统一滚动查看更多条目，标题与底部操作按钮保持可见。

### 修复
- 测智的错误详情会保留上游错误消息、错误码、响应未完成原因及连接或解析异常，不再统一显示模糊提示；账号凭据会脱敏，已收到的内容仍可查看。
- 修复严格校验的第三方 Responses 服务拒绝 Codex 多 Agent 会话请求的问题，保留 Agent 消息正文和路由信息。感谢 [@lwwtl](https://github.com/lwwtl)（[#2609](https://github.com/jlcodes99/cockpit-tools/pull/2609)）。
- 修复部分非流式 Responses 请求在上游已结束后仍报超时的问题，并正确保留失败和未完成状态。感谢 [@wzxsph](https://github.com/wzxsph)（[#2332](https://github.com/jlcodes99/cockpit-tools/pull/2332)）。
- 修复 API 服务重试后 Token 用量归入其他账号或丢失账号归属的问题；已有历史用量记录保持不变。感谢 [@yangeni](https://github.com/yangeni)（[#2379](https://github.com/jlcodes99/cockpit-tools/pull/2379)）。
- 修复保存配置期间关闭 Codex 启动预览后，待执行的启动或实例切换仍可能继续的问题；已成功保存的配置仍然保留。感谢 [@y4ho0](https://github.com/y4ho0)（[#2545](https://github.com/jlcodes99/cockpit-tools/pull/2545)）。
- 补全韩语 2FA 查询页面及 OTP 输入说明的本地化。感谢 [@jakero](https://github.com/jakero)（[#2595](https://github.com/jlcodes99/cockpit-tools/pull/2595)）。
- 修复账号页标题和账号筛选回退为英文的问题，并在简繁中文界面缩放说明中补充 Ctrl 快捷键。感谢 [@HUF457](https://github.com/HUF457)（[#2113](https://github.com/jlcodes99/cockpit-tools/pull/2113)）。
- 修复新版 macOS ChatGPT 切号时无法识别内置后台进程的问题；启动前核对目标账号绑定，代理入口创建失败时明确报错，不再静默改用其他出口，并区分这些故障与授权失败。
- 修复 Windows ChatGPT 切号时将已有进程或多开实例误判为新默认实例的问题；关闭前核对实例归属，启动后确认稳定的新进程。Windows 桌面识别改为 ChatGPT.exe，不再匹配旧 Codex.exe。
- 修复 Codex 模型供应商网关改写推理条目 ID 导致继续对话时加密内容校验失败的问题，保留普通消息和工具调用的 ID 兼容处理。
- 修复 macOS 删除 Codex 实例后仍残留对应应用数据目录的问题。
- 修复 Codex 账号启用代理后切号启动时的 HTTP 连接失败，并完善回复与压缩中断的连接诊断，不记录凭据或对话内容。
- 修复更新或重启后自定义侧栏布局被重置，Grok CLI 等平台回到「更多平台」的问题。

## [1.3.60] - 2026-09-25

### 新增
- **Codex 代理功能**：支持订阅导入、手动添加、统一代理、账号独立代理及批量绑定；提供节点切换、分组测速、自动选择、故障转移和负载均衡，可查看出口 IP、连接流量与请求日志。
- **Codex 顶部布局设置**：支持调整页签顺序及「更多」菜单。

### 变更
- **支持新版 WorkBuddy**：支持账号切换与本机账号导入。
- **更新 Codex 模型配置**：修正 GPT-6 系列默认上下文，统一自动压缩阈值，并更新 GPT-5.6 Sol 费用估算。
- **鹈鹕测智与唤醒可独立运行**：无需启动 API 服务。
- **新建实例默认使用空白配置**：仍可选择复制已有实例。

### 修复
- 修复 Codex API 服务的账号异常误报、恢复后再次失效及流式回答重复问题。
- 修复切回 Codex 官方账号后供应商配置残留，以及同邮箱的 Codex OAuth 与 Grok 供应商账号相互覆盖的问题。
- 修复客户端启动卡住、弹框滚动跳动及 Codex 实例表格列遮挡的问题。

## [1.3.59] - 2026-09-23

### 新增
- **内置模型新增 GPT-6 Sol 与 GPT-6 Luna**：账号模型清单、API 服务模型选择器与唤醒模型预设都会带出这两个官方模型，顺序与官方客户端一致（排在 GPT-6 Astra 之后、GPT-5.6 系列之前）。API 服务的费用估算按官方公开价目计入标准档与快速档，长上下文按与其它 6 代模型相同的倍数计算。模型清单仍跟随官方推荐集的用户会自动补齐这两个模型，自己改过清单的用户不受影响。
- **账号额度行新增「≈$」满额折算金额**：5h / Weekly 额度行在「A $已花费」之后补一个 `≈$` 数值，按当前已用比例把本窗口费用折算成「满额约合多少」，方便判断这段额度的实际价值；窗口内没有费用或还没有用量时不显示，原有额度、进度条与重置时间都不受影响。
- **DeepSeek 模型目录补齐 V2 协作能力声明**：API 服务与 DeepSeek 目录在模板覆盖后仍保留声明，旧目录通过生成版本检查自动重建；GPT 与 Grok 的声明保持不变。
- **恢复鹈鹕测智**：Codex 账号可再次向所选账号并行发起统一提示词测试，查看生成结果、HTML 预览与并排对比，重试失败账号，并按保留天数自动或手动清理测试记录与生成文件；测试请求重新走本地 API 服务的内部调度链路，与唤醒共用账号并发、Token 与额度冷却。

### 变更
- **内建模型显示名统一带 `GPT-` 前缀**：唤醒与鹈鹕测智的模型预设、模型管理列表和受管模型目录现在统一显示为 `GPT-6 Astra`、`GPT-6 Sol`、`GPT-6 Luna`、`GPT-5.6 Sol`、`GPT-5.6 Terra`、`GPT-5.6 Luna`、`GPT-5.5`；升级后旧短名（`6 Astra`、`5.6 Sol` 等）会自动补上前缀，模型 ID 与你手动改过的展示名保持不变。
- **账号「重新授权」默认打开官方登录并显示账号信息**：账号卡片、表格行与账号异常弹框里的重新授权入口现在直接进入「官方登录」，弹框顶部固定显示目标账号邮箱与备注入口，重新授权时也能直接查看或编辑备注。
- **移除账号风控检测（已失效）**：账号总览不再提供「风控检测」入口与检测弹框，账号卡片/表格不再显示「疑似风控」「未知」等状态标签，API 服务请求日志也不再标注 state 长度与分级；唤醒与网关转发不再旁路记录 state 观测。已有本地观测数据不做删除，仅停止继续采集与展示。
- **CodeBuddy 账号总览移除「本机会话文件」列表**：会话查看统一走「会话」页签的会话管理器，总览页不再在账号列表下方显示本地 JSON/JSONL 文件列表。
- **账号总览移除 Codex 速度切换**：账号卡片、清单行、账号操作菜单与 API 服务卡片不再显示「标准 / 快速」档位选择。
- **macOS DMG 安装窗口改为两行布局**：Cockpit Tools 与 Applications 别名保持同一行，拖拽安装的动线不变；说明文件改名为「安装与常见问题.txt」并下移到第二行，内容先讲安装步骤，再讲“应用已损坏”的处理，并把不需要密码的「系统设置 → 仍要打开」放在前面，命令行方式作为备选。

### 修复
- **修复重新授权后本地网关仍用旧凭据**：重新授权或本机导入完成后会立刻把新 Token 写穿到 API 服务 sidecar，并在后台重置该账号的调度与失败状态，不再等到下一次整体重载才生效，界面也不会继续显示上一次的失败原因。
- **修复 API 服务账号「恢复」在凭据失效后没有反应**：恢复前会先强制刷新该账号的 Token 并同步给本地网关；凭据已失效（上游 401 invalidated oauth token）时账号异常弹框改为提供「重新授权」，不再只提示已提交却无法恢复。
- **修复一次性历史清理在大历史库上的内存峰值**：清理第三方推理历史时改为分批次扫描并逐批提交，回滚备份改为边扫描边落盘，内存占用不再随命中的行数线性增长；备份文件结构与覆盖范围不变，仍可手动回滚。

## [1.3.58] - 2026-09-22

### 新增

- **账号风控检测**：账号总览新增「风控检测」入口，按官方上游返回的 `x-codex-turn-state` 长度判断：`state` 为 312 即在账号卡片标记「疑似风控」（单次即判定），292/332 视为正常并自动摘除标记，其它长度只提示长度异常。检测、唤醒与 API 服务转发都会记录观测，点开可查看时间、state 长度与判定依据。只记录长度，不保存 state 原文；API Key 账号不参与。
- **API 服务请求日志显示 state 长度与疑似风控**：每行请求记录补充上游 state 长度；`state` 为 312 时直接标出「疑似风控」，其它长度如实显示，缺失时标出「未返回 state」。
- **中转站密钥改为横排表格，并可把官方配置一键写入本机**：密钥列表按「名称 / API 密钥 / 模型 / 用量 / 状态 / 添加时间 / 操作」横排展示，只显示本地保存与查询得到的真实数据；每行提供「使用密钥」弹窗，按该密钥真实返回的模型自动识别分组，渲染 Codex App、Codex CLI、Claude Code、Claude Desktop 的官方配置，并可直接写入 `~/.codex/config.toml`、`~/.codex/auth.json`、`~/.claude/settings.json`（写入前自动备份，JSON/TOML 合并写入不覆盖其它配置）。原有的「添加到 Codex / 添加到 Claude / 添加到 Claude CLI」入口保留为横排按钮。
- **Codex 启动预览按卡片记住目标实例**：账号卡片、API 服务卡片和模型供应商卡片会各自记住上次在启动预览里选择的目标实例；再次打开时仍选中该实例，实例被删除后回退到默认实例。
- **API 服务支持把生图交给指定 GPT 账号**：启动预览提供与 DeepSeek 一致的「启用 GPT 生图」。勾选并选择 GPT 账号后，生图与图片编辑由所选账号执行并消耗其额度，对话仍按账号池调度。未启用时保持原有调度。
- **DeepSeek、Grok 模型支持 Codex 子智能体协作**：可派发、通讯和续跑子智能体，`wait_agent` 能正常等待结果；Grok 模型目录补齐多智能体能力声明，新开的 Grok 会话会注入协作工具。官方模型行为不变。
- **API 服务明细同时展示请求模型与实际上游模型**：日志首行保留客户端请求模型，第二行标出实际上游模型；仅在没有记录上游模型时回退为单行。
- **macOS DMG 安装包内附「已损坏」排查说明**：安装窗口附带双语说明，解释 Gatekeeper 提示（尚未接入 Apple Developer ID 签名与公证），并给出 `xattr` 与「仍要打开」两种处理方式。

### 变更

- **「启动后自动最小化」默认关闭**：升级后会一次性关闭该开关并写入配置；之后若再手动打开，不会被再次改回。
- **模型管理默认清单跟随账号池，并隐藏 5.5 以下官方模型**：只列出该实例或 API 服务账号池实际能承接的模型。官方模型默认只保留 `gpt-5.5` 及以上，账号池没有 GPT 能力时不再显示官方 GPT / `gpt-reserve`。Grok 供应商账号，以及只提供 DeepSeek / GLM / Kimi 等非 GPT 模型的账号（含借用 GPT 壳位的映射）不计入官方 GPT 能力；第三方 GPT 中转 Key 按它自己的模型清单提供官方 GPT 模型。未由用户主动保存的旧清单会回到跟随账号池；只有用户保存过的清单才停止自动更新，重置后重新跟随。
- **第三方 GPT 中转 Key 的模型清单直接追加进可用模型**：从上游获取到的 GPT / Codex 模型（`gpt-5.5`、`gpt-5.6-*`、`gpt-6-astra` 等）会并入该 Key 的可见模型与路由，客户端选择器、启动预览、`/v1/models` 与请求校验保持一致；不在官方推荐集里的 GPT 名字（如 `gpt-4o`）以及 DeepSeek 等账号的壳位别名仍不展示。
- **Grok（xAI）模型可使用 Codex 原生编辑文件工具**：新开的 Grok 窗口走编辑文件工具，不再退回 shell 命令。
- **Codex 唤醒统一走宿主直连 API**：由宿主带所选账号凭据直接请求官方接口，不需要本机 Codex CLI，也不需要 API 服务运行；不再提供 CLI 执行方式。API Key 账号不支持唤醒，Agent Identity 走该直连链路。
- **唤醒默认模型改为 GPT-5.6 Luna，并过滤 5.5 之前的模型**：任务与手动测试不再提供 5.5 之前的预设（含 `gpt-5.4`、`gpt-5.4-mini` 及更早的自定义预设）；已有任务会改到 GPT-5.6 Luna 并使用默认推理档位。
- **模型目录可按模型设置上下文**：支持跟随默认值、516K / 460K、1M / 900K 或自定义窗口与压缩阈值，并按模型保存。启动预览里点「应用上下文」立即写入；切到自定义会展开输入框并保留当前数值。
- **移除 Codex「超高速」选项**：仅保留「标准」与「快速」，已保存的超高速回退为标准。
- **移除鹈鹕测智**：不再提供测试入口及后台功能，已有本地测试历史不做删除。
- **同一份模型目录使用同一个压缩格式哈希**：减少仅因切换模型、哈希不同而触发的压缩。

### 修复

- **修复 Windows 切号后因托盘菜单重建卡住界面**：切号完成后先在后台读取托盘文案，再一次性提交原生菜单，不再为每个菜单项同步等待 `set_menu`。
- **修复只加 DeepSeek / Grok 账号时仍显示官方 GPT 模型**：仅用于「启用 GPT 生图」转发的绑定 OAuth 账号不再被算作账号池的 GPT 能力，API 服务启动预览与 profile 模型清单只列出对话账号真正能承接的模型；生图转发账号仍正常保留凭据。
- **修复同一会话切换模型后，DeepSeek / Grok 等上游拒绝历史请求**。
- **修复 DeepSeek 等严格 Responses 上游因历史工具调用缺少 ID 而拒绝请求**。
- **修复 Codex 账号表单滚动时弹框被带出屏幕**：添加、编辑 API Key 和切换供应商时，弹框保持固定，长表单只在内部滚动，操作按钮保持可达。
- **修复重新打开 Codex 启动预览后暂时无法操作**：后台读取配置不再锁住关闭和无关操作，读取过慢时提供超时和重试。
- **修复 Codex 网关把上下文超限当成断流反复重连**：超限交给客户端做正常的窗口处理，而不再反复重连。
- **修复 Antigravity 个人账号配额显示 100%、窗口拆分错误及 GCP ToS 误标**：个人订阅不再仅凭套餐被当成 GCP 账号；无真实项目的账号按官方 IDE 用空请求体查配额，并清理占位项目和孤立 GCP 标记。账号卡片只展示 Claude 与 Gemini 的 5h / 周窗口，缺失显示无数据而不是满额；不再因重置时间较远显示 100%，也不再把模型高低配置当成小时或周窗口。刷新失败时保留可用缓存并标记陈旧数据；手动批量刷新会跳过短期 API 缓存。([#2326](https://github.com/jlcodes99/cockpit-tools/pull/2326))
- **关闭更新提醒后不再自动弹窗**：即使远端策略要求弹窗，或检查过程中关闭提醒，也会遵守本地设置；手动检查更新不受影响。
- **修复普通 Responses 供应商无法按模型开关识图**，含大写字符的模型名也能正确保存开关。
- **`gpt-5.5` 及以上模型默认按支持图片输入处理**：`openai/gpt-5.6-sol` 这类带命名空间或后缀的写法同样生效，不再因为逐模型能力表为空被 Provider Gateway 判定为 text-only 而删掉图片；`gpt-5.4` 及更早、`gpt-reserve`、`gpt-image-*` 与非 GPT 模型保持原样，显式开关（含手动关闭）仍然优先。
- **修复升级后自定义 Responses 供应商的旧识图开关丢失导致图片被网关丢弃**：升级时会把供应商级识图开关展开成逐模型能力并落盘，网关生成配置时也会按账号级/供应商级开关补齐逐模型表，图片不会再被静默删除。
- **修复首页纵向卡片不显示额度进度条**，不改变横向布局及额度数值。
- **瞬时连接故障不再误报为账号池耗尽**：TLS、EOF 和连接重置在配置次数内重试，真实认证、配额及账号池异常保持原有处理。
- **API 服务后台维护不再覆盖用户改过的 Codex 配置**：受管连接字段被外部修改后停止维护对应实例，并保留用户的模型与上下文选择；停止服务时恢复仍由服务接管的登录态，但不覆盖用户另行登录的账号或已被外部修改的实例。
- **修复混合模型路由中的 Grok 请求不可用**：请求使用路由绑定的 Grok 账号，不会回退到其他账号。
- **修复 Grok 模型请求报「账号池没有可用账号（候选 1 个，其余为 0）」**：宿主与本地网关对 Grok 平台的 provider 命名不一致，导致 Grok 模型被注册到 Codex 账号并被 API Key 账号范围过滤；现在按网关标识归一化，Grok 请求只会命中 Grok 账号。
- **修复升级后模型目录不自动刷新**：受管模型目录新增版本戳与内容校验，应用启动时发现旧版本（或没有版本戳）会按当前生成逻辑在后台重建一次，不再依赖切号；重建保留原有模型清单与展示名。
- **删除 Grok 账号不再影响 API 服务中其他成员处理请求**。
- **修复 API 服务成员弹框中 Grok 账号不显示、平台筛选结果为空**：异步加载的账号会立即出现，切换平台后列表正确更新。
- **修复 Grok 流式工具调用的名称与参数前后不一致**。
- **修复 Codex 额度刷新在 Grok 查询过慢或被取消时丢失已刷新凭据**，刷新完成后徽章会更新。
- **修复 Grok 网关凭据过期时间不正确，同步失败后可能保留旧 Token 或恢复已删除账号**。

## [1.3.57] - 2026-09-18

### 新增

- **Codex 客户端底部额度改为跟随当前所选模型**：绑定 API 服务的实例底部按当前所选模型显示各自的样式与点击弹框。GPT 原生模型恢复「账号 / 5h / 周」三个并排胶囊，点击打开账号池状态弹框（套餐明细、Grok 平台额度行、余额行、可用/异常/冷却）；Grok 模型显示 `● Build 94%` 这类「产品短名 + 剩余百分比」，点击打开 Grok 额度弹框（产品行、账号数、剩余百分比）；DeepSeek 显示 `● 余额 ¥19.11`，点击打开余额弹框（按币种的总余额）。切换模型时样式与弹框一起切换，只显示当前模型真实存在的额度，没有数据的窗口不渲染胶囊；打开模型选择器、切换推理档位时界面上的临时占位文案不会被当成模型名，底部不会跳到其它模型的样式。刷新按钮保持不变，并在刷新账号池的同时重新拉取余额与 Grok 额度。
- **API 服务成员弹框支持跨平台选账号（默认全部平台）**：集合成员列表现在把 Codex 与 Grok 平台的账号放在同一张列表里，行内交互（勾选、优先级、生图策略默认禁用、标签、请求数）完全一致，末尾标签显示「Grok」，额度只展示 GrokBuild；顶部新增平台筛选，默认「全部平台」。勾选 Grok 账号即接入为 API 服务上游，模型目录自动带入（默认 `grok-4.6 / grok-4.5 / grok-4.3`，可在「模型与能力」中调整），也可用于混合模型路由；上游凭据由 Grok 账号统一维护，令牌过期自动刷新，本地网关仍按实例独立启动。Grok 账号只在这个入口添加，「添加账号」弹框不再单独提供 Grok 页签。

### 变更

- **「添加账号」弹框页签顺序调整**：顺序改为「官方登录 → OAuth 授权 → Token / JSON → API Key → 导入」，官方登录排在最前，并且打开弹框时默认就选中官方登录。
- **API 服务点击弹框新增一行余额**：绑定 API 服务的实例底部仍只显示账号池与额度徽章，点开弹框后在配额明细下方显示一行「余额 ¥xx.xx」。余额汇总 API 服务账号池里可查官方余额的 DeepSeek 账号，按币种合并；池里没有这类账号时不显示该行，也不展示总余额、赠金余额、充值余额等明细。

### 修复

- **修复上下文压缩使用切换前的旧模型（例如 gpt-5.5）**：账号池里没有能承接官方 GPT 模型的账号（例如只加了 Grok）时，API 服务与实例 profile 现在会强制走本地压缩——压缩由**当前选择的模型**完成，不再把远端压缩请求带着旧模型 ID 发出去；含 OAuth 订阅账号或声明了 GPT 壳位的账号池（DeepSeek 网关模式）行为不变。
- **修复账号池没有 GPT 能力时仍显示官方 GPT 模型**：API 服务与供应商网关 profile 的客户端模型清单改为只反映账号池真实能承接的模型——账号池为空、或池里只有 Grok 等第三方账号且其目录里没有 GPT/Codex 名称时，不再塞入官方推荐 GPT 集（客户端内部需要的隐藏条目仍保留）。OAuth 订阅账号、以及声明了 GPT 壳位的供应商账号行为不变。
- **修复账号池没有 GPT 能力时仍显示 `GPT-5.6 Reserve`**：API 服务 profile 的客户端模型目录只会在已有官方 GPT 模型、或用户自己列出 `gpt-reserve` 时才追加额度兜底条目；账号池清单也不再在没有账号可承接官方模型时保留它，只加 DeepSeek / Grok 账号的池子不会再出现该选项。
- **修复 Grok 供应商账号在账号总览里多占一行**：加入 API 服务的 Grok 账号只在「添加至 API 服务」的 Grok 平台行里呈现，不再同时出现在账号总览的账号列表与统计里（成员弹框仍拿完整账号列表，勾选状态不受影响）。
- **修复 GPT 名字的请求被静默交给 DeepSeek 导致工具调用失效**：DeepSeek 供应商账号不再把 Codex 内置模型 id（`gpt-5.6-sol` / `gpt-5.6-terra` / `gpt-5.6-luna`）当作客户端可见模型名，存量模型映射会迁移为 DeepSeek 官方 slug 加当前目录壳位；provider gateway 也不再把未声明的 Codex/GPT 模型 id 兜底成默认上游模型，因此 GPT 请求会明确报「模型不可用」，而不是由只能返回文本工具调用标记（如 DeepSeek 的 `<||DSML||...>`）的非 GPT 上游作答。
- **修复切换实例绑定后 DeepSeek 余额徽标与 API 服务额度徽章重叠**：切换绑定会残留上一套注入的宿主节点和定时器，两套徽章此前会叠在同一位置。现在 API 服务注入运行时会清理残留的余额宿主，切到 DeepSeek 绑定时会清理残留的额度徽章，同一位置只保留与当前绑定匹配的那一套。
- **修复上游内容审核 4xx 把 Codex 会话卡在重连循环**：DeepSeek 等上游返回 `Content Exists Risk` 这类内容审核 400/403 时，本地网关不再把原始错误抛给客户端，而是以 200 正常结束本轮并给出「本轮内容被上游内容审核拦截，请切换模型后重试」的明确文案；普通参数错误、额度与限流仍按原状态码返回。
- **修复开启混合模型路由会隐式打开「开机自启」与「启动最小化」**：此前开启实例的第三方 API 路由时会一并把 `app_auto_launch_enabled` 与 `startup_minimized` 写入全局配置，这两个开关会在没有告知的情况下被打开。现在路由不再改写这些通用设置，两个开关完全由用户控制；开启确认弹框也不再提示会启用开机自启。

## [1.3.56] - 2026-09-16

### 修复

- **修复「上下文压缩后当前任务丢失」**：压缩会先总结当前任务再继续，不再直接重置上下文窗口导致任务丢失。
- **修复「官方登录」打开官方客户端后立即关闭、读不到登录信息**：注入脚本的路径在 Windows 上没有做分隔符归一化，官方客户端启动阶段即退出；现在路径已归一化，并补上兜底——注入未生效时自动退回官方原生流程再启动一次，默认开启的「拦截浏览器跳转」可正常使用。
- **修复商店版 Codex 更新后多开实例启动失败（拒绝访问 / os error 5）**：商店更新换目录后仍沿用旧路径，每次启动都被系统拒绝，只能手动「重置路径」。现在会自动按已注册的商店包重新解析路径并重试，不再需要手动重置。
- **修复 WindowsApps 直启被拒、改走 PowerShell 兜底时丢失附加环境变量**：兜底启动现在会一并传递附加环境变量（含临时登录注入所需的 `NODE_OPTIONS`）。
- **修复商店版 Codex 更新后「客户端已经启动，Cockpit 却判定未运行」**：进程识别此前要求可执行文件全路径完全一致，商店更新换目录后会读不到真实进程 PID。现在同一商店包族即视为匹配，非商店路径仍要求完全一致。
- **修复经网关使用 DeepSeek 时工具调用与输出错位导致整轮被拒**：DeepSeek 按位置校验工具调用——同一回合的多个调用必须连续，这些调用的输出要紧跟在该批次之后，否则整段请求被拒（「调用 → 消息 → 输出」报 `No tool output found for tool call ...`，同批并行调用被输出拆开则报 `reasoning_text` 缺失），线程无法继续。发往 DeepSeek 的请求现在按批次还原顺序：连续调用保持相邻、输出紧跟批次之后，本来就合法的历史逐字节不变。
- **修复回放给 DeepSeek 时推理正文丢失导致整段请求被拒**：DeepSeek 思考模式要求回放必须带 `reasoning_text`。发往 DeepSeek 的请求现在会还原该正文，其它请求逐字节透传。

### 变更

- **修复「官方登录」在商店版 Codex 上始终报「商店版应用目录可能已被更新替换」**：Windows 会拒绝包外进程执行 `C:\Program Files\WindowsApps\...` 里的官方客户端（`os error 5` / `Access is denied`），PowerShell 的 `Start-Process` 走的是同一条被拒的路径，所以直启与兜底会同时失败，而路径本身完全正常——「重新检测路径」永远修不好。现在这两种方式都失败时会改用**包身份激活**（`Invoke-CommandInDesktopPackage`）启动官方客户端，`CODEX_HOME`、隔离的运行目录与临时登录注入用的 `NODE_OPTIONS` 都会完整传入，多开实例与「官方登录」在商店版上恢复正常。失败提示也改为说明真实原因并建议修复/重装商店版 Codex。
- **商店版启动失败不再直接把内部错误串抛给用户**：改为统一的 Windows 操作弹框，说明原因并提供「重新检测路径并重试」，诊断信息可随错误一起复制。
- **经网关使用 DeepSeek 时请求关闭并行工具调用**：从源头减少并行批次造成的调用与输出错位，已经落盘历史里的顺序问题由批次还原兜底。

## [1.3.55] - 2026-09-16

### 修复

- **修复 DeepSeek 账号在实例网关或 API 服务下上下文压缩失败**：1.3.53 起托管 provider 的名字被写成 `OpenAI`，客户端因此按官方上游处理，把压缩请求发往没有该能力的 DeepSeek，压缩必然失败并让会话无法继续（表现为压缩处报错）。现在名字改回非 `OpenAI`，DeepSeek 等第三方上游恢复本地压缩，功能与 1.3.51 / 1.3.52 一致；已经写成旧名字的实例配置会在下次启动时自动修正，不需要重新绑定。相应地，官方账号经本地网关或 API 服务时也和 1.3.52 一样使用本地压缩。
- **修复唤醒与鹈鹕测试改走 API 服务后不可用**：1.3.54 起定时/手动唤醒与鹈鹕测试统一交给本地 API 服务进程处理，但内部请求沿用了直连上游时的路径处理，把客户端路径（`/v1/responses`）裁剪成上游路径（`/responses`）后才发给 API 服务。API 服务只注册 `/v1/*` 路由，唤醒因此直接返回 404 `endpoint not supported`，鹈鹕测试更早一步在本地就报「仅支持 /v1 或 /backend-api/codex 路径」。现在内部请求保留 API 服务的对外路径，唤醒与鹈鹕测试恢复正常，仍然共用 API 服务的账号选择、Token 续期、并发与额度冷却调度。

## [1.3.54] - 2026-09-16

### 新增

- **新增「官方登录」：打开官方客户端登录，读取账号后自动关闭并清理**：添加账号弹框新增「官方登录」页签。点击后会按多开实例的空白实例方式，在应用数据目录下创建一次性的临时配置并打开官方 Codex 客户端，由官方客户端完成真实登录。在这台官方客户端里点「继续登录」不再跳转浏览器，官方生成的授权地址会直接显示在弹框里，可一键复制后拿到本机任意浏览器完成登录，也可以点「用默认浏览器打开」直接在本机浏览器继续（地址完全由官方客户端生成，Cockpit 不改写、不自行拼接、不替换参数，也不参与授权回调与 token 换取；万一本次没能截获，弹框会明确提示，官方客户端照常打开浏览器）。弹框里提供「拦截浏览器跳转，直接显示授权地址」开关，默认开启；关闭后完全走官方原生流程，仍可使用官方客户端自带的「复制登录链接」。Cockpit 一旦读到登录信息就立即关闭这台客户端，并硬删除临时配置目录、该实例的运行目录以及 macOS 钥匙串条目，不留凭据副本；随后在后台单独刷新这一个账号的额度与资料，不需要再手动刷新。成功、失败、取消都走同一套清理流程，关闭或取消都会一并清理；异常退出遗留的临时配置会在下次启动以及此后每 10 分钟的巡检中继续删除。默认实例与多开实例不受影响，临时配置也不会出现在实例列表里。
- **Codex API 服务支持自动混合路由**：账号不再按类型过滤，OAuth 账号、`OpenAI API Key` 账号、Chat Completions / DeepSeek 账号以及其他 provider gateway 账号都可以加入集合。绑定 API 服务的 profile 会把集合里的模型写入客户端模型列表，同名模型只显示一次，且 GPT 推荐集始终排在最前面：GPT 系列只保留官方推荐集且显示名与官方客户端一致（`GPT-6 Astra`、`GPT-5.6 Sol`、`GPT-5.6 Terra`、`GPT-5.6 Luna`、`GPT-5.5`），额度兜底模型改名为 **GPT-5.6 Reserve**，`gpt-5.4` 等历史兼容模型仍可被旧客户端请求但不再出现在列表里；DeepSeek 账号与 DeepSeek 网关模式保持一致，只列出账号自身模型列表里的模型（`DeepSeek-V4.1-Flash`、`DeepSeek-V4-Pro`），推理档位同样为 low / high / max 三档（含最高档）。与该网关相同，账号只要拥有可识图模型，就会为这些模型声明可发送图片，并把带图片的请求自动转到识图模型，因此选中 Pro 这类纯文本模型时图片依然可用。请求优先走原生 Codex 账号池，只存在于 Chat Completions / DeepSeek 账号的模型会按对应协议自动转换并转发；首个账号在还没有输出任何内容前失败时，会自动改用其他提供同一模型的账号重试。账号选择界面不再把这些账号标记为不支持，路由清单在服务启动时生成，不会改写你保存的配置。
- **获取本地账号支持选择多开实例**：点击「获取本地账号」时，只有一个实例仍然直接读取；检测到多个实例（含默认实例）时，会先列出实例让你指定从哪一个读取，列表显示实例名、profile 目录与运行状态。默认实例与多开实例都按官方客户端真实落盘规则读取各自 profile（`auth.json` 或 macOS Keychain），多开实例的账号不再需要手动导出导入；读取失败时错误显示在实例选择弹框内，可以直接改选其他实例。

### 变更

- **API 服务里的 DeepSeek 模型默认使用最高推理档位**：从 DeepSeek 账号汇总的模型继续保留官方 low / high / max 三档，但在客户端模型目录和网关模型列表里都把默认档位声明为 `max`，配合接管 profile 时补齐 `max` 档位开关，尚未选过档位、或当前档位对该模型不可用时，DeepSeek 会直接落在最高档；你在模型选择器里已经手动选择过的档位不会被覆盖。
- **API 服务接管 profile 时自动补齐 `max` 推理档位**：Codex 客户端的「可用推理强度」默认不含 `max`，接管后会在该 profile 的 `config.toml` 中把 `max` 追加进 `[desktop] enabled-reasoning-efforts`，保留你已有的档位与顺序，仅在缺少该配置项时按客户端默认集合写入；这样 DeepSeek 等只声明 low / high / max 的模型在选择器里也能看到最高档，与 DeepSeek 网关模式保持一致。
- **Codex 唤醒与鹈鹕测试改为统一走 API 服务进程**：定时/手动唤醒和鹈鹕测试不再各自直连上游，而是与其它请求一样交给同一个本地 API 服务进程处理，账号选择、Token 续期、额度冷却、账号级并发、重试与请求日志因此共用同一套调度；这些请求会以「内部调度」显示在 API 服务的请求日志中。停用 API 服务只关闭对外入口，唤醒与鹈鹕测试不受影响，进程随应用退出一起停止。
- **Codex 授权与切号落盘对齐官方客户端**：切号写入桌面端登录信息时，`auth.json` 现在与官方 codex 同构——OAuth 账号写入 `auth_mode: "chatgpt"`，不再带历史上多余的 `type` 字段；`last_refresh` 改用官方同款时间格式，缺少更新时间时直接省略该键而不是写入 `null`；个人访问令牌（`at-` 开头）账号保持官方「只写凭据字段、不写登录方式」的形态；`auth.json` 与备份文件的权限统一收敛为仅本人可读写（`0600`）。OAuth 授权在本地 1455 端口被占用时自动改用 1457，不再直接提示端口冲突。额度与主动重置次数的查询不再伪装成网页请求，改用官方 codex 形态的 `User-Agent`（`Codex Desktop/<版本> (<系统> <版本>; <架构>)`）与 `originator`，不再携带网页专用的 `Referer`、`sec-fetch-*`、`OpenAI-Beta`、`oai-language` 等请求头。

### 修复

- **修复 DeepSeek 实例网关下自动压缩与手动压缩失败**：实例绑定 DeepSeek 供应商网关后，profile 由本地网关账号接管，接管写入会清掉切号时写入的 DeepSeek 压缩兜底，压缩因此走远端 `responses/compact` / `compaction_trigger`；而本地网关出口为兼容官方账号会把推理正文改写成 `summary`，DeepSeek 上游在思考模式下要求回传明文 `reasoning_text`，会直接以 `The reasoning_text in the thinking mode must be passed back to the API` 拒绝，表现为「上下文已压缩」处报错且会话无法继续。现在供应商网关接管 profile 后会按该 profile 补回 DeepSeek 压缩兜底（关闭 `features.remote_compaction_v2`、启用 `features.token_budget`），压缩回到本地流程；启动自愈发现网关仍健康、本次不重新接管时也会幂等补写一次，升级后无需重新绑定；切走时按原备份还原你的设置。
- **修复 Codex API 服务账号池含 DeepSeek 时压缩失败**：DeepSeek 没有服务端压缩能力——`/responses/compact` 返回 404，`compaction_trigger` 只会返回普通 message，而 Codex 的远程压缩要求响应里恰好有一个压缩输出项，因此只要压缩请求被调度到 DeepSeek 账号就必然失败（并先以 `The reasoning_text in the thinking mode must be passed back to the API` 拒绝）。现在 API 服务接管的 profile 只要账号池或路由渠道里存在 DeepSeek 上游账号，就会把该 profile 的压缩切回本地流程（关闭 `features.remote_compaction_v2`、启用 `features.token_budget`）；该改动只涉及这两个压缩键，不影响同一账号池里官方账号的 `service_tier`、联网搜索等设置，停用 API 服务或解除接管时按接管前备份精确还原。混合模型路由同理适用于其中的 DeepSeek 渠道。

## [1.3.53] - 2026-09-14

### 变更

- **Codex API 服务的 provider 改为跟随官方远程压缩链路**：托管写入的 provider 显示名改为 `OpenAI`，与官方客户端的 provider 能力判断保持一致，使自动压缩和手动压缩都走远程 `/responses/compact`；已接管的旧 profile 也会自动校正。请求仍先经过本地网关，实际压缩能力由当前选择的上游负责。

### 修复

- **修复历史工具调用不完整导致 Codex 旧会话被严格 Responses 上游拒绝**：Codex 请求现在只在调用和输出能够配对时为缺失的 `function_call` / `custom_tool_call` 补齐 `call_id`，保留已有 ID 与回放命名空间；无法配对的匿名输出会从本次请求中移除，不再生成 `call_missing_output_*` 合成 ID，旧会话不会因 `No tool call found for function call output` 无法继续。该修复覆盖本地 API 网关与 provider gateway 两条链路。

## [1.3.52] - 2026-09-14

### 新增

- **DeepSeek 实例在底部显示账号余额**：绑定 DeepSeek 账号的实例不再受接入方式限制，网关列出、CDP 注入和直连官方都会在输入框下方显示余额徽标；点击可查看总余额、赠金余额、充值余额、可用状态与币种，也可手动刷新。余额来自 DeepSeek 官方余额接口，60 秒自动刷新一次，查询失败时保留上一次的有效结果。该显示跟随「显示 API 服务额度」开关，关闭后不再注入。
- **实例网关现在可以在账号总览直接查看**：API 服务卡片上新增「实例网关」入口，显示数量与异常提示；点开后的弹框以只读方式列出所有实例级本地网关（供应商网关、混合模型路由），每张卡片按「实例与状态 → 账号 / 本地地址 / 协议 / 上游模型」对齐展示，地址行可直接复制，重启与关闭放在卡片右侧竖排；网关较多时只在列表区域内部滚动，标题、刷新与关闭按钮保持可见。
- **实例网关支持启动自愈**：宿主重启后，只要 profile 仍绑定需要网关的账号，且该网关此前启动过（或对应 Codex 实例仍在运行），供应商网关会在后台自动重建，失败会按次数重试并在实例网关弹框里显示失败原因。网关端口改为按 profile 持久化，仍处于打开状态的 Codex 实例不会因为端口变化失联；端口被占用时会自动改用新的空闲端口。
- **鹈鹕测智支持展示本轮 Token 与 5h 额度**：每个账号列会显示本轮消耗的 Token 数与 5h 额度消耗值（无法计算差值时显示剩余额度），结果详情弹框展示剩余额度与重置时间。额度优先读取上游响应头，缺失时回退到账号配额接口。
- **统计与日志支持展示 Codex 请求的速度模式**：每条请求日志都会显示实际生效的档位标记（「快速」「超高速」「标准」，客户端请求的其它档位如 flex 按原值显示），便于确认哪些请求真正以快速模式处理。取值依次来自上游实际返回的档位、客户端请求的档位和当前速度注入的默认档位，被上游降级或按标准档位处理的请求不再显示为空。
- **Codex 账号导出与导入现在会带上标签和分组**：导出「Cockpit Tools」格式时，每个账号会一并写入标签、账号备注名、账号结构与所属分组（文件夹）名称；导入同一份文件时会自动恢复这些标签与归类，同名分组直接复用，缺失的分组按文件自动创建，方便多人或多设备沿用同一套分类管理。旧版本导出的文件没有这些字段，导入行为与之前完全一致；`auth.json`、`sub2api`、`cpa` 等对外格式不受影响。
- **Codex 速度支持官方「超高速」档位**：账号总览、启动预览与实例表单的速度选择器在「标准」「快速」之外新增「超高速」（官方 service tier `ultrafast`），切号与启动时按官方客户端当前的落盘规则写入 `config.toml` 顶层 `service_tier`（快速写 `priority`，标准写 `default`），并保留旧的 `[desktop] default-service-tier` 与客户端持久化状态，切换账号后速度仍然生效。托管给官方客户端的模型目录会与官方一致地为 `gpt-5.6-sol` 声明该档位，API 服务会原样转发 `service_tier: "ultrafast"` 而不再丢弃，请求日志以「超高速」标记（官方尚未公布单独费率前，费用估算按快速档费率计算）。

### 变更

- **模型管理默认关闭，并且不再被混合模型路由打开**：升级后首次启动会把历史遗留的「模型管理」统一关闭、恢复跟随官方模型目录，且只执行这一次，之后由你自己开启或关闭。混合模型路由不再改动这个开关：它需要的那份模型目录只在实例运行期间临时生效，停止实例或退出 Cockpit 后自动恢复，其他账号和实例不受影响。

### 修复

- **修复第三方推理历史导致会话切到严格 Responses 上游或官方账号后无法继续**：DeepSeek 等第三方供应商返回的 reasoning 项会把可见推理正文放在 `content` 里，同时带上非官方的 `encrypted_content`，官方 Codex 后端会直接拒绝（`Invalid 'input[i].content': array too long. Expected an array with maximum length 0`，以及 `The encrypted content ... could not be verified`），自动压缩同样失败，导致用过这些供应商的会话切到官方账号或直连 Responses API Key 后无法继续。现在本地网关在响应出口就会把这段正文改写成合法 `summary`、把 `content` 清空，并丢弃非官方格式的 `encrypted_content`（流式与非流式、API 服务与 provider gateway 都覆盖），新产生的历史不会再出现该问题；更早写下的历史改为启动后在后台一次性迁移，不再每次切号或启动都扫描，迁移同时清理历史库与会话日志（`sessions` / `archived_sessions`），只读取推理条目、只备份被改动的内容，不再复制整库；仍在写入中的会话日志会跳过并在下次启动继续处理。
- **修复用过混合模型路由后第三方账号看不到自己的模型**：切到 DeepSeek 等 API Key / 第三方供应商账号时，模型目录不再被「模型管理」覆盖，账号自己的模型清单（如 DeepSeek Flash / Pro）会正常显示；这些账号的切换也不会再清掉你在模型管理里保存的清单。
- **修复切换账号被混合模型路由拦截**：混合模型路由现在只在实例绑定「可直接登录的 OAuth 订阅账号」时生效；把实例或默认实例切到普通账号、API Key 账号或 API 服务时，路由会自动关闭（渠道配置保留）并释放对应网关，不再报「必须先绑定 OAuth 订阅账号」而中断切换或启动。
- **修复实例不运行时实例网关仍然存在**：实例级网关现在只在实例运行期间保留，实例关闭后会自动停止并还原接管配置，也不会再出现在「实例网关」列表里；运行中的实例网关新增「关闭」和「重启」两个手动操作（关闭混合模型路由网关会同时关闭该实例的混合模型路由，渠道配置保留）。
- **修复删除账号后混合模型路由残留报错**：删除实例绑定的 OAuth 底座账号，或删除某个路由使用的 API 账号后，会自动关闭相关实例的混合模型路由（渠道配置保留）并释放对应网关，不再因为路由引用了已删除的账号而反复恢复失败并弹出与删除操作无关的提示。
- **修复开启第三方 API 路由的实例无法切换账号或启动**：启动预览现在会在实例有效绑定与所选 OAuth 订阅账号不一致时，把该账号一并保存为实例绑定，选择「直接登录的 OAuth 订阅账号」不再报「必须绑定直接登录的 OAuth 订阅账号」；该报错文案也补充了处理方式。
- **修复会话管理「打开位置」和「打开会话文件」在多实例下无效**：会话同时存在于多个实例时，原来会弹出要求输入实例 ID 的系统输入框，但界面位置列显示的是实例名称，输入的 ID 不正确就无法打开。现在改为在会话管理内弹出实例列表，直接点选位置列里显示的实例名称即可打开，打开失败的原因也会显示在该弹框内。([#2129](https://github.com/jlcodes99/cockpit-tools/issues/2129))
- **修复 Codex 会话管理里的会话名与官方客户端不一致**：会话标题改为按官方客户端的展示规则读取（优先客户端维护的会话展示名，没有生成标题时显示首条消息并截断），不再只认 `session_index.jsonl`，未生成标题的会话不再显示成一串会话 ID；分组标题同时改用官方客户端项目名，在 Codex 里重命名项目后会话管理会同步显示新名称。
- **修复在会话管理把会话移到废纸篓后 Codex 侧仍然显示**：删除改为调用官方 Codex 的会话删除流程，会话会同时从官方会话列表、状态库与本地会话目录移除，无需重启客户端即可消失；官方删除不可用时会自动回退到原有文件方式，并在结果提示里说明需要重启 Codex 才会同步。
- **修复 Windows 关闭到托盘后后台额度刷新停止**：只要启用了任意平台的自动刷新，关闭到托盘现在会隐藏主窗口而不是销毁 WebView，现有刷新调度器可以继续运行；当所有自动刷新都禁用时，仍保持原来的销毁 WebView 以省内存行为。
- **修复严格 Responses 上游因历史工具调用缺少 `call_id` 而拒绝请求**：Codex 请求在转发前会为缺失 `call_id` 的 `function_call` / `custom_tool_call` 补齐 ID，并让对应输出使用同一个 ID；已有 ID 不会被改写。该修复覆盖本地 API 网关与 provider gateway 两条链路。
- **修复开启模型目录同步后 HTTP-only 自定义 Responses 渠道失效**：缺失 `wireApi` 时现在会按 Responses 处理，关闭 WebSocket 的自定义渠道即使开启模型目录同步也会保留独立的 HTTP-only provider，确保 `supports_websockets = false` 生效，Codex 不再尝试 `wss://.../responses`。
- **修复 Codex 会话亲和在账号额度耗尽后不故障转移**：选择器包装层现在会把执行结果转发给会话亲和选择器，绑定账号失败后会解绑，下一次请求可切换到其他可用账号。调度选项里的会话亲和开关在服务运行时也可以取消勾选，仅在实际保存调度选项时禁用。
- **修复 Windows 上 Store 版 Codex 实际已启动却提示启动失败**：当系统入口已经拉起 Codex、但未能匹配到新进程时，旧逻辑会回退直接启动受保护的 `WindowsApps` 可执行文件并返回 `ACCESS_DENIED (os error 5)`。启动器现在会依次尝试 `powershell.exe`、Windows PowerShell 绝对路径和 `pwsh.exe`；确认 Codex 已在运行时按成功处理；不再直接启动 `WindowsApps` 路径，并给出可操作提示，避免误导性的启动失败。
- **修复窗口高度受限时弹框遮挡内容或操作按钮**：弹框限制高度后，账号选择器的同优先级样式可能把正文滚动覆盖回去，同时正文区块仍可能被压到零高度。现在 API 服务与分组账号选择弹框的正文区块固定按内容高度排列并独立滚动，标题栏与底部操作栏始终保留在视口内，总量统计、额度池、服务配置以及「取消」「保存集合」「添加账号」等操作都可正常访问；鹈鹕测智结果详情弹框也会固定保留关闭操作，仅让较长的结果正文滚动。
- **修复中文等非 ASCII 项目路径的信任记录被删除**：Codex `config.toml` 里的 `[projects.'E:\中文项目\店铺管理']` 本身是合法 TOML，但配置净化逻辑会把所有非 ASCII 头部判定为不安全并整段删除（`config.toml.bak` 也会被一并清理），导致这些项目每次启动都要重新信任。现在只有缺少 `]` 或无法按 TOML 表解析的头部才会被移除，合法的 Unicode 路径与 `\uXXXX` 转义写法都会原样保留。
- **修复在 API 账号与 ChatGPT 登录账号之间切号后官方客户端提示「继续登录」**：官方 `config.toml` 里的 `forced_login_method` 是限制登录方式的开关，手工设置过该键的用户切到另一种账号时，官方客户端会把已经写好的有效凭据判定为未登录，只能手动改回该键才能使用。现在切号写入登录信息时会按当前账号类型同步该键（API Key 账号写 `api`，OAuth 账号写 `chatgpt`），仅在该键与本次凭据冲突时改写；用户从未设置过该键时保持原样，仍由官方客户端按 `auth.json` 自动识别登录方式。([#2209](https://github.com/jlcodes99/cockpit-tools/issues/2209))
- **修复切到 DeepSeek 后 `preferred_auth_method` 残留**：该键现在与其他 DeepSeek 临时改动一起记录，切走时还原用户原值（原本没有该键则删除），避免切回官方 ChatGPT 账号后仍保留 DeepSeek 的登录方式设置。([#1961](https://github.com/jlcodes99/cockpit-tools/issues/1961))
- **修复 Windows 上 Store 版 Claude Desktop 切号时因登录态文件被占用而备份失败**：备份前改为用登录态文件本身确认 Claude 已经退出——按与备份完全相同的复制路径探测 `Network\Cookies`、LevelDB `LOCK` 等 Chromium 独占文件；仍被占用时按 Store / MSIX 包路径结束还持有这些文件的 `claude.exe`（含 network service 等 Electron 子进程，排除 Claude Code CLI）后复检。若文件依旧被占用，会返回「请完全退出 Claude Desktop 后重试」的可读提示，而不是抛出 `os error 32` 并中止整次切号。([#2161](https://github.com/jlcodes99/cockpit-tools/issues/2161))

## [1.3.51] - 2026-09-13

### 新增

- **启动预览新增 OAuth 绑定行**：API Key 账号的启动预览里会多出一行「OAuth 绑定」，位于「强制刷新 Token」一行上方、风格与其他行一致，可直接绑定或更换 OAuth 账号，绑定账号需要重新授权时同一行显示「授权异常」并提供「重新授权」。说明文案明确绑定后启动与普通账号没有任何差异，可使用 OAuth 的全部能力（远端压缩，浏览器操作，各类插件等），对话仍由当前 API Key 供应商处理。模型供应商的启动预览同样可用，并与账号总览共用同一个绑定弹框。

### 修复

- **DeepSeek 模型元数据与官方声明完全对齐**：直连与桌面注入模式下，客户端此前会把部分 GPT 模型的能力当成 DeepSeek 的能力显示（例如并不存在的极速档位与套餐限制），多 agent 能力、客户端最低版本等也与官方声明不一致。现在实例里的 DeepSeek 模型直接使用官方 `models.json` 的完整条目。
- **切到 DeepSeek 时禁用客户端内置联网搜索并清理冲突配置**：此前切换到 DeepSeek 后，客户端仍可能发出上游不支持的联网搜索请求，config.toml 里遗留的思考档位、压缩提示词、服务等级等设置也会被一起发给上游并可能报错。现在切号时按官方要求禁用内置联网搜索并临时移除这些冲突项，切走时按原值精确还原。
- **修复跨供应商会话切到官方账号后请求被拒**：同一会话在 DeepSeek 与官方 GPT 账号之间来回切换时，历史里第三方产生的推理项会让官方后端报 `input[i].content` 校验失败（`array_above_max_length`），普通请求和自动压缩都无法继续。网关在转发给官方账号前会清空这类字段，并丢弃只带第三方思考文本、没有可复用推理状态的推理项。
- **修复从 DeepSeek 网关切到普通账号后旧会话报错**：第三方用过的会话会在历史里留下带可见思考文本的 reasoning 项，而官方直连账号要求这类项必须为空，切换后整段请求（普通回合与自动压缩）都会被拒。现在切号与启动前会自动清理这类历史项，写入前先生成备份，且只作用于直连官方的普通账号（走网关的账号仍由请求级清洗处理）。

## [1.3.50] - 2026-09-13

### 新增

- **DeepSeek 支持绑定 GPT 账号进行生图**：在启动预览里开启后选择 GPT 账号，Codex 内置生图工具发出的图片需求会交给所选账号完成，对话仍由 DeepSeek 处理。
- **模型供应商新增 Codex 启动预览**：模型供应商的「启动」改为打开与账号总览一致的启动预览（账号、供应商、模型与用量、上下文管理等），确认后绑定实例并启动；DeepSeek 可在其中选择启动方式（网关列出 / CDP 注入 / 直连官方）。
- **上下文管理统一到启动预览**：添加账号、编辑 API Key 与模型供应商编辑弹框不再提供逐模型上下文，改为在启动预览里按实例设置。
- **DeepSeek 自动压缩兜底**：切到 DeepSeek 时写入本地兜底压缩配置，切走时按原值还原，其他账号不受影响。
- **赞助商线路变更自动跟随**：赞助商 Base URL 变化后自动替换已保存的供应商与账号地址（APIKEY.FUN 已切换到 apikey.fan）。
- **Codex API 服务支持账号并发数**：可限制同一账号同时运行的会话数，账号占满时优先切换空闲账号，等待超时返回可读原因。

### 变更

- **弹框尺寸与高度更稳定**：弹框尺寸不再受 CSS 打包顺序影响，高度超出视口时由内容区滚动，标题与操作按钮不会被裁掉。
- **鹈鹕测智请求与本地 API 服务对齐**：请求特征与 API 服务保持一致，降低被上游风控的概率。

### 修复

- **修复实例网关生图请求的模型改写**：经 ChatGPT 账号执行的生图请求不再被改写成供应商模型名而被上游拒绝。

## [1.3.49] - 2026-09-12

### 变更

- **DeepSeek 模型列表支持自定义并逐条控制识图**：默认模型更新为官方最新的 `deepseek-flash`（DeepSeek V4.1 Flash）与 `deepseek-v4-pro`（旧模型名继续兼容），模型列表改由账号数据决定，可自行新增或删除上游模型，并为每个模型单独开关图片输入（官方 Flash 默认支持识图，自定义模型默认关闭）。模型列表、识图能力和思考档位会同步到本地网关列出与 CDP 注入的模型列表。
- **DeepSeek 模型供应商按协议收敛**：Responses 下只保留模型目录与逐模型识图开关，供应商级图片开关、图片模型列表与图片兜底模型不再展示；模型目录里的上下文改为预设选择（跟随官方 / 516K / 1M / 自定义），与 Codex 的上下文设置保持一致。
- **并排对比鹈鹕测试结果**：开始测试后打开紧凑的独立结果弹框，每个邮箱对应一列画布；进度、失败提示和重试均在对应格子内操作，失败格子提供紧凑的错误、重试和原始回复操作，成功格子直接打开 HTML 预览，详情弹框仍支持在浏览器中打开。结果区移除测试参数说明和账号标签操作。
- **鹈鹕结果可在浏览器打开**：新增一次性本地地址（随机端口、随机路径、15 分钟自动过期，最多同时两个）承载结果页，页面注入 CSP 与沙箱锁定脚本，禁用联网、WebRTC 与弹窗类接口；清空测试数据时同步关闭。
- **保留 OpenCode Go 会话标识**：供应商网关请求会转发已有的 `x-opencode-session`，或根据客户端会话标识生成；缺少会话信息时使用不透明兜底标识。

### 修复

- **修复 DeepSeek 思考强度被重置**：切换账号或启动实例时不再把 `model_reasoning_effort` 重置为 `high`，Codex 里已选的 `low` / `high` / `max` 保持不变。
- **收敛 CDP 注入的改动范围**：模型列表识别收紧为真正的模型描述符，不再改动队列、线程等通用数组；默认模型改为只在用户显式切换模型时回写，减少任务运行中的后端写入。同时修复注入脚本因引用已删除常量而在每次执行末尾报错、导致 CDP 下切换模型状态无法回传的问题。

## [1.3.48] - 2026-09-11

### 变更

- **完善跨平台回归验证与发布质量门禁**：PR 验证现在统一运行 TypeScript、release script、Go sidecar 和核心 Rust 回归测试，并在 Windows、Ubuntu x86_64 / ARM64、macOS Intel / Apple Silicon / Universal 构建前执行对应检查。
- **改进安全报告与代码安全扫描**：补充真实可执行的漏洞报告指引，明确敏感凭据脱敏要求，并将 Go sidecar 纳入 CodeQL 分析。
- **同步发布文档与实际流程**：补充多平台安装包、Tauri updater signing、target manifests、legacy `latest.json`、`SHA256SUMS.txt` 和 Homebrew Cask 的当前说明。
- **优化发布状态管理**：发布流程在所有平台产物和校验文件准备完成前保持 draft，避免失败时公开不完整的 latest 版本。
- **统一 Codex API 供应商配置**：API Key 账号现以已保存的模型供应商为端点、密钥、模型目录、协议和 Responses WebSocket 配置的唯一来源；编辑 API Key 时会展示供应商的协议与 WebSocket 状态，供应商配置仍在模型供应商弹框中统一维护。“添加 Codex 账号”和“编辑 API Key”弹框宽度已与模型供应商弹框对齐。
- **生产环境统一使用内置 Sidecar 作为 Codex API 网关**：移除已退役的进程内 legacy 网关及其生产环境中的拒绝字段重试逻辑，保留测试所需的共享传输辅助代码；API 服务请求统一使用单一的路由、账号选择、额度处理和上游错误响应链路。
- **改进 Codex API 传输与故障切换**：Responses 流保留官方嵌套错误详情与序号，正确处理被拆分的 CRLF，并保留 WebSocket 预热后续请求和具名工具输出；容量不足与 `model_not_found` 可正确切换账号，永久拒绝的 OAuth 凭据停止重试，请求规范会话可用于填充自定义请求头，Codex 工具 Schema 会移除不支持的 Unicode 正则，并支持 `gpt-image-2.5` 变体。Cockpit 专属的 API Key 范围控制、实例网关、Responses Lite、Agent Identity 以及现有 `gpt-5.5`／`gpt-image-2.5` 生图默认值保持不变。
- **移除旧版 Codex 指纹与客户端策略控制**：移除本地设备／会话／完整指纹改写、“仅官方客户端”限制、“允许第三方客户端”例外、对应账号设置和 Sidecar 元数据下发；历史字段仍可读取，用于备份与导入兼容。API Key 鉴权、账号范围控制、账号凭据、Agent Identity 兼容、导入导出和实例专属网关保持可用。
- **收敛 API 服务日志与超时设置**：移除已经不存在的新旧网关标签和筛选项，剩余超时配置统一说明为流式超时。
- **保持启动期间的平台布局持久化非阻塞**：界面偏好改为后台加载，保存请求串行执行，使用版本号防止旧窗口覆盖较新布局；读写失败会在当前布局弹框中显示并提供重试，启动迁移不再产生误导性的额外写入。

### 修复

- **修复 Grok CLI 账号索引恢复和列表读取导致账号消失**：索引缺失、为空或损坏时可从加密账号详情恢复，不会删除账号、覆盖更新数据或静默丢弃无法读取的凭据；恢复在 UI 线程之外执行，具备单飞保护和超时限制，失败后保留原数据并允许重试。
- **修复更新后自定义平台顺序丢失**：将已有布局迁入持久文件，协调较新的已保存布局并保留启动期间的新调整；偏好在后台加载，不阻塞首屏。

## [1.3.47] - 2026-09-09

### 新增

- **支持配置 API 服务生图模型**：可在服务面板设置，或通过启动预览中“强制刷新 Token”上方的入口打开独立设置弹框，选择 `gpt-image-2.5`、`gpt-image-2`，或输入自定义生图模型；新建与已有配置默认使用 `gpt-image-2.5`，保存后应用于生图和图片编辑请求。
- **支持 Codex 账号鹈鹕测智**：可向所选账号并行发送统一且可编辑的提示词，查看生成结果和 HTML 预览，重试失败账号、管理账号标签，并自动或手动清理测试记录与生成文件。

## [1.3.46] - 2026-09-09

### 变更

- **默认使用 `gpt-5.5` 转发生图请求**：由于官方 ChatGPT 账号通道已不再稳定支持 `gpt-5.4-mini` 作为这条生图链路的基础模型，原先转换后的请求可能因基础模型不兼容被上游拒绝；本地 API 服务现改用 `gpt-5.5` 作为 Responses 基础模型，同时保留 `gpt-image-2` 作为生图工具模型。
- **提升 Codex 协议兼容性**：清理上游不接受的 JSON Schema 方言元字段，按 Codex 规则清洗工具名称，在唯一匹配时恢复工具命名空间，保留 `service_tier` 和缓存写入 token 用量，函数工具未提供 `strict` 时明确传递 `false`，并将提示可重试的 server error 纳入 Codex 账号故障切换。
- **增强 Codex 故障与协作处理**：简化大型常量工具 Schema 联合结构，识别静默的零 token `response.incomplete` 终止，将配额故障限定到受影响的 credential，并在多 Agent 优化后恢复带点号的 collaboration 工具名称。

## [1.3.45] - 2026-09-08

### 修复

- **修复 DCP 注入额度与 Cockpit 账号池状态不一致**：额度池快照现在携带账号套餐信息；账号文件短暂刷新或读取失败时保留上一份有效额度，只有确认账号池确实为空时才显示 `0/0`，避免额度区域在正常数据和“暂无额度统计”之间闪烁。
- **修复 Windows 刷新 Codex 额度时的栈溢出闪退**：降低额度刷新对主线程栈的占用，避免手动或自动刷新额度时主程序意外退出；保留历史额度和原有刷新后处理行为。
- **仅在“统计与日志”页签显示用量统计区域**：服务总览、客户端 Key、账号池和模型与能力页签不再重复显示统计范围、指标卡和趋势图。
- **修复账号异常弹框恢复成功后看似没有反应**：恢复结果会直接显示在当前弹框内；全部恢复成功后会清除旧 Sidecar 遗留的聚合账号池异常，单账号恢复仍保留其他账号的异常状态。

### 变更

- **Codex 额度刷新优先响应手动操作并限制资源占用**：手动与后台刷新各有独立通道，各最多执行 1 个账号、排队 16 个账号，同一账号的重复请求共享一次刷新；手动刷新会将本轮尚未开始的后台任务延后至下一轮，不因插队中断已开始的请求。排队和执行分别设置 2 分钟超时，任务结束后释放任务资源及等待者，并提供本地化的繁忙、超时和异常提示。
- **仅为已开启混合路由的实例运行后台监控**：启用混合路由后启动监控，关闭后停止对应后台检查和自动恢复，不影响其他实例及独立的 API 服务。关闭路由不打断正在运行的 Codex 会话，配置变更在下次通过 Cockpit 启动时生效。
- **恢复 API 服务进程监控和受保护的自动恢复**：服务启用时检测 Sidecar 意外退出，并在原有限制内尝试恢复；清理端口前校验 Sidecar 命令行和父进程归属，保留手动重启、请求重试和账号池故障切换。
- **恢复退出时的混合路由配置清理**：退出 Cockpit 时恢复未运行的历史受管实例配置，保留仍由运行中 Codex 会话使用的配置；未使用混合路由的普通实例不参与对应的进程检查。

## [1.3.44] - 2026-09-08

### 变更

- **针对 Windows 闪退反馈恢复 API 服务既有行为**：针对 `1.3.43` 中运行 API 服务时主程序退出的反馈，将 Sidecar 退出处理和端口清理恢复为 `1.3.42` 的行为。
- **恢复 1.3.42 的 Codex API 服务进程状态逻辑**：移除每秒 Sidecar 退出监控，以及进程异常退出或读取状态时触发的自动拉起；Sidecar 意外退出后会在读取状态时显示异常，手动重启、原有请求重试与账号池故障切换仍然可用。
- **恢复 1.3.42 的 API 服务端口清理逻辑**：移除 Sidecar 命令行与父进程归属检查；启动时按原逻辑处理检测到的旧服务，现有“清理端口”操作会结束占用配置端口的进程，并在服务已启用时重新启动，保留原有换端口兜底与确认文案。

### 新增

- **分离 Codex 上下文设置与模型管理**：普通账号默认跟随官方模型目录，只有用户明确开启并确认“模型管理”后才使用 Cockpit 配置目录；开启后可添加、删除、排序和调整模型，但不会自动跟随官方目录更新，并可一键恢复当前版本的 Cockpit 默认模型清单、顺序、推理强度和默认模型，确认“应用配置”后才会落盘。模型管理不再设置单模型上下文或压缩阈值，历史覆盖会自动清理；独立的紧凑“上下文管理”支持跟随官方、`516K / 460K`、`1M / 900K` 与自定义方案，统一写入当前 Codex 实例的官方顶层配置并对该实例所有账号生效，切号时保持不变，恢复“跟随官方”时会移除对应配置。
- **Codex 可见模型支持自定义排序**：模型列表可通过拖拽调整顺序，新模型会插入到相同来源的模型之后；下次通过 Cockpit 启动 Codex 后，下拉模型顺序与保存的列表一致。
- **保留 Business 账号的 Team 历史额度**（[#2293](https://github.com/jlcodes99/cockpit-tools/pull/2293)）：账号切换为按量计费 Business 模式后，可继续查看移除席位前保存的 Team 额度和预计重置时间；历史数据按用户与工作区隔离，并明确标记为本地快照而非当前可用额度。

### 修复

- **兼容 Homebrew 6 的 Cask 安装流程**（[#2279](https://github.com/jlcodes99/cockpit-tools/pull/2279)）：移除已废弃的 URL 验证参数，并将安装后隔离属性清理迁移到 `postflight_steps`，保持原有安装行为不变且不再显示废弃警告。
- **修复 WebSocket 长连接的分次用量统计**（[#2292](https://github.com/jlcodes99/cockpit-tools/pull/2292)）：同一 Responses WebSocket 连接中的每次执行会分别记录 Token 用量并去重，保留实际账号归属；握手失败和 Token 限制请求仍进入原有诊断记录。
- **修复 Antigravity GCP ToS 账号切换资格与状态丢失**（[#2286](https://github.com/jlcodes99/cockpit-tools/pull/2286)）：切号和实例启动前会补齐 GCP ToS 与项目元数据，正确写入 OAuth 信息并保留 IDE 已有的模型、功能和历史状态缓存；账号页可识别 GCP ToS 账号，已存在的 Antigravity 与 Antigravity IDE 数据目录会同步接收切号凭据。
- **修复 Codex API 服务账号恢复后仍不可用或界面疑似卡住**：账号恢复不再等待持久化写入，会忽略恢复前已开始请求产生的过期失败状态，按账号显示恢复进度，并在超时后明确提示而不会让弹框持续忙碌；账号与 API Key 保持不变，正常停止 Sidecar 时在系统支持的情况下优先优雅退出。
- **修复第三方 API 路由无法关闭**：关闭路由后会保存明确的禁用状态并保留渠道配置，重新打开设置或更换绑定账号时不会再次自动开启；运行中的实例会在下次通过 Cockpit 启动时应用变更，当前会话保持可用。
- **修复混合路由下即时语音不可用**：语音通话建立与实时控制连接会使用同一本地网关和账号；退出 Cockpit 时不再提前恢复仍在运行的 Codex 实例，避免当前会话后续请求出现 `401`。
- **修复第三方 GPT 模型缺少 Fast 和 Ultra 档位**：带渠道前缀的已知 GPT 模型会保留对应的推理强度、速度档位和上下文能力，同时继续按用户保存的模型顺序展示。
- **修复模型路由配置的草稿与提示状态**：刷新账号不会覆盖尚未保存的渠道配置，未选择模型的渠道可以正常保存，切号预览中的保存成功提示也会正常显示。

感谢 [@we1jia](https://github.com/we1jia)（[#2259](https://github.com/jlcodes99/cockpit-tools/pull/2259)）的贡献。

## [1.3.42] - 2026-09-07

### 修复

- **恢复 Codex API 服务首输出前的容量错误重试**：HTTP 与 WebSocket 请求暂存初始握手事件，在现有重试预算内重试临时模型容量错误；开始输出后的失败直接报告，不重放已生成内容。
- **区分容量错误与账号额度耗尽**：临时容量错误不再让正常账号进入冷却，并返回可重试的服务端错误；额度、认证和策略错误保持原有处理。
- **统一 Codex API 服务 OAuth 身份头版本**：出站 `Version` 与 `User-Agent` 的版本保持一致，不改变 API Key 透传与实例专属 provider gateway。
- **保留仍有可用 Credits 的 Codex 账号**：常规额度窗口为 0 但 Credits 仍有余额或未限额时，账号继续参与 API 服务调度；确认常规额度耗尽且无可用 Credits 的账号才进入额度冷却。
- **扩大本地账号池恢复范围**：账号池没有可选账号时可恢复可恢复的调度和额度冷却状态，手动恢复可以清理选中账号的本地冷却状态；账号移出 API 服务后会清理其运行时调度和额度状态。
- **增强 Codex 配置文件容错**：`config.toml` 损坏时优先从有效的同目录备份恢复，无法恢复时隔离坏文件并继续使用空配置；有效 UTF-16 配置会改写为 UTF-8，避免阻断切号、启动和 Provider 配置。
- **及时释放已退出进程遗留的 Codex 刷新锁**：Token 刷新锁检测到持有进程已退出后立即回收，同时继续保护仍在运行的持有进程不被抢锁。

## [1.3.41] - 2026-09-06

### 变更

- **统一模型列表管理弹框与 Codex 模型配置弹框的尺寸**：采用相同的桌面端宽高上限，并让模型行填充弹框可用空间，完整目录可见且保持可滚动。
- **默认使用近 7 天统计范围**：API Service 与会话管理用量详情打开时默认展示最近 7 天，并保留日、周、月和自定义范围切换。
- **记住用户最后选择的统计范围**：切换为日、周、月或自定义日期后，API Service、服务设置弹框和会话用量详情下次打开会恢复对应范围；预设范围会按当前日期重新计算。
- **增加统计与日志明细刷新**：统计与日志页现在可以单独刷新当前范围的统计和请求明细，不会清除统计、重置筛选条件或改变分页位置。
- **新增 API 服务与会话管理用量走势图**：API Service 统计页面根据所选时间范围展示请求日志的按小时/按日 Token、请求数和估算费用走势；会话管理复用已有会话日志汇总，展示按日 Token 与请求数走势。
- **统一 Codex 统计与会话管理的视觉风格**：采用主指标 Hero、输入/缓存/输出指标卡片、圆角渐变走势图和会话条目布局；补齐悬浮 Tooltip、竖向指示线、节点高亮和多色指标层级，会话走势按时间正序展示，有值节点按不重叠规则显示 Token 徽标并修正边缘标签裁切，不改变原有数据来源和操作逻辑。
- **统一 Astra 官方展示名称**：受管模型目录和 API Service 统一显示为 `6 Astra`，请求模型 ID 仍保持为 `gpt-6-astra`。
- **新增官方实验性上下文管理开关（默认关闭）**：可在 Codex 设置、快捷设置和当前 Codex 配置中按需启用；关闭时移除该实验开关配置并回到官方默认行为，启用或关闭后需完全重启 Codex 生效，不影响上下文窗口、压缩阈值或 API 服务。
- **明确实验开关名称**：界面标题显示为 `开启experimental_mode = true（实验性上下文管理）`，与实际写入的官方配置项一致。

### 修复

- **修复账号异常弹框的单条恢复误清空全部账号状态**：恢复单个账号时只清理该账号的调度与池诊断状态，其他异常账号继续保留在列表中。
- **更新 Codex 客户端身份兜底并保留 API Key 透传请求头**：OAuth 兜底身份改用当前 `0.153.4` 基线；API Key 的 HTTP 与 WebSocket 请求保留下游客户端的 `User-Agent` 和 `Originator`，不再被改写成旧的 `0.146.0` 身份。
- **自动恢复被 Sidecar 调度状态阻断的账号**：API Service 现在会将 `auth_available=false` 的调度冷却识别为可恢复的账号池异常；当账号池全部不可用时会进入自动恢复流程，不再必须手动重置。
- **统一 CDP 注入额度徽标与 API Service 的有效窗口口径**：周额度耗尽时，CDP 注入的 5h 徽标现在与 API Service 一致显示为 0，不再把各账号原始值相加成超过 100% 的结果。

## [1.3.40] - 2026-09-05

### 新增

- **常驻提供 Luna Reserve 手动选项**：API Service 与 Codex 受管模型列表提供 `gpt-reserve`，不因暂时没有合格账号而隐藏；不自动切换、不设为默认，也不预设固定压缩阈值。请求保持 `gpt-reserve` ID，仅在当前 API Key 的账号范围内选择常规额度不可用、备用额度允许且服务端标记为 `luna_reserve` 的 OAuth 账号；没有合格账号则报错，不改用普通账号或其他模型。用户显式配置的模型访问限制仍生效，关闭可见模型受管后仍由官方控制模型可见性。

### 变更

- **恢复 Codex OAuth 凭据过期后的单次重试**：Codex Alpha Search 收到上游 `401` 后会刷新当前 Home 凭据并重试一次，与常规 Codex 请求的恢复行为保持一致。
- **账号池暂时无可用账号时自动恢复并重试一次**：当账号池存在候选账号但没有账号可被选中时，Cockpit Tools 会重置运行时调度状态并重试原请求；如果重试后仍没有可用账号，响应会明确说明已执行自动恢复。
- **确认关闭第三方 API 路由后立即保存状态**：关闭路由时会立即保存“已关闭”，但不会影响当前正在运行的会话；配置会在下次启动 Codex 时生效。
- **按 API Key 作用域隔离 Codex 会话绑定**：同一 Codex 会话在不同客户端 API Key 下不会复用另一 Key 的账号绑定，避免受限 Key 被错误路由到不属于自身范围的账号。
- **按客户端版本返回 Codex 模型能力**：模型目录会依据 `client_version` 过滤不兼容的 `max`/`ultra` 推理强度，并保留官方模型别名、上下文窗口、优先级、服务层级和可用推理强度；Astra 使用已确认的官方模型能力模板。
- **补齐 Codex API Service 的 HTTP、Responses 与 WebSocket 链路**：支持 Codex client model 路由、Responses/WebSocket 流式事件、连接保活与 Ping、上游事件和配额响应头合并、握手限额的 `Retry-After`，以及本地升级失败时的兼容回退。
- **支持 Codex 多 Agent 与分支会话**：兼容 `collab_spawn` 委派标记、orphan delegation、fork/subagent 会话层级和父子会话身份，保证协作请求能沿正确会话继续执行。
- **完善 Claude/OpenAI 协议转换**：修正工具调用与 `tool_result` 顺序、工具相邻关系、JSON Schema `required` 严格度、推理文本增量/摘要映射，并保留 Codex→Claude 的 cache-write 用量信息。
- **增强 Codex 认证、调度与配额状态一致性**：改进 OAuth 刷新和 `401` 重试、并发刷新合并、模型级冷却与配额耗尽状态、重试后错误归因、别名/子 Agent 选择和候选账号回退，避免可恢复请求被错误冷却。
- **补齐流式用量与诊断信息**：区分首个数据包与有效 TTFT，补充流式模式、WebSocket 响应观察、重试隔离的响应头和请求级诊断信息，使额度与请求失败原因更准确。
- **保持非 Codex 模型目录独立**：本次 API Service 同步仅更新 Codex 模型条目及其必要的共享底层能力，不覆盖其他供应商的模型配置。

## [1.3.39] - 2026-09-05

### 新增

- **补齐 GPT-6 Astra 的 Ultra 推理强度**：Astra 现在会在模型能力目录和 API 请求中支持 `ultra`，与官方客户端的可选强度保持一致。

## [1.3.38] - 2026-09-05

### 新增

- **支持卸载 Claude Desktop 登录组件**：Claude 账号弹框现在可以删除本地下载的 Electron 登录 runtime 和未完成登录的临时 profile，释放磁盘空间，同时保留已保存的 Claude 账号。
- **适配 6 Astra 模型**：在 API Service、账号切换、可见模型目录、唤醒预设和 Provider sidecar 中支持官方 `gpt-6-astra` 模型 ID 与 `6 Astra` 显示名称，并将它排在这些模型列表的第一位；同时补齐 105 万上下文、`max` 推理强度、Fast 档元数据和本地成本估算。仅增加可选模型，不改变默认模型。

### 变更

- **优化 Claude 登录组件缓存管理展示**：卸载区域改为独立的缓存卡片，显示实际占用空间并将说明、确认操作与按钮分层排列；空间统计在后台读取，不阻塞账号弹框打开。
- **关闭可见模型目录后恢复官方模型可见性**：保存为关闭状态时会移除当前生效的 `model_catalog_json` 覆盖和 Cockpit 受管目录状态，但保留用户自己的目录文件；之后由官方 Codex 客户端根据账号权限决定可用模型。
- **生成过验证码的 2FA 秘钥会自动保留到查询历史**：在 2FA 管理器或账号备注弹框输入有效秘钥后，只要能生成一次性验证码就立即加入近期查询，即使未保存账号备注直接关闭也可找回；查询历史不再自动淘汰超过 50 条的旧记录。

### 修复

- **修复 Claude Gateway 映射中的 1M 上下文复选框导致弹框错位的问题**：为自定义复选框建立独立的定位上下文，点击或勾选 1M 上下文后映射行和弹框内容保持稳定。（[#2229](https://github.com/jlcodes99/cockpit-tools/issues/2229)）
- **修复混合模型路由被内部 `__provider_gateway__` 标识拒绝的问题**：不再把 Provider Gateway 内部绑定标识当作用户可配置的路由命名空间或账号 ID，使合法的 OAuth 订阅绑定和 API Key 路由可以正常保存并启动。（[#2222](https://github.com/jlcodes99/cockpit-tools/issues/2222)）
- **修复 CodeBuddy 导入账号切换后的官方会话与国际版额度请求问题**：国际版 CodeBuddy 的计费请求补齐必要的 `User-Agent`，CodeBuddy、CodeBuddy CN 与 WorkBuddy 的 JSON 导入账号现在会保留 `expires_at`，避免切换到官方客户端后会话立即失效。（[#2194](https://github.com/jlcodes99/cockpit-tools/pull/2194)）
- **修复 API Key 上游的 Responses Lite 请求兼容性**：规范化 API Service 发往 API Key 上游的 Responses Lite 请求头和工具调用参数，减少多轮请求被上游拒绝的情况。（[#2169](https://github.com/jlcodes99/cockpit-tools/pull/2169)）
- **修复 Windows 工具栏按钮被拖拽层遮挡的问题**：窗口滚动后，顶部工具栏按钮仍可完整点击。（[#2187](https://github.com/jlcodes99/cockpit-tools/pull/2187)）
- **修复 Codex API Service 在上游网络传输失败时错误冷却账号的问题**：DNS 失败、断网和连接被拒绝时仍可重试，不再修改账号或模型的冷却状态。

## [1.3.36] - 2026-09-02

### 新增

- **启动时自动恢复 Codex 代理接管**：启用后，Cockpit Tools 启动时会恢复上次生效的 Codex 代理接管和可见模型配置，并可在设置中单独控制该行为。

### 修复

- **修复保存 Codex 可见模型、模型路由或复制实例时删除已有上下文配置的问题**：仅修改模型目录或路由时会保留 `config.toml` 中已有的 `model_context_window` 与 `model_auto_compact_token_limit`；原本未配置的用户仍保持默认状态，失败回滚也会恢复原值。
- **修复 Provider Gateway 清理误伤其他模型目录和默认模型的问题**：只有存在 Provider 所有权记录或明确的旧 Provider 目录时才执行清理；路由关闭、正常退出、启动失败回滚或 watchdog 回退后会重新应用已启用的实验模型目录。启用实验模型时也会先记录原 `model` 状态，关闭后精确恢复原值或“未配置”状态。

### 升级说明

- 如果受影响版本已经删除了上述两个字段，Cockpit Tools 无法判断删除前使用的是 `1M/900K`、`516K/460K` 还是自定义值，因此不会自动猜测恢复。请按原设置手动恢复 `config.toml`，或者前往「Codex 设置 → 可见模型 → 管理」，为需要的模型重新选择上下文与压缩预设或自定义值，然后重启 Codex 并新建任务验证。

## [1.3.35] - 2026-09-01

### 新增

- **Codex Desktop 支持混合模型路由**：Codex 实例可选将指定模型或 namespace 分流到已配置的第三方 API，同时让官方订阅模型继续走官方链路；启动预览现提供路由开关、供应商/模型选择和模型可见性同步。
- **支持 DeepSeek V4 Flash Vision**：新增 `deepseek-v4-flash-vision-exp` 视觉模型及图片输入元数据，Codex 可通过原生直连和 Provider gateway 链路发送 `input_image` 内容。
- **Cursor 配额失败账号筛选与批量删除**：账号列表可快速定位配额查询失败的账号，并一次性删除筛选结果。

### 变更

- **Codex API Service 异常账号弹框改为纯账号级展示**：不再单独显示池级摘要；每个不可用账号会展示对应模型、失败原因，并在可恢复时提供单账号或全部恢复操作。
- **各平台添加账号弹框尺寸统一**：桌面端统一采用 Codex 的 760px 大弹框基准，移动端继续自适应可用宽度。
- **混合路由生命周期隔离**：第三方 Provider gateway 按 Codex profile 独立管理；关闭路由或停止 profile 时会恢复 Cockpit 管理的 `config.toml` 状态，启动中断或失败也会执行相同的回退清理。
- **托盘菜单重建合并**：150ms 短窗口内的重复重建请求会合并处理，减少账号变更期间的重复磁盘读取。
- **侧边栏布局跨版本保留**：布局保存到数据目录的 `ui_preferences.json`，升级后自动恢复并兼容旧的平台条目。

### 修复

- **恢复 WorkBuddy、CodeBuddy 与 CodeBuddy CN 在新版官方客户端下的额度查询**：OAuth 与刷新请求头、WorkBuddy 接口及带版本号的登录参数、个人/企业计费请求体、响应解析、无限额度和 WorkBuddy 共享登录文件布局均与最新版官方行为对齐；刷新失败时保留原额度快照。
- **修复 Qoder OAuth 授权完成后弹框停留且账号未显示的问题**：授权成功现在会确认新账号已写入并出现在列表后自动关闭弹框；列表读取异常或账号不可见时保留弹框并提示失败，避免显示假成功。
- **修复 Qoder macOS 切号仍复用旧内存会话的问题**：现在可以识别并关闭当前版本的 `Qoder IDE.app` 主进程，再注入凭据并重新启动默认实例。
- **修复 Codex API Service 激活忽略所选实例的问题**：从非默认实例激活时，现在会准备并启动所选 profile，不再固定修改和启动 `__default__`。
- **对齐 ZCode 3.10.2 客户端的额度查询**：请求补齐官方来源元数据与设备标识，避免服务端将请求判定为 `parameter error`；支持数字字符串形式的余额与重置时间，官方成功但暂无套餐时保留套餐标签并清除旧失败状态。
- **对齐 Devin/Windsurf 官方额度请求元数据**：额度查询会从已安装客户端动态读取产品版本与 Language Server 版本，避免旧的 `1.0.0` 占位版本被服务端拒绝。
- **对齐 Claude 官方客户端的新额度响应**：账号管理现在支持解析最新版 Claude Desktop 返回的 `limits[]` 额度封装，覆盖会话、周额度、Sonnet 专属额度和额外用量。
- **修复 Codex API Service 高流量统计反复复制无界内存事件历史的问题**：历史日志改为从 SQLite 流式聚合，运行时只保留最近 100 条事件，统计落盘也不再重复复制事件列表。
- **过期 Codex 订阅按有效套餐归类**：已过期的 Plus/Pro 账号会显示并分组为 `FREE`，本地 API Service 的免费账号限制也使用有效套餐判断。

感谢 [@enenH](https://github.com/enenH)（[#2159](https://github.com/jlcodes99/cockpit-tools/issues/2159)）、[@we1jia](https://github.com/we1jia)（[#2155](https://github.com/jlcodes99/cockpit-tools/pull/2155)）、[@HUF457](https://github.com/HUF457)（[#2110](https://github.com/jlcodes99/cockpit-tools/pull/2110)）、[@yifayun](https://github.com/yifayun)（[#2089](https://github.com/jlcodes99/cockpit-tools/pull/2089)）、[@Jonesxq](https://github.com/Jonesxq)（[#1986](https://github.com/jlcodes99/cockpit-tools/pull/1986)）和 [@TakaSoap](https://github.com/TakaSoap)（[#2056](https://github.com/jlcodes99/cockpit-tools/pull/2056)）的贡献。

## [1.3.34] - 2026-08-28

### 新增

- **Codex OAuth Token 支持手动刷新**：可在账号总览刷新账号凭据，并在独立弹框中查看结果、失败原因、重试或重新授权操作。
- **账号池异常诊断**：请求没有可用账号时，账号池弹框会说明选路结果并提供恢复操作。
- **按账号设置生图策略**：API Service 账号池可单独启用或禁用账号的生图能力，不影响文本请求。

### 变更

- **Codex 认证流程统一**：账号总览、默认实例、多开实例、API Service 和 API Key OAuth 绑定现在共用凭据准备、刷新、重新授权、进度和结果处理流程。
- **客户端授权状态改为提示信息**：检测到客户端跳转登录页时不再阻止切号或 API Service 使用；服务端明确撤销仍是最高优先级状态。
- **OAuth 授权与官方桌面入口保持一致**，无本地 Codex 客户端时也可使用；浏览器授权等待时间延长至 10 分钟，客户端版本默认值支持远端管理、本地缓存和设置覆盖。
- **网关按 profile 隔离并优化额度刷新**：API Service 与多开实例使用独立网关，批量刷新减少重复进程探测和请求争用。
- **启动操作可恢复**：启动弹框支持取消、重试、重新授权，以及跳过可跳过的非阻断失败。
- **订阅信息统一标记为“订阅有效期”**，与 Token 有效期明确区分。

### 修复

- **修复重新授权、切号、额度刷新或 profile 同步后恢复旧 OAuth 凭据的问题**，避免账号回退到旧 Token。
- **修复客户端登录页观测导致账号卡片状态过期或更新延迟的问题**：账号总览会及时更新客户端状态，并与 API 授权异常分开显示。
- **修复调度失败后账号池异常被隐藏的问题**：无可用账号时保留池级诊断，并在账号池弹框中显示本地化恢复信息。
- **修复 API 401 仍显示 API Service 可用的问题**：账号状态现在反映真实的上游拒绝结果。
- **修复取消切号后账号卡片仍处于 loading 状态的问题**。
- **修复纯文本请求因上游不支持生图而失败的问题，并修正部分控件显示浏览器原生灰色按钮样式的问题**。

## [1.3.33] - 2026-08-27

### 变更

- **账号总览与多开实例现已使用一致的 Codex 客户端启动体验**：账号总览中的“切号并启动”、默认实例和多开实例复用同一套启动进度与认证结果展示，统一显示 `access_token`、`id_token` 的有效期、刷新状态和重新授权结果；授权或启动失败时可在同一弹框内重试，并在重新授权成功后继续原启动操作。

## [1.3.32] - 2026-08-26

### 变更

- **Codex OAuth 账号不再受跨实例占用限制**：同一账号可用于默认实例、多开实例、API Key 绑定和 API Service，不再仅因已被其他实例使用而阻止启动或绑定。
- **默认 Codex 实例的切换更加安全**：开发版与正式版同时操作默认实例时会直接提示冲突，避免刚完成的切换被另一环境改回；API Service 接管默认实例前会先结束仍占用该实例的官方客户端。
- **Codex 启动预览显示 OAuth Token 到期时间**：标准 OAuth 账号会同时显示 `access_token` 与 `id_token` 的本地到期时间和相对剩余时间，并标识临期或已过期状态。
- **后台自动刷新额度改为依次处理账号**：手动批量刷新仍保持并发速度，后台刷新采用更平稳的请求节奏，减少短时间限流和连接争用。
- **Codex 实验模型的上下文预设改用紧凑标签**：预设值与压缩阈值以更简洁的格式显示，减少模型编辑弹框中的内容拥挤。

### 修复

- **修复旧的 Codex OAuth 凭据覆盖较新 Token 的问题**：切号、重新授权、实例启动和本机凭据同步会优先保留更新的有效凭据，避免账号恢复旧 Token 后再次出现远端撤销或登录失效。
- **修复 Codex 客户端使用过期 `id_token` 启动后跳转登录页的问题**：默认实例、多开实例和 API Key 绑定 OAuth 会在启动前自动刷新已过期或临期的 `id_token`；无法取得有效 Token 时会进入通用重新授权流程，多开实例可直接显示授权弹框，并在授权成功后继续启动原实例。
- **修复 Codex API Key 与 API Service 绑定 OAuth 后授权状态不一致的问题**：绑定账号会显示授权异常并提供重新授权入口，重新授权后的凭据会同步用于 API Service；`access_token` 仍可用时账号仍可继续提供 API Service，不会被计入失败账号。
- **修复 OAuth 重新授权后账号页面仍显示旧状态的问题**：授权完成后账号列表、当前账号和 API Service 绑定状态会立即更新，不再被稍后返回的旧数据恢复成授权前的状态。
- **修复 Codex 客户端启动失败仍显示切号或 API Service 激活成功的问题**：启动失败会保留明确的错误结果和重试入口，不再把仅完成凭据切换误报为客户端可用。
- **修复 Codex 本机导入可能采用旧 OAuth 凭据的问题**：OAuth 账号会从官方凭据存储导入，包括 macOS Keychain；API Key、Agent Identity 和 personal access token 仍沿用原有导入方式。
- **修复 Codex API Service 文本测试在部分账号上被生图能力检查阻断的问题**：普通文本测试不再向不具备生图能力的上游声明生图工具，正式生图请求不受影响。
- **修复 Codex 批量刷新额度在 Windows 上反复探测桌面进程的问题**：同一轮刷新会复用一次运行态检测结果，减少 PowerShell 子进程和额外等待。感谢 [@popokcn](https://github.com/popokcn) 贡献（[#2106](https://github.com/jlcodes99/cockpit-tools/pull/2106)）。

## [1.3.31] - 2026-08-25

### 修复

- **修复 Codex 账号删除后重新出现、重新授权仍使用旧凭据的问题**：删除结果不再被稍后完成的旧额度或资料任务写回覆盖，后端成功返回空账号列表时会同步清理前端本地缓存；新授权凭据也不会再被旧账号快照或原运行态的 `auth.json` 覆盖。删除后重新授权同一账号会稳定保留新 Token，后续切号不再因旧凭据返回 401。
- **修复官方账号检查影响 Codex 实例启动的问题**：`accounts/check` 现在只在实际切号时调用，包括 OAuth 重新授权完成后的自动继续切号；已有实例启动保持原来的本地凭据准备逻辑，不再因该检查的 401 被误判为需要重新授权。
- **修复新版 Codex API Service 无法生图的问题**：恢复官方 `image_gen` 与托管 `image_generation` 同时出现时的冲突处理，并覆盖顶层工具、嵌套 `additional_tools`、历史 `response` 和 `tool_choice`；HTTP、流式请求与 Responses WebSocket 现在都能正确选择生图能力，不再因重复发送两套工具而被上游拒绝。
- **修复 API Service 实验模型目录导致生图模型被提前拦截的问题**：当选定账号存在可用的 OAuth 生图能力时，即使实验模型目录未列出 `gpt-image-2`，网关也会恢复其可见性并继续执行账号路由；账号能力不足或显式模型过滤时仍会按原规则隐藏。
- **修复 Codex Responses Lite 与 WebSocket 的非生图工具兼容问题**：恢复 Lite 模型目录判定及 `function`、`custom`、客户端 `tool_search`、namespace 和 `allowed_tools` 的递归过滤，移除不受支持的 `web_search`、服务端 `tool_search`、空工具选择和无效 input namespace；HTTP 与 WebSocket 请求保持一致，协作工具和其他受支持工具不再因代理重构出现异常。
- **修复 Gemini CLI 来源的 Payload 规则无法匹配的问题**：重新将 `gemini-cli` 来源协议归一为 `gemini`，已有按 Gemini 来源配置的默认、覆盖和过滤规则会继续正常生效。
- **修复 Cursor 悬浮卡不显示 API Usage 的问题**：悬浮卡现在会完整显示 Cursor 的 Total Usage、Auto + Composer 和 API Usage 三条主要配额，其他平台原有的两条展示上限保持不变。

## [1.3.30] - 2026-08-25

### 变更

- **Codex 账号切换与多开启动判定与官方客户端保持一致**：以可用的 `access_token` 和官方账号检查结果作为客户端可用性依据；仅在 access token 失效或官方检查明确返回未授权时尝试刷新，`id_token` 不再作为切号或启动门槛，避免因身份资料令牌过期而误判账号不可用。
- **账号占用提示支持直接关闭**：当 OAuth 账号已在其他实例运行时，冲突弹框提供底部“关闭”和右上角关闭按钮；关闭只退出当前提示，不会停止、定位或转移任何实例。

## [1.3.29] - 2026-08-24

### 新增

- **Codex 新增统一启动预览**：从账号总览、多开实例或 API Service 启动 OAuth 账号、API Key 与本地服务时，可先在同一弹框查看账号、额度与用量、目标实例等状态，切换实例和运行速度，并直接管理可见模型、默认模型及按模型的推理强度、上下文与压缩配置，修复会话可见性及使用常用账号操作；账号启动时可明确选择“切换”或“切换并启动”，只有确认后才会修改客户端状态。
- **Codex 历史会话支持完整 Provider 迁移与目录修复**：可全量同步 `sessions` 与 `archived_sessions` 中的 Provider 元数据，回写所有会话 SQLite 库中的 Provider、用户事件、工作区路径和本地会话目录，补齐缺失目录、移除子 Agent 误索引、规范化全局工作区状态，并提示可能无法跨 Provider 续聊的加密历史；支持预览、指定会话和多实例范围，写入前会创建可回滚备份并要求退出目标实例。
- **Codex 账号新增设备代码授权**：可随时在浏览器 OAuth 与设备授权之间切换；需要启用设备代码时可直接打开 Codex 安全设置，输入验证码后由 Cockpit 自动完成登录和账号保存，且不占用本地 `1455` 回调端口；浏览器与设备授权也会申请 Codex Connector 所需的读取和调用权限。
- **Codex API Service 新增 Live 与 Realtime API**：支持创建 WebRTC 通话、连接 Sideband 与 Realtime WebSocket、生成 Client Secret、创建 Session 与 Transcription Session、处理 Realtime Translation，以及执行 Hangup、Accept、Reject、Refer 通话控制。
- **Codex API Service 新增扩展请求与对话能力**：支持 HTTP/SSE 与 Responses WebSocket 传输、跨回合 Reasoning Replay、Multi-Agent V2 任务和扩展后的 Codex 模型目录。

### 变更

- **Codex 快速会话修复改为按官方侧边栏规则精准处理**：仅检查目标实例的官方 `state_5.sqlite` 和被引用 rollout，按当前 Provider、活动状态、预览内容、rollout 路径及根会话来源筛选，自动补齐可见会话的预览字段，避免扫描或改写归档、子 Agent 和无关历史文件。
- **Codex 会话修复中的 Provider 候选读取更快**：读取目标 Provider 仅检查实例 `config.toml` 和官方 `state_5.sqlite`，打开修复弹框时不再扫描 `sessions` 与 `archived_sessions` 下的 rollout 文件。

### 修复

- **修复正式 Release 缺少 Linux 安装包的问题**：修复 Linux 目标下 Codex 桌面端进程识别代码编译失败的问题，恢复 x86_64 与 aarch64 的 AppImage、deb 和 rpm 构建发布。
- **修复 API Key 绑定 OAuth 后单独启动 OAuth 账号可能提示授权过期的问题**：组合实例会持续识别实际 OAuth 凭据归属，并在启动前接回官方客户端轮换后的最新 Token；即使随后解绑、改绑或在正式版、开发版与多开实例之间切换，也会避免再次使用旧 `refresh_token` 导致 `refresh_token_reused`，同时保留原 API Key Provider 配置。
- **修复同一 Team/Workspace 成员之间 API Service 用量重复显示的问题**：账号窗口统计现在统一使用 Cockpit 本地账号 ID 归属，因此多个本地账号即使共享上游 `account_id`，请求数和 Token 用量也会分别统计。
- **修复异常 Codex API Key 账号显示生成的 `api-key-xxxx` 标识而不显示自定义标题的问题**：账号健康弹框现在优先显示手动设置的账号名称，仅在未设置自定义名称时回退到生成的标识。
- **修复官方 ChatGPT/Codex 客户端运行时刷新额度被 RT 保护误判为账号错误的问题**：额度查询现在只要求有效的 `access_token`，不会因 `id_token` 临期或主动保活周期轮换 `refresh_token`；官方客户端持有 RT 时仍可正常获取最新额度，确需等待新 AT 时会保留上次额度，不再显示内部 RT 所有权提示或将账号标记为配额异常。

## [1.3.28] - 2026-08-23

### 修复

- **修复 Linux/Ubuntu 官方 ChatGPT/Codex 桌面端切号失败并补齐实例管理**：支持自动识别官方 `chatgpt` 安装，默认实例和多开实例会使用与 macOS/Windows 一致的凭据检查与刷新、占用保护、桌面运行态关闭、profile 服务停止、凭据写入和重新启动事务；多开通过独立的 `CODEX_HOME` 与 Electron user-data 目录隔离，并可按实例识别和关闭，在系统提供窗口控制工具时也可定位窗口。
- **Codex CLI 模式不再误关闭官方桌面客户端**：用户明确选择 CLI 模式时，切号、启动、停止和关闭全部实例只管理对应 profile 服务与配置；macOS、Windows 和 Linux 的 App 模式继续管理各自的官方桌面客户端运行态。
- **修复 Trae Work CN / Trae Solo CN 账号被旧本地会话覆盖或错误归类**：运行中会话只在平台一致时同步 Token，并保留 OAuth 生成的平台、Host、scope、设备密钥和 ExchangeToken 上下文；非运行态旧 `storage.json` 只有确实晚于已保存凭据时才会参与同步，避免账号被错误归入 Trae CN 或丢失新版刷新能力。
- **修复 Trae Work CN 账号刷新后被错误归入 Trae CN**：OAuth 完成后的运行时快照只会在账号身份、平台和凭据新旧关系匹配时同步 Token，不再用旧 `storage.json` 覆盖 `platformId`、回调信息、设备密钥和 Exchange 上下文；不同 Trae 平台的快照会被明确拒绝，避免账号分类变化或新版认证失效。

### 新增

- **Windows 系统操作增加统一恢复弹框**：切号、实例启停、API Service Sidecar、端口清理、备份和导出遇到“拒绝访问”、`os error 5`、文件占用或程序缺失时，会在最外层弹框显示原始原因和脱敏详情，并提供重试、手动处理后继续、打开位置和复制错误；安全范围内的受支持客户端进程可通过一次性 Windows 授权继续，后台非关键探测不会打扰用户。

### 变更

- **正式发布构建改为更充分的并行流程**：macOS Universal 与各平台包同时构建，校验和与 Homebrew 收尾并行执行，并修复 Cask PR 已可合并时自动合并失败的问题，缩短后续版本的发布等待时间。

## [1.3.27] - 2026-08-23

### 修复

- **修复 Windows Codex 切号被系统权限阻断的问题**：恢复稳定的官方客户端关闭与启动方式，不再直接调用 WindowsApps 内部的 `codex.exe app-server daemon stop`，避免“拒绝访问（os error 5）”或 PowerShell 不可用导致切号失败。

## [1.3.26] - 2026-08-23

### 修复

- **修复 Windows 新版 Codex 切号失败问题**：修复启动官方 `Codex app-server daemon stop` 时，因 WindowsApps 中的 `codex.exe` 返回“拒绝访问（os error 5）”而无法继续切换账号的问题。

## [1.3.25] - 2026-08-23

### 变更

- **Codex 切号与重新授权更加可靠**：解决部分账号切换后需要重新登录、重新授权后账号状态或新登录信息未生效的问题；授权完成后可继续切号或启动原实例。
- **Codex 客户端授权与 API Service 可用性分开判断**：客户端需要重新授权但 API Token 仍可用时，账号继续提供 API Service，也不会被计为无效账号。
- **Codex 多开实例增加账号占用保护**：同一 OAuth 账号不会同时用于多个官方实例；发生占用时可定位当前实例、改选其他账号或转移账号使用权。
- **Codex API Service 端口冲突时可自动恢复**：原端口不可用时会自动更换本地端口并恢复服务，账号、API Key 和账号池设置保持不变。
- **行为备份改为有界保留**：Claude、Codex、WorkBuddy、CodeBuddy 及相关会话和配置修复备份按来源与实例保留最新一份，避免长期占用磁盘空间。

### 修复

- **修复 Codex API Service 流式对话卡住和不同对话身份互相影响的问题**：流式响应结束后会正常完成请求，不同对话保持独立会话身份。
- **修复 Codex 账号重新添加后 API Service 统计归零的问题**：统计按官方 Codex 账号 ID 归属；删除后重新授权或导入同一官方账号，原有请求数、Token 用量和账号计费会继续保留。
- **修复 Codex 默认实例识别和启停异常**：默认实例及其后台进程可以被正确识别、启动和关闭。
- **修复已关闭 WebSocket 的 Codex 实例仍反复尝试连接的问题**：API Service 会保持实例当前的 WebSocket 设置。

### 新增

- **Grok 切号可同步 OpenCode 登录信息**：可选择在切换 Grok 账号时同步 OpenCode，并自动重启 OpenCode 使新账号立即生效；第三方自定义地址账号不会覆盖现有登录。感谢 @FB208（[#2002](https://github.com/jlcodes99/cockpit-tools/pull/2002)）。
- **备份存储目录支持迁移到其他磁盘**：macOS 和 Windows 可在设置中选择新的本地备份目录；迁移完成后继续使用原有备份，并可按来源查看与清理占用空间。
- **Codex 账号支持导出为官方 `auth.json` 文件**：OAuth、API Key 和 Agent Identity 账号会按对应格式导出，多个账号会生成独立文件。
- **Codex 模型目录支持按模型配置上下文窗口与压缩阈值**：每个模型可使用默认值或自定义配置，并同步用于 Codex 客户端和 API Service。

## [1.3.24] - 2026-08-20

### 修复

- **修复最新版 Codex 切号失效问题，并跟随官方最新认证逻辑**：覆盖当前凭证前会先保存当前账号最新的官方认证状态；默认文件模式读取 `$CODEX_HOME/auth.json`，明确配置为 `keyring` / `auto` 时读取对应的 `Codex Auth` 条目。切号操作改为串行执行，重写 OAuth 认证文件时保留无关的官方或自定义字段并清除旧账号凭证，减少切回账号后需要重新登录的问题。

### 变更

- **Codex OAuth 登录与 Token 刷新改用官方凭证请求身份**：Token 交换与刷新请求会发送与官方客户端一致且相互配套的 `originator` 和 `User-Agent`。
- **Codex 切号后启动设置移到 Codex App 启动路径旁**：说明文案同步明确，开启后会在切换账号后启动或重启 Codex App。

## [1.3.23] - 2026-08-19

### 变更

- **Codex OAuth 设备指纹重新默认打开（会话），并按账号切开 API 服务身份**：未单独设置为设备 / 完整的账号按会话模式生效；1.3.22 升级时被切到关闭的账号也会回到会话。会话模式会为每个账号生成稳定的安装 / 会话 / 线程 / 回合 ID，并改写父子谱系和工作区路径、Git remote、commit，避免同机多号共用一套环境身份。启动后会把本地 API 服务里上次默认关闭写入的状态同步回来，需要时仍可手动改为关闭 / 设备 / 完整。
- **Codex Business 月度 credits 改为单行剩余展示**：有剩余时显示 `Credits：数量`，不再画进度条；剩余为 0 时不显示这一行。
- **关闭右上角推广广告**。

### 修复

- **Linux 上可正确解析并启动 Antigravity**：支持配置路径、`PATH`、安装根与 `bin/` 布局、用户本地 `~/.local/share/antigravity-ide`，并校验执行权限；Debian 包补充 `libsecret-tools`，供官方切号调用 `secret-tool`。感谢 @KirschBluteX（[#1944](https://github.com/jlcodes99/cockpit-tools/pull/1944)）。

## [1.3.22] - 2026-08-18

### 新增

- **Codex 支持可见模型目录管理**：新版会将旧版本目录一次性迁移为预设的官方可见模型列表；之后可在独立管理弹框中新增、编辑或删除模型，为每个模型选择跟随官方或自定义推理强度，并将任意可见模型设为默认模型。设置会在默认目录、多开实例和账号切换后保持一致，并尊重用户自定义的模型目录。
- **新增 Codex OAuth 客户端策略**：在 Codex 右上角设置弹框开启允许 app-server 后，可继续在策略弹框中批量或单独配置仅允许官方客户端、允许 app-server 和设备指纹模式，修改后会同步到本地 API 服务。
- **macOS 启动终端新增 Ghostty**：Claude CLI 和 Codex CLI 可直接用 Ghostty 打开。感谢 @Jonesxq（[#1948](https://github.com/jlcodes99/cockpit-tools/pull/1948)）。
- **Linux 上可启动 Codex 终端**：支持系统终端，并依次回退到 gnome-terminal、konsole。感谢 @Jonesxq（[#1950](https://github.com/jlcodes99/cockpit-tools/pull/1950)）。

### 变更

- **Codex 设置中的可见模型改为只读摘要**：主设置弹框只展示当前模型列表，点击“管理”后在独立弹框中编辑模型 ID、展示名和推理强度，避免主设置内容拥挤。
- **Codex OAuth 设备指纹本次版本对所有人默认改为关闭**：升级后已有账号也会切到关闭，需要时仍可手动改回会话 / 设备 / 完整。
- **Codex OAuth 设备指纹与客户端策略统一移至 Codex 右上角设置弹框管理**：设备指纹支持关闭、设备、会话、完整四种模式，并在后台同步到本地 API 服务，不阻塞设置页保存。
- **Codex API Service 统一使用 sidecar 网关**：移除旧网关选项及仅适用于旧网关的超时字段，已有旧网关集合会自动迁移到 sidecar 模式。
- **Codex API 服务默认估算价与公开价目对齐**：`gpt-5.6-luna` 调整为 $0.2 / $0.02 / $1.2，`gpt-5.6-terra` 调整为 $2 / $0.2 / $12（均为每百万 token 的输入 / 缓存读 / 输出）；未单独改过价格的账号会改用新单价，之后的新请求按新价估算，已有统计不会重算。
- **Codex 账号卡片上的 API 服务用量仅在账号加入账号池后显示**：未加入时不再显示请求数、token 和账号计费。
- **界面缩放最小值调整为 30%**，便于在较小窗口中完整使用设置和管理页面。
- **内置 CLIProxyAPI 源码目录改为 `sidecars/cockpit-cliproxy/third_party/CLIProxyAPI`**：原先的 `cdk/CLIProxyAPI` 已替换，本地构建 sidecar 需改用新路径。

### 修复

- **选择 MiniMax 预设时会保留识图能力**：目录里只有 `MiniMax-M3` 支持图片输入，`MiniMax-M2.7` 仍按纯文本。感谢 @octo-patch（[#1968](https://github.com/jlcodes99/cockpit-tools/pull/1968)）。
- **Codex Business 账号可显示月度 credits**：解析并展示剩余、总量和重置时间。感谢 @Jonesxq（[#1953](https://github.com/jlcodes99/cockpit-tools/pull/1953)）。
- **macOS 上 API 服务 sidecar 不再继承 Cockpit 应用身份**：避免访问局域网网关失败。感谢 @Jonesxq（[#1947](https://github.com/jlcodes99/cockpit-tools/pull/1947)）。
- **开启菜单栏额度后，关闭到托盘仍会继续刷新额度**：主窗口改为隐藏而不是拆掉 WebView。感谢 @Jonesxq（[#1952](https://github.com/jlcodes99/cockpit-tools/pull/1952)）。

## [1.3.21] - 2026-08-15

### 新增

- **Codex 支持可选的实验模型目录**：默认目录和多开实例都可添加、编辑实验模型 ID 与展示名，初始提供 `gpt-5.6-sol-wm` / `GPT-5.6 Sol WM`；自定义实验模型可用于 Codex 客户端和 Cockpit API 服务，切换不同账号类型后设置仍会保留，并尊重用户自定义的模型目录。
- **Antigravity 账号分隔行导入支持辅助邮箱与 Google refresh token**：refresh token 可用时可直接恢复账号登录，不可用或未填写时仍会保留密码、辅助邮箱和 2FA 等待授权资料；账号导出也会保留辅助邮箱。

### 变更

- **Codex 设置改为扁平布局并即时保存**：配置文件、上下文预设、自定义值、实验模型、切号联动、额度显示和自动切号都与外层设置保持同级；点击预设或开关、编辑字段后直接持久化，不再需要单独的保存或刷新按钮，连续修改也会按顺序保存。

## [1.3.20] - 2026-08-14

### 新增

- **Codex MiniMax Token Plan 和智谱 GLM Coding Plan 账号可显示额度**：可刷新并查看剩余百分比、套餐和重置时间。感谢 @Jonesxq（[#1929](https://github.com/jlcodes99/cockpit-tools/pull/1929)）。
- **Codex 模型供应商新增 OpenCode Go，OpenRouter 补上 Luna Pro 模型**：可直接选择 OpenCode Go 及其当前模型目录。感谢 @Jonesxq（[#1922](https://github.com/jlcodes99/cockpit-tools/pull/1922)）。
- **已有 Codex 模型供应商 API Key 可直接编辑**：不用删掉重建，关联账号会同步新 Key。感谢 @Jonesxq（[#1923](https://github.com/jlcodes99/cockpit-tools/pull/1923)）。

### 变更

- **考虑到 Codex Spark 等长标题，调整了账号额度布局**：标题放在进度条上方，进度条保持对齐。
- **Codex 里的 DeepSeek 改为展示真实推理档位**：`low` / `high` / `max`，不再套用 Codex 默认的 `medium` / `xhigh`。感谢 @Jonesxq（[#1931](https://github.com/jlcodes99/cockpit-tools/pull/1931)）。

### 修复

- **已关闭的引导、账号分组和自定义排序在更新后会保留**：网关引导、风险提示和侧栏提示会记到本机数据目录，旧的 localStorage 键也仍视为已关闭；账号列表未就绪时不会再清空分组成员或自定义排序。分组文件读取失败不再当成空数据，写入改为原子替换。感谢 @Jonesxq（[#1933](https://github.com/jlcodes99/cockpit-tools/pull/1933)，[#1919](https://github.com/jlcodes99/cockpit-tools/issues/1919)）。
- **CodeBuddy 国内版和 WorkBuddy 企业账号可显示真实用量**：个人资源接口为空时改走官方企业用量接口。感谢 @Yuyang-0423（[#1911](https://github.com/jlcodes99/cockpit-tools/pull/1911)）。
- **供应商用量查询支持只填根地址**：先试你填的地址，再回退到 `/v1`。感谢 @Jonesxq（[#1926](https://github.com/jlcodes99/cockpit-tools/pull/1926)）。
- **Codex 切到内置 OpenAI 时，不再覆盖用户自己选的非托管 `model_provider`**。感谢 @Jonesxq（[#1930](https://github.com/jlcodes99/cockpit-tools/pull/1930)）。
- **WorkBuddy 定时签到更稳**：保存配置后会立刻唤醒调度，启动时检查一次，活动暂时关闭会重试而不是记成今天已签。感谢 @Jonesxq（[#1932](https://github.com/jlcodes99/cockpit-tools/pull/1932)）。
- **Codex API 服务请求日志会记录推理力度**。感谢 @Jonesxq（[#1924](https://github.com/jlcodes99/cockpit-tools/pull/1924)）。

## [1.3.19] - 2026-08-14

### 变更

- **Codex 账号额度标签改为短写法且不再换行**：`5h` / `7d` / `5w`，模型专属窗口如 `Spark 7d`，Code Review 用短标签。完整名称只在悬停时显示。

## [1.3.18] - 2026-08-14

### 新增

- **Codex 第三方模型目录支持按模型设置上下文窗口**：可在添加 / 编辑 API Key 的模型列表、模型供应商编辑页，或 API 服务的模型映射表中填写。官方 / DeepSeek 目录默认保留厂商值；其他模型留空则回落到「上下文与压缩阈值」或 128000。保存后，Codex 客户端和 API 服务对外模型目录都会按该窗口上报；Codex 需重启后生效。
- **安装后首次打开和更新后启动会显示进度条**：应用加载时窗口不再长时间空白。
- **Codex 账号卡片显示本窗口从满额到现在的用量**：API 服务池里的官方账号会显示请求数、token 和账号计费（`A $`）；没有用量时也保留 `0 req`、`0`、`A $0.00`。
- **Codex 会话管理增加会话用量**：可从本机会话日志汇总真实 Token 用量，不依赖官方配额百分比，也不要求请求一定走 API 服务。

### 变更

- **Codex 官方额度改为小进度条，重置时间单独一行并与额度标签左对齐**。
- **Codex API 服务官方 OAuth 出站身份与官方客户端对齐**：默认使用配对的 `codex-tui` 身份，不再转发下游客户端 UA；会话头改为 `Session-Id`，并带上窗口与线程标识。

### 修复

- **修复安装后首次打开和更新后启动卡在白屏、像死机的问题**：启动过程现在会显示进度，首屏也不再等待远程字体。

## [1.3.17] - 2026-08-13

### 新增

- **Codex 模型供应商支持 DeepSeek 原生 Responses**：可在 Codex 中直接使用 DeepSeek Flash / Pro，默认使用官方 Responses 接口，需要时仍可切换为 Chat Completions；符合条件的账号可直接查看余额。感谢 @usertianziyang 提供部分思路（[#1839](https://github.com/jlcodes99/cockpit-tools/pull/1839)）。
- **Codex OAuth 账号支持设备指纹模式**：可按单个或批量账号选择会话 / 设备 / 完整 / 关闭，默认使用会话模式；API Key 等其他账号类型不受影响。
- **Codex API 服务客户端 Key 支持可选总量限额**：可为每个客户端 Key 设置总 token 额度，额度用尽后拒绝继续调用；未设置额度的 Key 保持不限量。感谢 @ndhao164（[#1870](https://github.com/jlcodes99/cockpit-tools/pull/1870)）。
- **WorkBuddy 支持按账号隔离的内置浏览器**：可在独立窗口打开成长中心等页面，各账号登录态互不串号。感谢 @xhrxgr（[#1896](https://github.com/jlcodes99/cockpit-tools/pull/1896)）。
- **WorkBuddy 自动签到改为后台执行**：关闭主窗口、仅保留托盘时，仍可按计划自动签到。感谢 @xdd666t（[#1772](https://github.com/jlcodes99/cockpit-tools/pull/1772)）。
- **Trae 账号支持可选自动签到**：可按账号设置签到计划，默认关闭，不影响正常使用。感谢 @xhrxgr（[#1834](https://github.com/jlcodes99/cockpit-tools/pull/1834)）。
- **Antigravity 账号支持本地信息管理**：可保存备注、2FA、密码、手机号及邮箱验证码查询地址，授权前可自动预填，导出时可选择是否包含敏感信息。
- **添加或编辑 Codex API Key 时可复用同一供应商下已有的 Key**：也可继续手动输入新 Key。
- **Codex API 服务账号可直接从账号列表移除**：无需再进入服务面板管理成员。

### 变更

- **WorkBuddy 开启切号共享会话后，会合并已有本地会话**：切换账号后对话历史不易丢失。感谢 @xhrxgr（[#1880](https://github.com/jlcodes99/cockpit-tools/pull/1880)）。
- **Antigravity 账号本地资料改为整文件加密保存**：历史账号首次读取后自动迁移，原有数据不受影响。
- **提升 Codex API 服务多轮对话与流式输出的稳定性**。

### 修复

- **修复部分 API Key 供应商无法保持 WebSocket 连接的问题**：开启 WebSocket 的供应商现在可维持稳定的实时连接。
- **修复明确关闭 WebSocket 的自定义中转仍被改回官方连接方式的问题**：自定义中转的连接设置现在会被保留。感谢 @yaobii-lab（[#1867](https://github.com/jlcodes99/cockpit-tools/pull/1867)）。
- **修复本机其他端口的本地 API 服务无法作为上游的问题**：本机任意端口的本地 API 服务现在都可正常接入。
- **修复 Sub2API 导入后完整 OAuth 账号变成仅 Access Token 的问题**：导入后完整登录态不再丢失。感谢 @Jonesxq（[#1886](https://github.com/jlcodes99/cockpit-tools/pull/1886)）。
- **修复 Codex 账号总览等处丢失自定义 API Key 名称的问题**：自定义名称现在可正常显示。感谢 @andrew05060414（[#1817](https://github.com/jlcodes99/cockpit-tools/pull/1817)）。
- **修复开启压缩后 Codex API 服务误报缺少模型的问题**：开启压缩不再触发误报。感谢 @DragonLingLuo（[#1836](https://github.com/jlcodes99/cockpit-tools/pull/1836)）。
- **修复 Multi-Agent 协作时加密消息被当成普通正文的问题**：协作消息现在可被正确处理。
- **修复多轮对话中带命名空间的工具调用在第二轮失败的问题**：工具调用现在可跨多轮连续执行。感谢 @Jonesxq（[#1887](https://github.com/jlcodes99/cockpit-tools/pull/1887)）。
- **修复思考型 Chat 供应商在多轮对话中被拒绝的问题**：思考型供应商现在可正常进行多轮对话。

## [1.3.16] - 2026-08-02

### 新增

- **Codex `at-*` 个人访问令牌账号支持设置 ChatGPT 工作区 ID**：Token / JSON 导入会识别 `account_id`、camelCase 字段以及 headers / custom headers 中的 `ChatGPT-Account-Id`；账号备注弹框可查看、复制和修改 Team / Workspace UUID，保存后同步到 API 服务 sidecar。未提供真实工作区 ID 时不再使用 Cockpit 本地账号 ID 冒充上游账号 ID。
- **Codex sub2api 导出支持 API Key 与仅 Access Token 账号**：API Key 账号使用 sub2api 原生 `apikey` credentials；仅 Access Token 账号写入真实 token 到期时间并启用到期自动暂停；OAuth 导出补齐官方 client ID、用户与组织身份、登录提供方、访问令牌及订阅到期时间，并使用默认并发数 3、优先级 50。

### 变更

- **Codex API 服务透明对齐最新 Responses 兼容策略**：官方 Codex OAuth 保留函数、自定义工具、通用工具与 MCP 调用项的 namespace，API Key、自定义上游与 Compact 请求移除不兼容 namespace；缺失、`null` 或空白 instructions 使用对应模型的官方基础指令；GPT-5.6 Sol / Terra / Luna 仅在全部路由均为官方 Codex 时使用 Responses Lite，自定义或混合供应商改用完整 Responses 以保留 `web.run` 等工具。

### 修复

- **修复过期加密推理或压缩内容导致 Codex 对话直接中断的问题**：HTTP、流式 HTTP、Compact 与下游 WebSocket 在尚未输出内容时会移除失效的 `encrypted_content`，保留可复用历史并安全重试一次；同类错误不会无限重试，大整数请求字段保持精确。
- **修复 `response.failed` 限流事件被误报为 HTTP 400 的问题**：`error.code` 或 `error.type` 包含 `rate_limit` 时映射为 HTTP 429，使 API 服务按既有限流策略重试或切换账号。
- **修复 Responses 转 Anthropic 时工具结果数组、图片和 namespace 工具丢失的问题**：文本与图片结果转换为 Anthropic content block，空数组提供明确结果；顶层与 `additional_tools` 工具合并，custom tool call、tool use/result 配对以及流式和非流式 namespace 回程保持一致。
- **修复 Responses 转 Chat Completions 时工具输出图片被丢弃的问题**：data image URL 及嵌套 `input_image` / `image_url` 会移入带调用归属的 user 多模态消息，同时保持 tool call 顺序、回复邻接关系以及无媒体输出的原始 JSON 语义。
- **修复 Codex Team / Workspace 账号可能显示个人 Free 订阅的问题**：订阅解析优先按 organization ID 匹配，再按 account ID、默认账号及付费套餐回退，避免多工作区响应选中错误记录。
- **修复 sub2api 账号回导后把 Access Token 有效期显示为订阅有效期的问题**：导入现在只从 `subscription_expires_at` / `subscription_active_until` 读取订阅时间，不再将账号或 credentials 中的通用 `expires_at` 当作 Plus / Team 订阅到期时间。
- **修复 Codex 导出转换失败时静默回退为 Cockpit Tools 格式的问题**：所选账号类型不受支持或认证信息不完整时，导出弹框现在显示明确错误并保持当前格式，不再生成内容与选择不一致的文件。
- **修复 Claude Desktop Gateway 模型映射编辑时输入框可能失焦或重置的问题**：映射行使用独立稳定标识，修改上游模型、桌面模型或 1M 支持开关时不再因 React 重建行而中断输入。
- **修复 Windows 从 `1.3.15` 更新时桌面与开始菜单快捷方式可能同时消失的问题**：更新模式保留现有快捷方式，仅针对 `1.3.15` 两个快捷方式均缺失的升级状态自动恢复；普通手动安装仍清理历史产品名快捷方式，不会恢复用户主动删除的单个快捷方式。

## [1.3.15] - 2026-07-29

### 新增

- **Grok CLI 支持第三方 API Key 接口**：添加账号时可选择 xAI 官方或 OpenAI 兼容第三方接口，并配置 Base URL、模型 ID 与 API Key；API Key 账号使用独立 `GROK_HOME`，不会覆盖官方 OAuth 登录，密钥只注入对应的 CLI 进程。
- **CodeBuddy CN 新增可选的切号共享本地会话能力**：开关默认关闭；开启后切换本机账号时会合并本地会话正文与恢复数据库，修改前创建本地备份，内容不会上传。
- **Codex 模型供应商一键测试支持先选模型再测**：可从已选供应商的模型目录中选择、手动输入模型 ID，或保持自动探测，不再固定只用优先模型测试。([#1729](https://github.com/jlcodes99/cockpit-tools/issues/1729))
- **Codex API 服务请求日志可展示思考强度与服务等级**：请求带有 `reasoning.effort` / `reasoning_effort` 或 `service_tier` 时，日志列表会显示对应值，便于核对实际调用参数。([#1690](https://github.com/jlcodes99/cockpit-tools/issues/1690))
- **Codex 可隐藏中转站额度**：在设置与 Codex 快捷设置中提供开关，可隐藏中转 / New API 类额度面板，减轻列表重叠与视觉干扰；偏好写入用户配置。([#1692](https://github.com/jlcodes99/cockpit-tools/issues/1692))
- **编辑 Codex 模型供应商时，已有 API Key 较多可搜索定位**。([#1750](https://github.com/jlcodes99/cockpit-tools/issues/1750))
- **WorkBuddy 支持可配置自动签到**：默认关闭；可按账号设置随机签到时间段与日志保留，不会在未开启时对已有账号发起签到。
- **macOS 菜单栏可显示实时额度**：默认关闭；可在设置中选择监控平台，并可选显示账号标识前缀。
- **MFA 速查支持 Google Authenticator 迁移二维码批量导入**：可扫描 `otpauth-migration://` 迁移码并批量写入本地 MFA 记录。
- **Claude 额度展示可切换「已用% / 剩余%」**：默认仍为已用百分比；开启后仅改变 UI 展示，自动切号与预警阈值仍按已用比例计算。

### 变更

- **ChatGPT Web Session 导入改为仅支持查看额度**：不再自动注册为 Agent Identity，也不再加入 Codex API 服务账号池；导入后可查看额度，但不能切号、启动官方客户端或 CLI，也不能加入 API 服务或作为 OAuth 绑定账号。
- **Codex API 服务透明对齐官方 Multi-Agent V2 请求逻辑**：仅对 Codex Desktop 与 `codex-tui` 请求生效；网关按上游模型目录更新 `spawn_agent` 描述、规范化加密 agent 消息、为非 Codex 上游协议完成转换，并在响应中恢复 collaboration namespace，不新增用户操作流程或设置项。
- **Codex API 用量统计升级为 canonical token accounting v2**：输入缓存读写、未缓存输入、普通输出与推理输出使用互斥桶统计；矛盾或无法分类的上游数据明确标记为 `inconsistent` / `unclassified`，避免缓存和推理 token 重复计数。
- **Codex API 服务账号成员支持明确设置“最高 / 正常 / 最低”三级使用优先级**：三级优先级统一作用于所有调度策略与会话亲和；最高优先使用，正常账号继续遵循所选调度规则，最低仅在更高优先级账号不可用时使用。旧版备用账号配置继续兼容并视为最低优先级。
- **Codex API 服务主页面的调度选项补齐会话亲和及过期时间设置**：可直接启用或关闭会话亲和，并配置与成员管理弹框一致的 60～86400 秒 TTL。
- **Responses 中转类 API Key 切号改为走内置 OpenAI provider + `openai_base_url`**：与官方直连投影方式对齐，避免误用 local-access provider 标识。
- **CI 构建矩阵与正式发布工作流加速**：preflight 拆分为可并行步骤，并优化缓存与矩阵调度。

### 修复

- **修复 Codex API 服务平均延迟把失败或 0ms 通讯错误也算进均值的问题**：平均延迟仅统计成功请求。([#1657](https://github.com/jlcodes99/cockpit-tools/issues/1657))
- **修复 Windows NSIS 重装/更新时桌面快捷方式重复堆积的问题**：安装前会清理 Cockpit Tools 已知的历史桌面与开始菜单快捷方式，再创建当前版本快捷方式。([#1656](https://github.com/jlcodes99/cockpit-tools/issues/1656))
- **修复 Codex 自动压缩上下文后，xAI 等严格校验的 Chat Completions 服务商返回 HTTP 400 的问题**：Responses→Chat Completions 转换在没有有效工具时会移除 `tool_choice`，避免客户端进入无限重连。([#1727](https://github.com/jlcodes99/cockpit-tools/issues/1727))
- **修复导入 ChatGPT Web Session 时因 Agent Identity runtime 注册返回 HTTP 403 导致导入失败的问题**：此类格式不再发起 runtime 注册，按仅查额账号导入。
- **修复 Windows Desktop 会话路径含 `\\?\\` 前缀时工作目录规范化异常的问题**。
- **修复自定义图标写入 localStorage 配额失败时可能撑坏布局的问题**。
- **修复 Windows CLI 快速启动在 `system` 终端下弹出裸 PowerShell 的问题**：检测到 Windows Terminal 时优先通过 `wt` 启动，未安装时保持原有回退。
- **修复 Codex API 服务页等处硬编码中文 fallback 的问题**：补齐对应 i18n 键与默认文案。
- **修复 Codex Responses 在 HTTP 与 WebSocket 切换、上游 1009 关闭或失败 tool turn 后可能丢失上下文或污染后续请求的问题**：增量请求只复用原 WebSocket 与原账号，无法安全续接时要求完整重放；1009 不再触发账号轮转，失败 turn 不再写入全局 tool cache。
- **修复第三方 Responses 上游明确拒绝 `input[N].namespace` 或 `max_output_tokens` 时请求直接失败的问题**：仅在 400 且上游明确返回 unknown/unsupported parameter 时删除被拒字段并安全重试，保留最多 6 次、请求体去重及工具项类型校验。
- **修复 Codex Responses 输入项 ID 超出 64 字符导致上游拒绝的问题**：超长 ID 按 Unicode 字符确定性缩短并避免冲突；携带加密内容的超长 reasoning 项按官方兼容规则移除。
- **修复 Codex API 服务混合套餐账号池可能将 Spark 请求路由到无权限账号的问题**：网关根据账号额度中的模型权限生成账号级排除规则，并在会话亲和及其他调度规则前过滤不支持的账号；OAuth 与限定账号范围的 API Key 池均会只把 Spark 请求发送给真正可用的账号。感谢 @kin001（[#1759](https://github.com/jlcodes99/cockpit-tools/pull/1759)）。
- **修复 Codex 切号会重置 Memories 等官方 `[features]` 设置的问题**：启动前清理现在会完整保留官方 features 表，仅继续修复 Cockpit 管理的配置格式。感谢 @we1jia（[#1734](https://github.com/jlcodes99/cockpit-tools/pull/1734)）。
- **修复 Cockpit 重启而受管 Codex 实例仍在运行时额度浮层无法恢复的问题**：启动后会在后台识别已经运行的默认实例与多开实例，恢复其真实 CDP 端口及 profile 专属注入，不阻塞主窗口显示。
- **修复 Codex profile 切回内置 OpenAI 模式后仍残留 API 服务模型目录的问题**：只清理 Cockpit 预留的目录及接管备份，保留用户自定义目录，后续切号或 API Key 模型目录同步不再复用过期模型。感谢 @kin001（[#1718](https://github.com/jlcodes99/cockpit-tools/pull/1718)）。
- **修复 New API 供应商仅返回 Token 分配或计费字段时账号不显示额度的问题**：账号页、首页与供应商页面统一兼容 `quotaLimit`、`quotaRemaining` 和 `accessUntil` 备用字段。感谢 @kin001（[#1712](https://github.com/jlcodes99/cockpit-tools/pull/1712)）。
- **修复二进制或无效 UTF-8 rollout 文件导致 Codex 启动或会话可见性修复失败的问题**：修复流程现在只处理普通 `rollout-*.jsonl` 文件，遇到不可读条目会记录诊断并跳过，不再中断启动。感谢 @kin001（[#1710](https://github.com/jlcodes99/cockpit-tools/pull/1710)）。
- **修复 xAI 图片生成与编辑请求遗漏用量统计的问题**：成功请求、上游失败、限流和请求构造失败都会写入用量事件，并记录实际请求模型。感谢 @Ac-spider（[#1629](https://github.com/jlcodes99/cockpit-tools/pull/1629)）。
- **修复 Codex 批量导入过快完成时可能一直停留在准备状态的问题**：扫描先于前端取得会话 ID 完成时，会立即恢复已持久化的最终预览，不改变导入协议或凭据格式。感谢 @HUF457（[#1716](https://github.com/jlcodes99/cockpit-tools/pull/1716)）。

## [1.3.14] - 2026-07-22

### 新增

- **支持将 Web Session 自动注册为 Agent Identity**：确认导入后会自动加入 Codex API 服务账号池，并支持跨设备导出与导入；此类账号仅限 API 服务使用，不支持普通切号、客户端或 CLI 启动及 OAuth 绑定。

### 修复

- **修复开启“同步模型目录到 Codex”的自定义 Responses API Key 无法加入 Codex API 服务的问题**：模型目录同步继续只影响单账号切号与实例专属网关，不再改变 API 服务账号池准入；Chat Completions 账号仍保持实例专属网关隔离。

## [1.3.13] - 2026-07-22

### 修复

- **修复 K12 Agent Identity 账号无法使用 Codex 官方直连唤醒的问题**：唤醒请求现在会动态生成 `AgentAssertion`；task 缺失或失效时自动注册、持久化并安全重试一次，普通 OAuth 账号的唤醒行为保持不变。

## [1.3.12] - 2026-07-22

### 修复

- **修复同一 K12 workspace 下的多个 Agent Identity 用户互相覆盖的问题**：账号现在按 ChatGPT account 与 user 的组合身份区分；同一用户重新导入仍会更新原账号并保留已有资料，旧版已保存的账号继续沿用原标识。

## [1.3.11] - 2026-07-22

### 新增

- **Codex 账号与 API 服务支持新版 Agent Identity 认证**：可导入官方 `auth.json`、JSON/JSONL 及 Sub2API 备份中的 Agent Identity 账号，兼容 Sub2API 使用的 PKCS#8 v1 Ed25519 私钥，按 ChatGPT account 区分 Team 并切换到官方 Codex；额度、主动重置、HTTP、Responses 流式、Compact、图片和 WebSocket 请求均会动态生成 `AgentAssertion`，缺少或失效的 task 会自动注册、持久化并恢复，不影响现有 OAuth、Access Token、PAT 与 API Key 账号。
- **ChatGPT 客户端中的 Codex API 服务额度浮层支持手动刷新与账号池健康信息**：账号与额度标签旁新增紧凑的刷新按钮，点击后刷新 API 服务账号池；刷新期间图标原位旋转，完成后更新账号数、5h 额度、周额度，以及可用、异常、冷却和套餐分组信息，空账号池会立即显示账号数与额度均为 0。
- **Codex CLI 启动弹框支持快速预览与启动选项**：账号页和实例页可选择最近工作目录、Terminal.app、iTerm2、PowerShell、pwsh、Windows Terminal 或 cmd，并快速生成对应命令；复制或终端执行时才准备实例运行环境，同时会跳过无法实际启动的旧版或损坏 CLI 路径，并继续选择其他可用 CLI，包括官方客户端内置 Codex。
- **CodeBuddy 与 WorkBuddy 新增“切号共享本地会话”开关**：开关默认关闭；开启后，切换本机账号时会在真实本地会话目录和数据库中合并会话与恢复状态，并在操作前创建本地备份，内容不会上传。

### 变更

- **Codex API 服务支持配置会话亲和与过期时间**：可在 60～86400 秒范围内设置会话亲和 TTL，账号池会按会话键在有效期内保持账号绑定。
- **Codex API 服务网关准备与账号刷新改为可观测的后台流程**：页面显示启动准备和账号刷新进度；OAuth 凭据刷新在网关可用后后台执行，避免启动过程被整个账号池阻塞。
- **自定义 Codex Responses 模型目录支持官方展示模型映射**：同步到 Codex 客户端时使用可识别的官方模型展示名，实际请求仍路由到配置的上游模型。

### 修复

- **修复 Windows 重启时偶发 PowerShell `0xc0000142` 弹窗的问题**：Cockpit Tools 会提前监听系统关机通知，在 Windows 结束会话前暂停后台注入并禁止再创建 PowerShell 等后台子进程；若关机被取消则恢复正常运行，同时不改变开机自启动设置。
- **修复多开实例页面重复进入或操作后闪回加载状态的问题**：实例列表现在优先显示已加载或本地缓存的数据，后台刷新完成后静默替换；仅在首次没有任何可展示数据时显示加载状态。
- **停用 Codex API 服务时会恢复受管 Codex profile 文件**：Cockpit Tools 仅移除 `config.toml` 中由 API 服务写入的字段，恢复接管前的 `auth.json`，删除注入的 profile 文件和模型缓存，同时保留用户其他设置与其他网关备份；仍绑定 API 服务的实例启动时也不会再静默重新启用已停用的服务。

---
## [1.3.10] - 2026-07-19

### 新增

- **Codex API 服务支持在 ChatGPT 客户端显示账号数量与额度**：功能默认开启，重启对应 Codex 实例后，会在输入框下方显示 API 服务账号数量、5h 额度和周额度，并随窗口与输入区布局实时调整位置。无需此功能或遇到显示异常时，可在设置中手动关闭。
- **Codex Token / JSON 输入框批量导入显示逐账号进度**：JSON 数组、Sub2API 账号数组、逐行 JSON 或 Token 会按账号依次导入，状态区与导入按钮实时显示 `1/10`、`2/10` 等真实进度；单账号对象保持原样处理，部分失败时会保留已成功导入的账号并列出失败数量与原因。

### 变更

- **Codex 账号删除改为快速实时反馈**：账号从本地持久化存储删除后立即从界面消失，API 服务账号池清理与网关同步在后台完成，不再让慢速维护工作阻塞删除操作。

### 修复

- **修复 Windows 下 Codex 批量删除后账号仍暂时显示的问题**：批量删除进度推进、暂停、完成或手动清理任务时会立即与本地账号库重新对账；删除全部账号时允许同步空列表，并将删除事件同步到悬浮卡片窗口，不再需要点击切号触发“账号已不在本地账号库中”后账号才消失。
- **修复 Codex 授权弹框“加备注”按钮丢失项目样式的问题**：Portal 弹框中的备注操作重新使用与账号页一致的胶囊按钮样式，不再显示为浏览器原生按钮。

---
## [1.3.9] - 2026-07-17

### 变更

- **Trae CN / TRAE SOLO CN 配额与套餐逻辑对齐官方 v2 与社区方案（#1281）**：CN 账号刷新优先调用 pay v2（`ide_user_pay_status` / `ide_user_ent_usage`），并补充 `user_current_entitlement_list` 兜底；识别 `CNExpress(100)`、`Pro+ Pack(5)` 等 CN 产品类型；展示速通可用次数与 Solo 权益并发，有数据但算不出剩余时显示「已同步，剩余额待确认」，不猜测免费剩余；CN 添加账号页明确仅支持完整 JSON、不鼓励裸 Token。感谢 @sqmw（[#1281](https://github.com/jlcodes99/cockpit-tools/pull/1281)）。

### 修复

- **修复 Windows 当前用户级 NSIS 更新意外申请管理员权限的问题（#1642）**：Tauri 无法识别安装包类型时，更新器会对可写的用户级安装选择 NSIS，并对受保护目录继续保守回退 MSI；已明确识别的 NSIS/MSI 类型仍具有最高优先级，真正的系统级 MSI 安装保持原有更新行为。感谢 @xdd666t（[#1642](https://github.com/jlcodes99/cockpit-tools/pull/1642)）。
- **修复 Codex Responses Lite 丢失带命名空间的协作工具问题（#1647）**：现在会保留顶层 `tools`、嵌套 `input[].additional_tools`、payload override 以及 namespace `tool_choice` 中的命名空间工具定义；派生 GPT 会话可再次使用 `spawn_agent`、`wait_agent`、`send_message`、`followup_task`、`interrupt_agent` 和 `list_agents`，并将派生请求中的 Sol / Terra / Luna 简写规范化为准确的 GPT-5.6 模型 ID。（[#1647](https://github.com/jlcodes99/cockpit-tools/issues/1647)）
- **修复过期或残留的 Codex 账号删除后仍显示的问题（#1646）**：删除账号不再同步等待 API 服务网关重启，也不会仅因账号池同步暂时不可用而失败；账号池引用会先持久化清理，网关随后在后台同步，本地账号继续删除，因此无需再添加一个正常账号才能让问题账号消失。（[#1646](https://github.com/jlcodes99/cockpit-tools/issues/1646)）
- **修复 HTTP 200 Responses 流内过载被当作不可重试 `400` 的问题（#1651）**：`server_is_overloaded` / `service_unavailable_error` 现在会让当前凭据短暂冷却，并仅在尚未输出内容时安全切换账号；`model_at_capacity` 会按可重试容量限制处理；最终失败时保留合法的 `response.failed` SSE 事件，使 Codex 展示真实上游错误，不再误报流提前断开。（[#1651](https://github.com/jlcodes99/cockpit-tools/issues/1651)）

---
## [1.3.8] - 2026-07-17

### 新增

- **已有 Codex 账号可直接加入 Codex API 服务（#1628）**：已导入 Cockpit 的符合条件账号，现在可在卡片、列表或表格视图中直接加入 API 服务，无需离开当前页面；操作复用增量加入账号池流程，并继续遵守 Free 账号、待授权账号和不兼容 API Key 的限制。感谢 @Ac-spider。
- **Kiro 支持 AWS IAM Identity Center 登录**：添加账号弹框新增 AWS Builder ID 与企业账号设备授权；企业账号可填写 AWS Region 和 IAM Identity Center Start URL，授权成功后会保留客户端注册上下文并写入官方 AWS SSO 缓存文件，保证 Token 刷新与 Kiro 真实切号继续可用。

### 修复

- **修复第三方纯文本模型因图片工具结果中断 Codex 对话的问题**：Provider Gateway 现在按模型真实能力声明图片输入；模型不支持图片且没有有效视觉路由时，会将 `view_image` 结果及历史图片替换为明确的省略说明并继续使用当前模型，配置有效视觉路由时仍会自动切换处理图片，同时图片路由配置在应用重启后不再丢失。
- **修复 macOS Codex 受管实例在窗口尚未就绪时被误报为已启动的问题**：实例现在通过 LaunchServices 的 `open -n -a` 启动，同时保留 `CODEX_HOME`、`CODEX_ELECTRON_USER_DATA_PATH` 和独立的 `--user-data-dir`；Cockpit 会匹配真实 ChatGPT 主进程 PID，不再保存临时 `open` launcher PID 或僵尸进程。
- **修复 macOS 官方客户端迁移到 `/Applications/ChatGPT.app` 后，Codex 启动仍停留在旧 `/Applications/Codex.app` 路径的问题**：解析应用根目录前，会通过受保护的配置更新迁移精确匹配的官方旧路径；自定义安装位置以及未检测到 ChatGPT 应用的环境保持不变。（#1631）感谢 @jackychanisnotme。
- **修复 Responses 流式响应提前输出半段 JSON 或合并多个事件的问题**：网络分片会先缓存到完整事件边界，符合严格条件的连续 JSON 事件会拆成独立 SSE 帧，避免客户端解析失败和后续事件丢失。（#1632）感谢 @Ac-spider。
- **修复关闭历史存储时，长对话回放可能因 `Item with id not found` 失败的问题**：回放前清理缺少有效加密内容的孤立 reasoning ID，保留有效签名和明确启用 `store=true` 的请求，并将大型历史改为单次重建。（#1634）感谢 @Ac-spider。
- **修复兼容 Chat Completions 供应商遗漏工具调用 ID 时 Codex 无法执行工具的问题**：流式与非流式 Responses 事件会生成并复用稳定的备用 ID，不覆盖规范供应商已经返回的 ID。（#1633）感谢 @Ac-spider。
- **修复图片专用 `gpt-image-*` 模型被错误调度到 Chat Completions 的问题**：无效请求会在占用账号池并发前返回明确的 `400`，Responses 与图片专用端点的行为保持不变。（#1630）感谢 @Ac-spider。

---
## [1.3.7] - 2026-07-16

### 新增

- **Codex API 服务成为独立平台入口**：拥有独立的平台标识、导航和页面入口，集合成员与操作从普通 Codex 账号页收拢到该页面；现有平台布局会一次性将其加入 Codex 分组，首页、悬浮卡与数据传输会按无账号服务页处理；页面会标识当前切号状态，并提供明确的「启用 API 服务并切号」操作。
- **Codex API 服务客户端模型目录支持 GPT-5.6 Sol / Terra / Luna**：补齐官方模型元数据（上下文窗口、搜索工具能力，以及模型支持的 `max` / `ultra` 等推理强度），并对这些模型启用 Responses Lite 路由。
- **编辑 Codex API Key 供应商后会同步关联账号快照**：更新关联 API Key 账号的服务地址、协议、模型目录、视觉能力和 WebSocket 能力，同时保留账号使用时间等元数据。
- **Codex API 服务页可在当前页面添加账号**：复用现有 Codex OAuth、Token / JSON、API Key 与本地导入流程，不再跳转到账号页；新账号可自动加入 API 服务，空集合可直接添加或管理成员，批量导入和账号备注等二级弹框也可正常使用，操作结果提示可单独关闭。

### 变更

- **Codex 页面切换时保留已加载数据**：Codex 账号页与 API 服务页首次使用后保持挂载，来回切换时继续显示已有数据，并在后台刷新。
- **主窗口尺寸与位置记忆改为可选设置且默认关闭**：只有在「设置 → 通用」主动开启后，才会在重启或托盘重建时保存并恢复窗口状态，避免现有用户默认受到窗口位置恢复影响。
- **Codex 客户端模型目录仅对官方模板模型且走 Codex 凭据时声明搜索工具**：合成模型或非 Codex 路由不再标 `supports_search_tool`，减少在不兼容链路上发起工具搜索失败的情况。
- **Codex API 服务 Ollama 兼容元数据识别 GPT-5.6 与更高推理强度**：模型族/上下文映射覆盖 `gpt-5.6*`，thinking effort 在 `low` / `medium` / `high` / `xhigh` 之外支持 `max` / `ultra`。
- **Codex API 服务的 Responses WebSocket 改为账号池调度开关**：新旧配置默认关闭，只有在账号池「调度选项」中主动开启后，OAuth API 服务及其多开实例 profile 才会使用 WebSocket；第三方模型供应商的 ProviderGateway 始终保持关闭。

### 修复

- **修复 Codex 客户端模型目录覆盖模板上下文上限的问题**：API 服务不再对所有模型强制写入硬编码 `max_context_window = 1000000`；官方模板值（含 GPT-5.6）会保留，仅对缺少字段的合成模型补默认值。
- **修复 Codex Desktop Responses Lite 在 `tools: null` 时丢失工具定义的问题**：会合并 input 中的 `additional_tools` 工具定义、回放 custom 工具历史，并将 content-parts 形态的 freeform 工具输出拍平为文本，使模型仍能看到可用工具与历史结果。
- **修复删除 Codex 账号时本地文件已删除但 API 服务账号池清理失败的问题**：现在会先按手动移除流程从 API 服务账号池移除账号，再删除本地凭据文件，避免前端显示删除失败但导出 JSON 为空。
- **修复 Chat Completions 供应商新建 Codex 对话时先报 `auth_unavailable` 再恢复的问题**：Chat Completions 的 WebSocket 能力现在固定为 `false`，读取、创建或更新供应商配置时均不会被旧值重新开启，编辑界面也不再显示 WebSocket 开关；provider gateway 接管 profile 时会强制写入 `supports_websockets = false`，不受原 profile 配置覆盖影响；Sidecar 还会在服务端阻止 provider gateway 请求进入 Codex WebSocket auth 路由。
- **修复 Windows 普通权限或跨盘路径下 Codex 多开实例无法创建共享目录的问题**：共享目录联接改为通过进程内原生 NTFS junction API 创建，不再调用 PowerShell 或 `mklink`；联接不可用时会安全降级复制目录，并拒绝覆盖非空目标路径。
- **修复恢复主窗口位置后窗口可能闪现并移出屏幕的问题**：不再保存最小化状态下的异常坐标；恢复前会校验窗口与当前显示器范围，失效位置会改为居中并清理。
- **修复 Windows Store 版 Codex 多开可能错误打开默认账号的问题**：受管实例无法可靠传递 `CODEX_HOME` 和实例数据目录时，不再回退到 Store AppUserModelID 或任意默认 Codex 进程，而是阻止启动并提示将该实例切换为 CLI 启动方式。
- **修复待授权或凭据不完整的 OAuth 账号可能被加入 Codex API 服务的问题**：这类账号仍会显示在成员选择器中并说明不可用原因，但授权完成前不可勾选；后端账号池使用相同资格判断，避免写入无法提供 API 流量的账号。
- **修复 Codex 批量删除在账号实际删除后仍卡在 `0/N` 的问题**：任务会先将选中账号一次性从 API 服务账号池移除，再删除本地账号文件；账号池清理限制为 5 秒并按 best effort 处理，账号页会轮询任务直到暂停、完成或失败后再刷新并清理成功任务。
- **修复 Codex API Key 供应商的 WebSocket 变更未同步到已有关联账号的问题**：保存受管模型供应商后会更新关联 API Key 账号快照；当前账号命中时还会重写当前 `config.toml`，因此后续普通切号会为符合条件的自定义 Responses 供应商保留 `supports_websockets = true`；Chat Completions 与内置 OpenAI 仍保持关闭。
- **修复 Codex sidecar 流式启动重试错误读取旧版单账号重试值的问题**：新 API 服务现在使用独立的流式启动重试配置。（#1572，PR #1617）感谢 @kin001。
- **修复 Kiro IAM Identity Center 导入账号过期后无法刷新登录态的问题**：根据 `clientIdHash` 精确读取 AWS SSO 客户端注册文件，复用其中保存的 client ID 和 secret。（#1300，PR #1614）感谢 @kin001。
- **修复唤醒任务遗漏上游排序元数据中未出现的可用模型**：保留模型映射中的有效模型，并按稳定顺序补充。（#1313，PR #1613）感谢 @kin001。
- **修复 Claude Desktop 遇到 Cloudflare 校验后额度仍无法刷新的问题**：直连请求失败时可回退到带冷却保护的 Electron 页面上下文探测；探测失败则保留原始诊断信息。（#1337，PR #1612）感谢 @kin001。
- **修复 Grok 账号列表可能显示已持久化测试夹具账号的问题**：仅按完整夹具指纹清理，不会仅凭邮箱误删真实账号。

---
## [1.3.6] - 2026-07-16

### 新增

- **主窗口支持快捷键缩放界面（#1601）**：macOS 使用 ⌘+/⌘- 放大缩小、⌘0 重置为 100%；Windows/Linux 使用 Ctrl 组合键；档位与设置 → 通用 → 界面缩放一致（90%～150%），结果写入 `ui_scale` 并在重启后保持。
- **Codex API 服务统计展示缓存 Token**：用量卡片在输入/输出之外显示缓存 Token 数。感谢 @JesmonX（#1593）。
- **Codex API 服务支持并发生图分流与每账号图请求上限**：同一账号同时进行中的图生/编辑默认限制为 1，优先空闲账号并本地排队；图请求可绕过会话粘性；设置中可配置每账号 1～16 路并发。感谢 @phatchau036（#1578）。
- **供应商预设补充 MiniMax M3 / M2.7**：Codex 与 Claude 相关预设可选用 MiniMax-M3、MiniMax-M2.7，并更新文档链接。感谢 @octo-patch（#1558）。

### 变更

- **撤销 1.3.1 合并的 Codex 批量导入多任务后台队列（#1286），恢复 1.3.0 导入弹框交互**：从本地 JSON 文件导入仍打开单会话批量导入弹框，不再使用多任务排队与右下角全局任务条；默认关闭「导入前检测账号」，开启后列表实时显示检测进度，完成后勾选账号再导入；支持取消、继续，以及最小化后在账号页查看/丢弃任务。
- **Codex 会话可见性改为实例启动前在后端按选中实例修复**：切换 OAuth / API / API 服务后，不再依赖前端修复进度弹框，而在下一次启动该实例时自动 reconcile。感谢 @deanjo（#1563）。
- **Codex API 服务改 App Speed 可热更新 payload，无需重启 sidecar**：进行中的流不受打断；请求日志库补充 `service_tier` 列（旧库可迁移）。感谢 @kin001（#1587）。
- **配额池展示真实用量窗口**：不再把主窗口一律标成 5h，按账号实际上报窗口聚合展示。感谢 @kin001（#1587）。
- **悬浮卡平台下拉仅显示「平台布局 → 菜单栏显示」已勾选平台**，并保持布局顺序。感谢 @happyplum（#1596）。
- **Windows NSIS 安装改为仅当前用户（`currentUser`）**：安装目录落在用户本地 AppData，安装与自动更新默认不再申请管理员权限，便于企业/学校等受限环境安装与升级。感谢 @xdd666t（#1602）。

### 修复

- **修复 Windows 关闭到托盘销毁主 WebView 后，悬浮卡再次打开主窗口可能只成功一次的问题**：托盘销毁后强制清理残留 `main` 句柄并在主线程重建窗口，延迟导航到 remount，正确聚焦主 HWND。感谢 @happyplum（#1595）。
- **修复主窗口已销毁到托盘后，托盘菜单「退出」可能无法真正退出进程的问题**：退出前标记用户主动退出，避免 `ExitRequested` 仍按托盘保活拦截。见 #1595 / #1600。
- **修复 Codex 多开「复制/创建实例」后未应用所选绑定账号的问题**：profile 初始化完成后、创建返回前会按 `bind_account_id` 写入目标目录凭据，避免仍沿用源实例账号。感谢 @kin001（#1604，#1599）。
- **修复同一 API Key 更换模型供应商时出现重复归属与名称冲突的问题**：添加/编辑账号会携带原供应商身份，将复用 Key 从旧供应商迁移到新供应商并尽量保留已保存名称与时间戳，避免重复挂载。感谢 @kin001（#1605，#1597）。
- **修复 Grok CLI OAuth 账号在与官方 CLI 同时刷新时容易显示过期的问题**：查询额度或启动/切号注入前，会从账号库、受管 profile 的 `auth.json` 与官方 `~/.grok/auth.json` 中，仅按 **同账号**（principal / user id / email）匹配并选用最新可用凭据；access 仍有效时优先直接使用，避免抢刷 refresh token；全部不可用时再刷新，失败则提示重新授权。
- **修复合并并发生图改动后本地构建 sidecar 失败的问题**：补全会话粘性与图请求选择器组合，消除 Go `affinitySelector` 未使用导致的编译错误。
- **修复账户标签编辑里「已有标签」全局删除仅用浏览器确认、易误点的问题**：删除前改为应用内确认弹窗（不可点遮罩关闭），确认后才从全部账号移除该标签。见 #645。
- **修复 Codex 账号卡片标签过早折叠的问题**：同一卡片最多展示 8 个标签并支持换行，短标签不再在第 3 个就变成 `+N`。见 #962。
- **修复部分语言环境下账号时间用 12 小时制、上下午难辨的问题**：列表/创建时间统一为 24 小时制。见 #859。
- **修复 Codex 卡片、错误文案、OTP/邮件预览与会话 ID 等字体风格混用的问题**：界面文案统一设计系统无衬线字体，仅代码类内容使用 mono。见 #1089。
- **修复删除账号后页顶红色报错仍残留的问题**：删除成功会清理 Antigravity、Codex 与共用账号页的页面级错误提示。见 #1160。
- **修复 Codex 批量导入失败或无可导入账号后黄色任务条无法清掉的问题**：任务条始终可丢弃；进行中可取消并丢弃；恢复会话时若无可选账号会自动清理残留任务。见 #1445。
- **修复 Codex 模型供应商页「全选」行与下方卡片之间没有间距的问题**：恢复选择栏与卡片网格间距。见 #1164。
- **确认添加账号等弹窗仅可通过关闭/取消等明确操作关闭，点击遮罩不会误关**，与项目弹窗规则及 #999 反馈一致。
- **Codex 账号总览筛选支持「0% 额度」「已过期」，并明确「授权失败」筛选项**：可在现有套餐/有效/异常筛选基础上快速筛出额度耗尽或订阅过期账号。见 #1156 / #681。
- **Codex 支持一键导出全部授权失败账号**（总览操作区进入 JSON 导出）。见 #992。
- **Codex 批量导入支持可选批量打标**：导入前填写逗号/空格分隔的标签，成功导入的账号会自动合并这些标签。见 #1166。
- **修复 Codex 自定义排序切换页签后被重置的问题**：自定义排序标志为开启时，重新进入会恢复为自定义顺序，而不被过期的排序字段覆盖。见 #1123。
- **修复 Antigravity 列表/卡片布局离开页面后丢失的问题**：视图模式始终持久化，不再依赖「筛选记忆」开关。见 #1200。
- **葡萄牙语（巴西）语言包继续保持 key 完整，并为新增筛选/导出/导入文案提供本地化**。见 #860。
- **主窗口尺寸与位置会在重启和托盘重新打开后保持**：拖拽缩放会写入本地状态；关闭到托盘销毁 WebView 与退出前也会快照；下次启动或托盘恢复主窗口时还原宽高（有记录时含位置），并继续遵守最小尺寸限制。见 #948 / #1132。

---
## [1.3.5] - 2026-07-16

### 新增

- **Codex API 服务支持 Responses Lite 联网搜索转发**：本地网关新增 `/v1/alpha/search`（及直连兼容路径），按 OAuth 账号调度并转发至 ChatGPT Codex alpha search，恢复 Lite 场景下的 web.run 搜索能力。
- **Codex API 服务支持 Responses WebSocket**：网关提供 `GET /v1/responses` 升级入口；本地 API 服务 profile 会声明 WebSocket 能力，便于客户端走 WS 而非始终回退 SSE。
- **Grok CLI 支持完整账号导出与再导入**：导出保留可恢复凭据；添加账号页签与 Codex 对齐（授权登录 · Token / JSON · API Key · 本地导入），可粘贴官方 `auth.json` 或本应用导出 JSON，也可选择 JSON 文件导入。
- **Codex 配额错误卡片支持摘要 + 详情**：卡片仅展示短摘要（含 HTTP 状态摘要）；完整错误正文（含 HTML/body 转储）可通过「查看详情」弹框阅读，避免列表被长错误撑乱。

### 修复

- **修复模型价格设置无法保存的问题**：非长上下文模型（如 `gpt-5.4-mini`）的「长上下文阶梯阈值」可为空；仅在填写了非法值，或已配置长上下文价格档却缺少合法阈值时拦截保存。感谢 @andrew05060414（#1592）。
- **修复 WorkBuddy 每日签到状态与官方不一致的问题**：查询优先使用官方 Buddy 加油站接口 `checkin-activity-status`（失败再回退 `checkin-status`）；状态机与官方一致（可领 / 已领取 / 不可用）；今日已领（`today_checked_in`）显示为「已领取」，领取成功后先本地落态再后台刷新，避免签到成功后仍显示未签到或不可用。
- **修复 Grok 账号已绑定实例时无法删除的问题**：删除时会自动解除默认实例与多开实例绑定，无需先手动解绑。
- **修复升级后遗留「禁用生图」配置导致可点生图但网关无 `gpt-image-2` 的问题**：集合级 `Disabled` / `ImagesOnly` 会自动迁移为 `Enabled`，与 1.3.4 移除禁用 UI 后的行为一致。
- **修复 OAuth 本地 API 在 Responses Lite 上误注入 hosted 工具导致请求失败或生图异常的问题**：HTTP / SSE / WebSocket 路径会过滤不支持的 hosted 工具并保留客户端工具能力。感谢 @kin001（#1577）。
- **修复 WorkBuddy 多开实例数据目录与官方不一致的问题**：默认按官方 `~/.workbuddy` 配置根与 `~/.workbuddy/app` Electron userData 布局解析与创建，并在启动时正确设置 `WORKBUDDY_CONFIG_DIR` / `WORKBUDDY_USER_DATA_DIR`。
- **修复 Windows 应用路径展示 `\\?\` 扩展前缀的问题**：读取、探测、保存与设置页展示会统一剥除 `\\?\` / `\\?\UNC\`，显示为常规盘符或 UNC 路径。

---
## [1.3.4] - 2026-07-15

### 新增

- **Codex API 服务 Client Key 支持按 Key 配置账号池与模型策略**：每个 Key 可继承服务账号池，或使用自定义有序账号池并置顶优先账号；可限制允许/排除模型与模型前缀；绑定 OAuth / 供应商网关的 Key 保持固定账号范围，不会被继承或清空；sidecar 会强制按所选账号池调度，并按 Client Key 隔离会话粘性。感谢 @kin001（#1470）。
- **Client Key 支持按 Key 查看今日 / 本周 / 本月用量**：每个 Key 展示请求数、紧凑 Token 总量、成功率与估算费用；统计周期按本地日历边界划分（本地零点、周一、每月 1 日）。感谢 @kin001（#1470）。
- **Codex API 服务支持随机账号路由**：新请求可在符合条件的账号之间随机分配，同时保留会话粘性、冷却、账号健康、配额预留和模型资格规则。
- **sidecar 网关支持可选的 SSE 立即返回 200**：上游流建立前先提交 `200 OK` 和 `: accepted` SSE 注释；默认关闭，上游失败时会在响应头已提交后通过 SSE 错误事件返回。
- **Codex API 服务请求日志支持按多开实例筛选与展示**：绑定本地 API 服务的实例会写入来源标识；日志列表显示实例名称，筛选以下拉选择实例名称（无需记忆目录 ID）。

### 变更

- **移除 `image_generation` 禁用功能**：不再使用此前用于规避部分供应商返回 `Image generation is not enabled` 的请求过滤和 OAuth 本地网关方案；图片生成功能仍可通过正常的 Codex API 路径使用。
- **Devin/Windsurf 不再执行后台 Token 保活**：用户未操作时不再自动刷新并回写本地登录，避免后台触发 macOS Keychain 授权；手动切号和启动绑定实例时仍会按需注入凭据。

### 修复

- **修复 Grok CLI 关闭「切号同步官方登录」后账号总览仍显示「当前」标识的问题**：关闭该开关时切号不再维护全局当前账号，列表不再展示当前标识；开启后仍按官方登录同步并显示当前账号。
- **修复 Codex API 服务通过 OAuth 使用 Responses Lite 模型时请求失败或生图工具丢失的问题**：普通 Lite 请求会过滤不支持的 hosted 工具，生图请求则自动使用完整 Responses，并保留 hosted `image_generation`、`image_gen.imagegen` 和 `image_gen` namespace 工具；纯 API Key 服务行为保持不变。
- **修复 GPT-5.3-Codex-Spark 在模型选择与 profile 目录中缺失的问题**：模型选择器与生成的 Codex profile 目录现可识别 Spark，账号上报时也会展示对应配额进度。感谢 @kin001（#1470）。
- **修复绑定 OAuth 与 Codex API 服务生图配置冲突及本地/第三方投影不一致的问题**：绑定 OAuth 时使用 `requires_openai_auth = true` 以保持 OAuth 登录态；本地 loopback API 服务始终可配置生图；第三方供应商仅在模型目录显式包含 `gpt-image-2` 时写入 actor 等生图配置，目录无该模型时会清除残留 actor header，避免客户端误开生图后卡在 Confirming；多开实例与接管校验与上述规则一致。
- **修复创建多开实例时「复制来源实例」下拉菜单无法展开或点选后立即关闭的问题**：下拉改为稳定组件与 portal 挂载，避免父级重渲染导致菜单被拆掉。
- **修复 Windows 特殊挂载目录下 Codex 账号无法批量导入或删除的问题**：任务快照目录不可创建时不再阻断批量操作，已有目录也不再重复执行目录创建。
- **修复 Codex 唤醒任务在账号删除后仍列出已删账号的问题**：删除账号时会联动清理任务中的 `account_ids`；加载 / 保存 / 执行时也会过滤不存在的账号；任务账号全部被删后会移除该任务；卡片、编辑与测试列表只展示仍存在的账号。

---
## [1.3.2] - 2026-07-15

### 重要更新

- **修复升级后 Codex API 服务账号不显示、添加账号卡住问题**：价格与统计迁移改为后台分批执行，账号和已有统计先正常显示；后台维护使用单飞与安全合并，不再用旧快照覆盖新配置。
- **修复 OAuth 绑定时禁用 `image_generation` 能力不生效问题**
- **Windows 应用路径检测改为只检查运行中进程**：不再进行大范围磁盘扫描，并为检测任务增加超时；未启动目标应用时会给出更明确的提示。

### 新增

- **Grok CLI 新增「切号同步官方登录」开关**：默认关闭并继续使用独立 `GROK_HOME`；开启后，默认实例切换 OAuth 账号会同步官方 `~/.grok/auth.json`。API Key 仅通过 `XAI_API_KEY` 启动，多开实例始终保持隔离。

### 变更

- **启动与账号维护任务改为非阻塞执行**：唤醒任务恢复、Deep Link 初始化、账号加密迁移、本机账号自动导入和后台保活扫描不再阻塞主窗口或账号读取；慢任务增加超时、去重与失败降级。
- **账号详情迁移改为后台安全写回**：升级读取旧账号数据时先返回可用账号，再异步完成加密或格式升级；若账号期间已更新或删除，会丢弃旧迁移结果，避免恢复旧数据。

### 修复

- **修复 Codex 会话类型筛选与批量操作不一致的问题**：当前筛选会同步作用于可见分组、已选会话，并清理已被筛掉的旧选择。
- **修复账号添加、删除或切号后被较早的异步请求覆盖的问题**：账号列表与当前账号只接受最新请求结果，避免界面回退为空列表或旧账号。
- **修复 Codex 账号工作区停用后仍显示为正常的问题**：`deactivated_workspace` 现在会进入异常状态提示。

---
## [1.3.1] - 2026-07-14

### 重要更新

- **Codex API 生图兼容恢复**：修复第三方 API 服务与 API Key provider 无法使用 Codex 内置生图的问题；提供 `gpt-image-2` 的供应商及多开实例现在会自动写入所需配置。
- **Codex SSH 账号同步**：支持主机管理、连接测试、同步 `auth.json` / `config.toml`、远端哈希校验、切号后自动同步，并在可能时重载远端 Codex app-server/daemon。
- **Codex 切号支持同步 Hermes 鉴权**：开启后，OAuth 账号切号会同步写入 `~/.hermes/auth.json`；API Key 账号自动跳过，同步失败不会阻断切号。

### 新增

- **设置支持「本机账号自动导入」**：开启后会立即扫描本机官方客户端登录并导入当前账号，之后在客户端换号时自动导入对应平台列表；扫描过程可随时关闭，首次可能弹出系统钥匙串授权。
- **Codex API 服务支持分档计价、长上下文阈值与历史费用重算**：默认价格表覆盖当前可用 Codex 模型（含 GPT-5.6 Sol / Terra / Luna 等）；按标准 / 标准（长上下文）/ 快速（Priority）解析费用，并支持 Flex 档；可配置长上下文阈值与单价；保存或升级默认价表后可按有效价格重算历史估算。
- **设置新增全局「减少动画」**：可削弱页面淡入、弹框过渡、阴影/模糊与平滑滚动等动效，保留必要加载反馈。
- **Codex「添加至 API 服务」成员列表支持标记备用与调度快捷入口**：可在成员行直接切换备用，并在限制 Free 账号旁快速切换调度策略；自定义调度仍负责优先级与权重，备用在各调度策略下均生效。
- **Codex 支持导入 personal access token（`at-*`）账号并用于 API 服务/sidecar**：可从常见 JSON 导出或按行 token 列表导入，access-token 账号可写入 sidecar 鉴权元数据，便于反代与本地接入使用。
- **Codex Token / JSON 导入兼容个人访问令牌（`at-…` / `personal_access_token`）**：可直接粘贴单行 `at-…`、含该字段的 JSON 或 `auth.json`；无 refresh/id 时按官方 `personal_access_token` 形态落盘，不单独占用添加账号 Tab。感谢 @daodeqing 提供思路与场景参考（#1448）。
- **设置 → 通用支持「启动默认页」**：可指定冷启动打开的固定页面，或选择「记住上次」恢复离开时的页面（默认）。
- **Codex 切号可选同步 Hermes 鉴权**：设置中开启后，OAuth 账号切号会写入 `~/.hermes/auth.json` 的 `openai-codex`（providers + credential_pool）；API Key 账号跳过，同步失败不阻断切号。感谢 @iwillwill-ALLWILL 提供思路与场景参考（#1434）。
- **主题色套件（Nord / Tokyo Night / Catppuccin / Gruvbox / Everforest）**：设置 → 通用可在浅色/深色之上叠加配色包。感谢 @letr1n1ty 提供思路与场景参考（#1399）。
- **外连总开关 + WebDAV 域名白名单**：关闭外连时阻断 WebDAV 同步、远端公告拉取与自动更新检查，并限制 WebDAV 主机。感谢 @YSheldon 提供思路与场景参考（#1104）。
- **账号详情本地 AES-256-GCM 加密落盘**：Antigravity 账号 token 与各平台账号详情文件使用本地信封加密，旧明文读取后自动迁移/轮换；索引与摘要文件仍保持明文。感谢 @YSheldon 提供思路与场景参考（#1104）。
- **WebSocket 高危账号操作需会话鉴权**：经本地 WebSocket 导出 token、添加/删除账号时，必须携带本进程写入 `server.json` 的鉴权 token。感谢 @YSheldon 提供思路与场景参考（#1104）。
- **Codex SSH 账号同步**：账号总览 SSH 页签支持主机管理、测连、同步 auth.json/config.toml、远端哈希校验、切号后自动同步，并在可能时重载远端 Codex app-server/daemon。感谢 @enyihou 提供思路与场景参考（#1404）。
- **Codex 套餐徽章支持仅样式变体（描边 / 柔和 / 单色）**：快捷设置可选外观，套餐文字仍为原始 plan 值。感谢 @vs2pk0 提供思路与场景参考（#772）。
- **Codex 会话分类为对话 / 外部 / 子代理**，会话管理器提供类型筛选（默认对话）；支持打开会话 rollout 文件，多实例同 ID 时需指定实例；仅 total 有值时显示总 token。感谢 @andrew05060414 提供思路与场景参考（#1510）。
- **Codex 批量导入统一任务队列**：单个或多个 JSON 均进入同一弹框，可选择导入前检测或不检测直接导入；解析、检测和实际写入均可转到后台并显示独立进度，检测完成后提示查看结果；右下角最多展示 3 个任务，更多任务可展开查看；取消导入会停止后续账号并保留已完成结果。感谢 @kerryNie-user 提供思路与场景参考（#1286）。
- **Codex 模型供应商 API Key 可显式重命名**：复用同一 Key 时不再覆盖已保存名称。
- **CodeBuddy 本机会话文件管理**：账号页可扫描并打开本机会话相关文件位置。感谢 @eye-gu 提供思路与场景参考（#1188）。
- **CodeBuddy 本机会话文件列表（第一版）**：尽力扫描常见 CodeBuddy 数据路径中的会话类 JSON/JSONL。感谢 @eye-gu 提供思路与场景参考（#1188）。
- **托管本地 LB 提供商 id `cockpit-codex-lb`** 已暴露，便于把本地 API 写成稳定供应商名。感谢 @Enjoyoer 提供思路与场景参考（#980）。

### 变更

- **移除 Gemini CLI 平台账号管理**：导航、账号页、实例、托盘、悬浮卡、自动刷新、导入导出与相关本地配置入口一并下线；Antigravity 中的 Gemini 模型配额展示不受影响。
- **Codex 默认模型价格与计费规则升级**：升级后会按新版默认价重新初始化（清空旧覆盖并抬升价表版本），并用新规则重算历史估算；长上下文缓存单价与公开价表一致。
- **「添加至 API 服务」成员列表顺序与账号总览一致**：弹框内不再单独提供排序控件，总览怎么排，成员列表就怎么排。
- **Grok 账号卡与悬浮卡展示剩余配额更完整**：同时体现周配额与产品剩余百分比，并对接口返回的精简套餐别名做展示映射。
- **悬浮卡跟随主窗口当前平台**：例如主窗口在 Grok 时悬浮卡同步到 Grok，并跨窗口记住选择，不再锁在 Antigravity。
- **最小化到托盘可销毁主窗口 WebView 以降内存**：关闭行为为托盘时销毁主 WebView，托盘与后台服务继续运行；从托盘再打开时重建窗口（失败则回退为隐藏）。感谢 @F0RLE 提供思路与场景参考（#686）。
- **Codex 账号卡片网格更紧凑**（内边距与操作区间距）。感谢 @amoorkie 提供思路与场景参考（#1287）。

### 修复

- **修复第三方 API 服务与 API Key provider 无法使用 Codex 内置生图的问题**：模型目录明确提供 `gpt-image-2` 的 provider 现在会写入所需鉴权开关与 actor header，已登记的多开实例也会分别写入同样的配置。
- **修复 Codex 模型供应商一键测试运行时无法退出的问题**：测试期间可随时关闭弹框或取消任务；取消会停止后续供应商测试、中断当前请求，并清理临时 provider gateway。
- **修复「显示模型专属配额」无法恢复 GPT-5.3-Codex-Spark 行的问题**：解析层不再丢弃 Spark 专属额度，快捷设置开关可像其它 `additional:*` 窗口一样显示/隐藏。感谢提供思路与场景参考（#1540）。
- **修复对当前 Codex 账号重新导入 token 后运行态仍用旧凭证的问题**：导入结果包含当前激活账号时会自动重新切号落盘，无需再手动点一次切换。感谢 @lishunsheng-dev 提供思路与场景参考（#1325）。
- **修复 Windows 下 API 服务端口占用提示未说明系统保留端口的问题**：绑定失败时对照 `netsh` 排除端口范围，提示可能为 Hyper-V/WSL 保留端口并建议换端口。感谢 @tanzui 提供思路与场景参考（#1297）。
- **修复 Windows 上 `Antigravity IDE` 与 `Antigravity` 并存时数据目录可能选错的问题**：优先选择含 `state.vscdb` 的候选路径。感谢 @A-Gan 提供思路与场景参考（#1314）。
- **修复本地 API 服务对「Chat Completions base + Responses path」错误拼接返回 404 的问题**：`/v1/chat/completions/v1/responses`（及 compact）走 Responses 处理。感谢 @lawyer112 提供思路与场景参考（#932）。
- **修复 Windows 更新器在无法识别安装包类型时误回退 NSIS 的问题**：未知 bundle 时回退 MSI。感谢 @snvtac 提供思路与场景参考（#1320）。
- **修复 Grok CLI 鉴权与后台刷新竞态导致的 401 / 配额丢失**：billing/user 请求补齐必要鉴权头；软刷新时优先采纳 CLI 轮换后的本地凭据，授权失效可重试，查询失败时保留已缓存配额。
- **修复 Codex / Grok 多账号批量刷新配额时并发过高导致部分失败的问题**：Codex 分组与本地接入批量刷新改为后端限流并发；Grok 全量刷新限流并发，并对 billing 等传输失败做短退避重试；Grok 进度条宽度按剩余比例展示。
- **修复 Codex API 服务费用估算与分档、长上下文及 service_tier 不一致的问题**：快速档有独立单价时使用绝对价，否则按倍率估算；长上下文按会话输入是否超过阈值整单调整输入/缓存/输出单价；默认价表补齐 GPT-5.6 等可用模型。
- **修复「添加至 API 服务」成员列表套餐与字段错位、备用开关难点的问题**：统一列对齐；点击邮箱可选中，备用开关整块可点且不与行选中冲突。
- **修复 Codex API 服务成员在启动阶段可能显示为空的问题**：账号列表首次加载完成前保留已保存成员，忽略较晚返回的旧状态；加载或保存期间仍可关闭弹框，避免界面看似卡死。
- **修复 Windows 与 Linux 正式包构建失败的问题**：补齐 Windows 进程识别所需系统 API feature，并清理移除 Gemini CLI 后遗留的无效托盘属性。

---
## [1.3.0] - 2026-07-13

### 新增

- **新增 Grok CLI（Grok Build）平台账号管理**：支持 xAI Device OAuth 与 API Key 账号、本机与 auth.json / JSON 导入导出、默认客户端真实切号、失效后重新授权、账号绑定工作目录启动、配额查询与预警、标签与筛选、批量操作、CLI 路径设置，以及 macOS、Windows、Linux 下基于 `GROK_HOME` 的隔离多开。
- **Codex 导入账号可同步加入 API 服务账号池**：导入成功后可按偏好自动追加符合条件的账号；跳过不符合条件的账号并给出原因，成功后可引导打开 API 服务入口。
- **Codex API 服务自定义路由支持备用账号**：可把账号标为备用，仅在全部普通账号不可用时使用；普通账号恢复后，新请求会自动回到普通池。
- **账号分组内添加或导入可自动加入当前分组**：在分组内打开添加账号时，OAuth / Token / 本地与文件导入成功的账号会写入当前分组；覆盖 Codex 与 Antigravity 主要导入路径。感谢 @yxc0915 贡献 #1525。
- **Codex 支持显示或隐藏模型专属配额**：快捷设置中可切换 GPT-5.3 等 additional 配额行的显示，默认显示并记住偏好，账号卡片与实例预览同步生效。感谢 @iwillwill-ALLWILL 贡献 #1424。

### 变更

- **Codex 套餐筛选与配额汇总支持动态 plan**：本地接入、自定义路由、唤醒与模型供应商绑定等入口统一套餐筛选与配额汇总，不再只认固定套餐列表。
- **Codex API 服务请求日志展示账号名称**：日志行优先显示账号展示名，便于区分同一密钥下的多账号流量。感谢 @lcpdeb 贡献 #1312。
- **Windows 下 CLI/后台子进程启动更稳妥**：相关启动链路默认隐藏控制台窗口，减少多余黑窗对使用体验的干扰。

### 修复

- **修复 Codex API 服务长对话可能出现高 CPU 和内存占用的问题**：input 角色/元数据与内置工具名规范化改为线性处理，避免逐项重复扫描整份 JSON；显式代理复用 HTTP Transport，减少连接和内存分配开销。
- **修复 Codex 账号总览筛选导致“看起来账号变少”的问题**：分组/标签/搜索/套餐/分组目录生效且可见数少于总数时，展示「显示 X / 共 Y」、生效筛选类型与一键「清除筛选」；套餐「全部」改为「全部套餐」，避免与全部账号混淆；分组加载后自动剔除已失效的 group filter ID。
- **修复自动切号「全部账号」仍残留旧 selected ID 列表的问题**：切换到或加载 `all_accounts` 时清空 Codex / Antigravity 的残留选中列表，与运行时已按全量账号监控的行为一致。
- **修复 Cockpit 启动时自动改写 Codex 配置的问题**：已启用的 Codex API 服务和 sidecar 仍会随 Cockpit 自动恢复，但启动过程不再接管或恢复 Codex profile，也不会改写 `config.toml` 与 `auth.json`；只有用户主动启停服务、切号、绑定或启动实例时才会按现有流程落盘。
- **修复 Codex API Key 切号或重建 sidecar 后上游 `base-url` 被写成 localhost 的问题**：本地接入运行时地址不再回写进账号真实上游；sidecar 写 `codex-api-key` 时会避开回环地址，并尽量从模型供应商配置恢复真实 Base URL，避免网关请求出现 `no auth available`。见 #1526。
- **修复 Codex 批量导入失败或无可导入账号后任务条一直挂在账号页的问题**：关闭无效预览会直接丢弃任务，悬浮任务条也可手动丢弃。见 #1445。
- **修复通过 nvm、fnm 或 asdf 安装的 Codex CLI / Node 在 GUI 环境下检测不到的问题**：唤醒与 CLI 探测会扫描这些版本管理器的常见目录。见 #1496。
- **修复 Codex 账号卡片额外展示 GPT-5.3 Codex Spark 额度行造成的干扰**：账号卡片默认不再显示 Spark 相关 additional 配额行。见 #1523。
- **修复 Codex 请求日志错误详情被截断后无法查看全文的问题**：列表仍显示精简文案，悬停可查看完整错误。感谢 @lcpdeb 贡献 #1319。
- **修复账号分组保存失败时界面仍显示成功的问题**：磁盘写入失败会正确抛错，不再在缓存中留下假成功状态。感谢 @yxc0915 贡献 #1525。

---
## [1.2.0] - 2026-07-12

### 新增

- **新增 ZCode 平台账号管理**：支持 Z.ai 与 BigModel OAuth 和 API Key 账号、本机与 JSON 导入导出、真实切号、配额查询、标签筛选、批量操作、启动路径设置，以及 macOS、Windows、Linux 隔离多开。
- **Antigravity 账号支持持久化自定义排序**：可选择自定义排序，通过拖拽或上下移动按钮调整账号顺序，从工具栏重新打开设置；刷新页面以及新增或删除账号后会继续维护该顺序。感谢 @khanra17 贡献 #1501。
- **Codex 模型供应商支持按供应商启用 Responses WebSocket**：供应商可独立保存 WebSocket 传输能力，新增账号、编辑凭据、快速切换和实例启动会将该能力同步到账号与 Codex 配置；Chat Completions 和官方 OpenAI 保持关闭。感谢 @longwQaQ 贡献 #1512。

### 变更

- **Codex 模型加载改为动态发现**：移除基于 CDP 的 `codex_model_injector` 和 Cockpit 静态模型目录覆盖，官方客户端改为从当前模型供应商或实例专属本地网关动态发现模型，同时保留用户自定义模型目录。
- **Codex Chat Completions 供应商改用稳定的客户端模型别名**：上游模型会映射到官方客户端兼容槽位，并在请求发出前还原为真实上游模型；不再使用时会清理生成的 profile 覆盖。
- **macOS Codex OAuth 支持应用内无痕 WebView**：Windows 与 Linux 继续使用普通浏览器和手动回调流程，不显示该入口。

### 修复

- **修复 Windows 启动旧版 Antigravity 时可能误开 Antigravity IDE**：Cockpit 启动旧版 Antigravity 时，任务栏快捷方式匹配会排除 Antigravity IDE。感谢 @khanra17 贡献 #1453。

---
## [1.1.10] - 2026-07-11

### 修复

- **客户端 Key 用量范围改为本地自然周期**：日用量从本地当天零点开始，周用量从本周一零点开始，月用量从本月一日零点开始，不再使用滚动 24 小时、7 天和 30 天窗口；界面范围标识同步改为“今日”“本周”“本月”。

---
## [1.1.9] - 2026-07-11

### 变更

- **客户端 Key 的分流与用量信息更易查看**：统一的统计周期控制移到服务汇总上方，明确标识滚动 24 小时、7 天或 30 天窗口；每个 Key 会分开展示分流账号范围，以及带标题的请求数、Token、成功率和估算费用。

### 修复

- **刷新统计时会及时移出滚动窗口外的旧记录**：返回状态前会按当前时间重新计算三个统计窗口；切换周期则直接更新已加载视图，不再等待额外的后端重载。

---
## [1.1.8] - 2026-07-11

### 修复

- **修复客户端 Key 用量切换日、周、月时刷新不可靠的问题**：切换周期会重新读取最新本地统计，并从所选窗口重建每个 Key 的请求数、Token、成功率和估值。
- **Windows 本地安装包改用支持 OAuth 配额保留启动参数的兼容 sidecar**。

---
## [1.1.7] - 2026-07-10

### 变更

- **客户端 Key Token 用量改为紧凑显示**：客户端 Key 行现在和服务总览一致，使用如 `56.7M` 的格式展示 Token 总数。

---
## [1.1.6] - 2026-07-10

### 修复

- **修复 Codex API 服务兼容配置示例重复拼接 `/v1`**：OpenAI 和 Responses 现在直接使用服务已有的 `/v1` Base URL；Anthropic、Gemini 和 Ollama 则使用正确的服务根路径。

---
## [1.1.5] - 2026-07-11

### 新增

- **Codex API 服务客户端 Key 支持独立账号池范围**：每个 Key 可继承服务账号池，或自行选择可轮转的 OAuth 与 API Key 账号；界面会同时展示该 Key 的账号范围、请求数、Token、成功率和估值。
- **Codex API 服务支持保护绑定 OAuth 账号的额度**：可分别为 5 小时和周窗口设置 1% 到 100% 的保留值；任一剩余额度达到保留值时，HTTP、WebSocket、内置网关、sidecar 和会话亲和路由只会从可用池中移除该绑定账号，配额快照缺失、过期、无效或刷新失败时按不可用处理。
- **OAuth 额度保护支持持续监控和状态展示**：API 服务运行期间每分钟刷新绑定账号额度，并在成功使用后按节流规则补充刷新；sidecar 模式无需重启即可热更新动态配额快照，Codex 账号卡片会在接近或达到保留值时显示生效窗口、剩余额度和保留值。

### 变更

- **公告弹框改为全应用生效**：公告检查由常驻应用层 Host 负责，不再依赖仪表盘是否打开；后台定时、窗口聚焦和恢复可见时会按节流规则刷新，已有弹框关闭后再展示公告，页面切换也不会重复提示。
- **Codex 账号选择器与账号总览行为统一**：账号总览会保存搜索状态，API 服务成员选择器和 OAuth 绑定选择器复用相同的搜索、套餐与有效性、标签、分组、排序方向和自定义顺序；缺少可用 `refresh_token` 的 OAuth 账号会保留在列表中并显示为不可选和对应说明，不再直接从选择器中消失。
- **Codex API Key 用量刷新改为跨页面集中管理**：定时刷新会更新适用的 API Key 账号，仪表盘、账号总览和模型供应商管理共享同一份用量缓存；不支持用量查询的供应商会被记住以避免重复请求，手动刷新仍可强制重试。
- **桌面更新和发布资产改为精确匹配目标**：Windows MSI 与 NSIS、macOS Apple Silicon 与 Intel，以及 Linux x86_64 和 ARM64 的 AppImage、DEB、RPM 分别使用独立签名清单和稳定文件名；全部目标构建完成前继续保留旧版 `latest.json`，避免老客户端读取到不完整的发布元数据。

### 修复

- **修复受限客户端 Key 在 sidecar 中可能绕过已选账号池的问题**：账号 ID 现在会写入 sidecar manifest，并在凭据选择前强制过滤。
- **修复会话亲和性可能在不同客户端 Key 之间复用账号选择的问题**：亲和性缓存现按客户端 Key 隔离，不同 Key 即使使用相同下游会话标识，也不会跨越各自的账号轮转范围。
- **修复发布元数据版本漂移**：前端、Tauri 与 lockfile 的包版本现保持一致。
- **修复 Codex 5.6 Responses Lite 请求兼容问题**：`gpt-5.6-sol`、`gpt-5.6-terra` 和 `gpt-5.6-luna` 现在会声明并强制禁用并行工具调用，Responses Lite 请求头会在 `/responses`、`/responses/compact`、HTTP 和 WebSocket 链路中保留，非 Lite 模型也会保留显式设置的 `parallel_tool_calls: false`。
- **修复 Windows 官方 ChatGPT 启动路径迁移问题**：发现逻辑现在优先选择 ChatGPT Store 包；检测到 ChatGPT 后会迁移已保存的官方 Codex Store 路径，排除仅名称命中的辅助程序，同时保留用户自定义可执行文件路径。
- **修复异常 Codex 配额响应被当作满额的问题**：缺失或超出范围的 `used_percent` 以及账号准备失败现在会持久化为刷新错误，不再产生误导性的剩余额度或绕过额度保护。

---
## [1.1.4] - 2026-07-10

### 变更

- **完善 Codex 5.6 模型目录兼容**：官方客户端和 API 服务的模型响应会为 `gpt-5.6-sol`、`gpt-5.6-terra` 和 `gpt-5.6-luna` 保留显示名称、排序、默认及支持的推理强度、Ultra 能力和 priority 服务层级元数据。
- **提升 Codex API 服务经过代理时的流式请求兼容性**：访问 `chatgpt.com` 时改用标准 Go HTTP Transport，避免自定义 uTLS HTTP/2 连接可能触发的 `tls: bad record MAC`；Anthropic 继续保持原有 uTLS Transport。

---
## [1.1.3] - 2026-07-10

### 新增

- **新增最新官方 Codex 5.6 模型条目支持**：API 服务、受管官方客户端模型目录和唤醒模型预设现在包含 `gpt-5.6-sol`、`gpt-5.6-terra` 和 `gpt-5.6-luna`；老用户会自动补齐新预设，同时保留自定义预设。

### 变更

- **Codex OAuth API 服务兼容更贴近官方客户端**：OAuth 账号的文本对话不再注入 hosted `image_generation` 工具，同时保留图片接口能力，API Key 账号继续保持原有图片生成行为。
- **Codex 本地接入 profile 接管会持续刷新受管模型目录**：已接管的官方客户端 profile 也会在需要时重新写入配置，让更新后的模型目录继续同步到客户端。
- **设置页默认不再显示顶部推广横幅**。

### 修复

- **修复 Codex API 服务请求同时包含官方 `image_gen.imagegen` 工具和 hosted `image_generation` 时的冲突**：Rust 网关和 Go sidecar 现在会在检测到官方图片工具时移除 hosted 图片工具及对应 `tool_choice`。

---
## [1.1.2] - 2026-07-10

### 新增

- **新增对官方 Codex 客户端改名为 ChatGPT 后的兼容支持**：Windows 和 macOS 的启动路径检测、Store/Appx 发现、进程扫描、窗口定位和 app-server 解析现在同时兼容 ChatGPT 与旧 Codex 客户端。

---
## [1.1.1] - 2026-07-08

### 变更

- **中文应用多开术语已统一**：中文界面、文档、公告和运行时提示统一使用 `应用多开`。
- **Codex 唤醒和 API 服务模型列表优先使用当前 GPT-5.4+ 模型**：默认预设不再包含 GPT-5.1 到 GPT-5.3 的旧 Codex 模型，已有唤醒预设会自动清理这些旧默认项，官方唤醒测试默认回退到 `gpt-5.4`。
- **Antigravity 套件导航更一致**：Antigravity 的应用多开、唤醒任务和唤醒验证会继续保持在 Antigravity 套件上下文内，并可从账号总览顶部页签进入。

### 修复

- **修复 Cockpit 与 Codex API 服务之间的 token 刷新权威冲突**：由 Cockpit 启动的 API 服务 sidecar 不再自行执行 OAuth 自动刷新，Cockpit 刷新成功后的 token 会写穿到 sidecar 认证文件，降低 `refresh_token_reused` 失败概率。感谢 @wuuconix 贡献 #1442。
- **优化大量 Codex 账号下 API 服务的启动和关闭性能**：本地 sidecar 配置重建时避免无变化认证文件重复写入，只清理过期认证文件，关闭 API 服务时也不再为了关闭而先启动网关。
- **减少 Codex API 服务关闭导致的应用退出卡顿**：应用退出时会异步调度本地网关清理，不再阻塞 Tauri 主事件循环。
- **修复 Codex 导入时敏感备注字段丢失的问题**：JSON、auth 文件、批量导入、access token、refresh token 和完整 token 导入现在会保留密码、2FA 秘钥、手机号、邮件查询网页地址和备注。
- **修复下拉菜单和应用多开账号选择器抖动问题**：下拉面板不会因自身内部滚动反复重算位置，选中项会以非平滑滚动定位，并跳过重复的相同位置更新。
- **修复 Codex 切换账号编辑标签时弹框状态不刷新的问题**：为另一个账号打开标签编辑弹框时，会重置为该账号的标签和备注。
- **优化深色模式下标签筛选按钮可见性**：单标签筛选控件的对比度和选中态更清晰。

---
## [1.1.0] - 2026-07-07

### 新增
- **Trae 套件支持**：Trae、TRAE SOLO、Trae CN、TRAE SOLO CN 现在支持本机导入、OAuth 登录、按各客户端真实落盘规则切号、配额刷新、启动路径设置、应用图标、仪表盘入口，并默认归入 Trae 分组。
- **Trae 套件授权按客户端和区域拆分**：国际版与 CN 客户端使用各自的授权、回调、换 token、刷新和本地落盘规则，不同 Trae 客户端的账号互相隔离。
- **Codex 账号备注新增交付字段和邮箱验证码预览**：账号备注可保存密码、2FA 秘钥、邮件查询网页地址、手机号和其他备注；邮件查询网页地址支持刷新、浏览器打开、复制，并预览 HTML 标签外从上到下匹配到的第一个连续 6 位验证码。
- **Codex 待授权草稿、浏览器导入和导出支持新的备注字段**：授权完成前可保存同一份备注信息，支持的导出格式可在明确开启后包含敏感备注字段。
- **Codex 账号卡片支持展示更多限速信息**：可保留并展示更多本地账号数据中的套餐和限速字段。感谢 @iwillwill-ALLWILL 贡献 #1405。
- **Codex API Key 账号组合支持同步受管模型目录**：自定义 Responses API Key 组合会写入账号专属模型目录，按需补充 auto-review 模型，并在不适用时清理受管模型目录。感谢 @usertianziyang 贡献 #1429。

### 变更
- **导航和账号总览状态恢复更稳定**：应用会更稳定地记住当前页面、账号总览筛选、用户主动清空的筛选值、切换页签前的临时筛选状态和已选页签。感谢 @xdd666t 贡献 #1351。

### 修复
- **修复 Codex 不透明 access token 导入和仅 access token 账号切换问题**：`at-...` 凭据和仅 access token 的账号现在可正常导入、切换并显示更清晰的状态，不再伪造 refresh token。感谢 @iwillwill-ALLWILL 贡献 #1412 和 #1425。
- **修复 macOS 启动后自动最小化行为**：隐藏 Dock 图标并启用启动最小化时，不再先短暂显示主窗口。感谢 @FateLightX 贡献 #1406。
- **修复 Windows Antigravity legacy 当前账号读回问题**：旧版账号检测现在支持 system credential 模式。感谢 @khanra17 贡献 #1370。

---
## [1.0.5] - 2026-07-05

### 新增
- **Codex 支持按 `K12` 等真实套餐筛选**：方便筛选和清理这类账号。
- **Codex 会话支持导出导入**：导出前可确认会话列表、总大小和保存位置，也可导入到目标实例，并在导入导出时查看可最小化的进度弹框。
- **Codex 账号总览新增一键唤醒测试**：可快速选择 OAuth 账号进行唤醒测试。
- **Codex API 服务新增固定首个账号路由**：可让请求固定使用账号池中的首个账号。
- **Codex 请求日志支持估值重算**：可按当前模型价格重新计算历史请求估值。
- **Codex 会话可见性修复支持预览**：可先预览影响范围，再决定是否执行修复。
- **Codex 会话新增废纸篓管理**：可查看废纸篓占用空间，恢复会话，或单条、多选、清空方式永久删除会话。
- **Codex 账号备注新增邮箱复制入口**：备注弹框会显示账号邮箱，方便登录和核对账号信息。

### 变更
- **优化后台性能**：降低大批量账号场景下的后台请求、刷新和卡顿压力。
- **优化 Codex 批量导入和批量删除**：支持继续处理、后台进度和失败重试。
- **优化 Codex 账号备注的 2FA 选择体验**：下拉列表更清晰展示秘钥名称、备注、验证码和短秘钥。
- **统一多个平台账号页的批量选择体验**：Cursor、Gemini、GitHub Copilot、Kiro、Qoder、Trae、Windsurf、Zed 和 CodeBuddy 系列账号页使用一致的批量操作方式。
- **优化顶部推广状态**：远端配置临时异常时展示更稳定。

### 修复
- **修复 Codex 账号索引残留异常记录时列表和删除操作可能报错的问题**。
- **修复 Codex 保存配置可能覆盖已有字段的问题**。
- **修复 Codex token 刷新和 API 服务 401 重试相关问题**。
- **修复 Codex 会话列表排序可能不准确的问题**。
- **修复应用更新重启可能被 API 服务关闭失败阻断的问题**。
- **改进多平台切号、启动路径和当前账号读回稳定性**。
- **改进 Cursor 和 Zed 错误提示**：授权失败和 401 等问题更容易定位。

---
## [1.0.4] - 2026-07-04

### 变更
- **对不起 非常抱歉。**：`1.0.1` 到 `1.0.3` 引入的平台独立包和热更新改造在部分场景下造成了平台包安装、升级、账号切换和 Codex API 服务等问题，影响了正常使用。我们决定先撤回这轮改造，将 `1.0.4` 恢复到 `0.26.5` 的稳定实现，优先保证账号管理、切换和基础功能可用。
- **后续平台独立包能力会重新整理**：充分验证后再发布。已经安装过 `1.0.x` 的用户可以直接升级到 `1.0.4`，无需手动回退。
- **恢复到 `0.26.5` 稳定实现**：暂时撤回平台独立包、内置平台包和远端平台 UI 相关改造，恢复旧版本的宿主内置平台能力。
- **恢复旧版账号与切换主流程**：账号列表、授权、切号、托盘状态和相关基础功能回到 `0.26.5` 的稳定行为。
- **暂停平台 zip 热更新正式通道**：后续会重新评估平台包安装、升级、回滚和宿主兼容规则，再逐步恢复发布。

### 已知说明

- `1.0.4` 不包含 `1.0.1` 到 `1.0.3` 新增的平台独立包能力。
- 如果已经安装过 `1.0.x` 平台包，本版本会优先恢复宿主旧版功能；平台包相关能力后续会单独清理和重新设计。

---
## [0.26.5] - 2026-06-20

### 新增
- **Codex 模型供应商支持一键批量测试**：模型供应商页面可选择已保存供应商，通过本地网关发起真实对话测试，展示测试协议和模型，并可选择失败或无用供应商，连同关联的 Codex API Key 账号一起删除。
- **Codex 模型供应商支持自定义排序**：供应商卡片现在可按账号总览同类交互手动调整展示顺序。

### 变更
- **Codex 模型供应商测试复用真实使用时的本地网关路径**：Responses 原生供应商通过普通 API Key 账号池测试，Chat Completions 供应商通过 provider gateway 测试，并会把供应商、Key、模型和运行批次等诊断标识传给兼容的上游服务。
- **Codex 绑定与测试流程统一处理 `image_generation` 兼容**：API Key、API 服务和模型供应商的 OAuth 绑定都可对文本对话禁用 `image_generation` 工具；API 服务测试和供应商测试也会临时应用同样的文本过滤，但不会删除生图模型。
- **Codex API 服务默认开启会话亲和**：新的和迁移后的本地网关配置会优先让同一会话稳定路由到同一账号，减少会话内频繁换号带来的风控触发概率，用户后续仍可手动关闭。

### 修复
- **Codex sidecar 流式重试在可重试失败后不再过密**：bootstrap retry 现在会按退避延迟节流，并更清晰地处理无可用认证状态，减少瞬时故障时的密集重试。感谢 @lcpdeb 在 #1268 中的贡献。
- **绑定 OAuth 的 Responses 原生 Codex API Key 账号在禁用 `image_generation` 时会使用 profile 本地网关**：官方 Codex profile 的文本对话会先经过 localhost 完成过滤，Chat Completions 账号仍走实例 provider gateway 分支。
- **Codex 本地网关过滤现在会覆盖 payload override**：文本对话禁用 `image_generation` 时，payload 规则不会再把 hosted image 工具重新加回上游请求。
- **Codex 实例绑定变更不再残留旧 profile sidecar**：profile 从网关供应商切到普通账号、API 服务或另一个供应商时，会先停止旧 sidecar 再应用新绑定。
- **Codex API Key 卡片内仍保留供应商切换入口**：底部重复操作继续移除，但卡片主体里的内联供应商切换入口已恢复，可继续切换已保存供应商。

---
## [0.26.4] - 2026-06-19

### 新增
- **Windows 上更容易选择 Claude Desktop 启动目标**：设置和快速设置现在可扫描 WindowsApps、开始菜单应用和自定义扫描范围，并可选择 Microsoft Store 应用目标或真实 `Claude.exe`。
- **Codex 重置次数信息更清晰**：Codex 账号可展示更完整的可用重置次数、明细和过期时间，用户确认后再执行重置。

### 变更
- **Claude 默认实例与应用多开的启动路径区分更明确**：默认桌面账号可使用官方 Windows 应用目标，应用多开则引导选择真实 `Claude.exe` 路径。

### 修复
- **Windows 上 Claude 启动和路径扫描不再闪出黑色命令行窗口**：解析 Store、WindowsApps 和可执行文件启动目标时，辅助探测会隐藏运行。
- **Windows 应用内更新更少被后台辅助进程阻塞**：重启或更新前会先关闭 Cockpit 相关后台组件，减少 `cockpit-cliproxy.exe` 等文件无法覆盖的问题。

---
## [0.26.3] - 2026-06-19

### 新增
- **Claude 支持更多第三方模型服务**：添加 Claude API 账号时可直接选择常见供应商，系统会自动带入连接信息和模型配置，减少手动填写成本。
- **Claude 第三方模型配置更容易上手**：模型映射会根据可用模型自动生成，用户只需确认真实模型与 Claude 可选模型的对应关系，后续新增模型也能自动补齐。

### 变更
- **Claude 默认账号启动更贴近官方体验**：默认账号切换后会按官方 Claude 的使用方式启动，普通用户无需关心本地配置目录；应用多开仍保持独立管理。
- **Claude 第三方账号信息展示更完整**：账号会保留供应商、模型能力和模型显示信息，账号卡片与模型目录展示更一致。
- **Codex API Key 账号页更清爽**：减少重复的供应商切换入口，卡片操作区在按钮较多或窗口较窄时也能保持稳定。

### 修复
- **Codex 添加 APIKEY.FUN 账号时会带入正确地址**：默认选中时，账号名称和基础地址会同步使用该供应商配置，不再误用 OpenAI 地址。
- **Claude 已登录账号路径失效时更容易恢复**：本地仍有可用登录快照时，账号列表会自动修正路径，减少误报登录态不可用的情况。

---
## [0.26.2] - 2026-06-18

### 修复
- **Codex provider gateway 现在会保留供应商版本根路径**：Base URL 已包含 `/api/coding/paas/v4`、`/api/coding/v3` 或 `/v2/coding` 等版本根路径的 Chat Completions 供应商，现在会直接拼到供应商 endpoint，不再额外插入 `/v1`。
- **Codex 唤醒不再因旧 CLI 缺失而暂停**：唤醒状态和总览可用性现在按官方直连对话运行态判断，不再依赖旧 CLI 探测；保存提示也会以后端实际保存结果为准。
- **仪表盘 Codex API 卡片暗色主题显示正常**：仪表盘中的 Codex API Key 迷你卡片现在使用暗色主题面板，不再继承浅色赞助商渐变背景。

---
## [0.26.1] - 2026-06-18

### 新增
- **Codex 现在显示并支持使用重置次数**：Codex 账号可展示可用重置次数，并在有次数时重置 5 小时额度。
- **应用现在支持启动后自动最小化**：通用设置新增“启动后自动最小化”选项，应用启动后可自动最小化主窗口，并保留 Dock、任务栏和托盘恢复入口。

### 变更
- **Claude 刷新配额改为静默执行**：Claude 登录账号刷新配额时改用本地 cookie 请求 Claude Web API，不再后台打开 Electron helper。

### 修复
- **Codex 重新授权会更新原账号**：失效的 Codex OAuth 账号重新授权时会更新被选中的原账号，不再创建重复账号，并会在可确认身份一致时清理重复记录。
- **修复 Trae 最新版登录流程**：Trae 授权流程已适配当前官方客户端行为，修复近期登录失效问题。
- **GitHub Copilot 登录已适配最新授权流程**：已更新 GitHub Copilot 授权逻辑，修复近期登录失败问题。
- **提升 Codex provider gateway 的工具调用稳定性**：Claude Code 通过 Codex 使用工具时，不再向上游传递未配对的工具调用记录。

---
## [0.26.0] - 2026-06-18

### 新增
- **新增 Claude 平台管理**：Cockpit 现在可以在同一个 Claude 工作区管理 Claude 与 Claude CLI 账号，并在导航、仪表盘、平台布局和悬浮卡片中统一显示为一个 Claude 平台；支持 Claude 登录、Claude Code OAuth/API Key 账号、Claude Gateway 供应商配置、账号身份与额度卡片、APIKEY.FUN 预填，以及 Claude/CLI 各自独立的实例启动流程。
- **Antigravity 现在区分 Desktop 与 IDE 实例管理**：Antigravity 与 Antigravity IDE 使用独立的启动目标、图标、实例存储和 PID 识别，可分别管理两个官方客户端。

### 变更
- **Codex 会话可见性修复保持切号轻量**：账号/API 切换不再内联执行重型修复；手动修复弹框保留修复深度选择、进度反馈和会话级目标选择。
- **账号导入导出与弹框流程更统一**：导出弹框、分组选择、危险操作确认和弹框内错误处理在各平台间更一致地使用预览与确认流程。

---
## [0.25.7] - 2026-06-15

### 新增
- **APIKEY.FUN 现在提供更完整的密钥工作区**：保存的密钥会保留最近一次查询的余额，进入页面时会自动载入第一个已保存密钥，展示用量详情，读取当前密钥可用模型列表，并可预填到 Codex 供应商设置中，但不会直接替用户创建目标账号。
- **Codex 会话管理支持定向复制和恢复流程**：可将选中会话复制到指定实例、移入废纸篓、后续恢复、跨项目全选会话，并可复制会话 ID；目标实例选择顺序也与实例列表保持一致。

### 变更
- **Gemini 额度展示改用 quota summary 分桶**：Gemini 额度刷新会读取 `retrieveUserQuotaSummary`，账号页、首页卡片、托盘和原生菜单可更稳定展示 Gemini 与第三方模型的 5 小时、周额度窗口。感谢 @xdd666t。
- **Codex 会话可见性修复区分轻量与深度路径**：切号后的自动修复只校正官方侧边栏依赖的 `state_5.sqlite` 会话记录；手动“修复可见性”可选择深度修复，用于扫描 rollout、`session_index.jsonl` 与 SQLite 索引并重建官方侧边栏状态。
- **Codex fast service tier 更可靠地映射到 `priority`**：快速档位请求在本地访问、实例启动、Responses payload 转换和 sidecar manifest 链路中会保留预期的 priority 行为。感谢 @lcpdeb。
- **模型供应商用量查询改为 Codex 与 APIKEY.FUN 共用能力**：供应商余额和用量检测现在走统一服务路径，刷新时保留缓存用量，并一致识别不支持的 usage 接口。

### 修复
- **Windows Codex 切号现在会关闭真实运行中的应用**：切换默认账号时，也能匹配通过 Store/默认入口启动、使用官方 app data 目录的 Codex 进程。
- **Windows Codex 启动参数处理更稳健**：Codex 启动时会更防御性地处理空参数列表和 Windows 命令构造。感谢 @lcpdeb。
- **Codex 会话复制和恢复对重复会话更安全**：恢复或复制会话时，已存在的同 ID 会话会按幂等结果处理，不会覆盖不同会话，并会让 session index 元数据与恢复后的 rollout 保持一致。
- **Codex API 服务启动失败诊断更清晰**：sidecar 会输出启动阶段，桌面端等待 ready 的时间也更合理，启动超时错误更容易定位。

---
## [0.25.6] - 2026-06-09

### 新增
- **Codex API 服务现提供更完整的协议兼容入口**：同一个本地服务可提供 OpenAI Chat 与 Responses、Anthropic Messages 与 token 统计、Gemini 模型/生成/token 统计，以及 Ollama 模型/对话接口；Chat Completions 后端账号也支持 provider gateway 协议转换。
- **Codex API 服务现展示协议连接示例**：API 服务页面新增可复制的 OpenAI、Responses、Anthropic、Gemini 与 Ollama 环境变量片段，并标出支持的模型目录入口。

### 变更
- **Codex 大账号量删除改为轻量路径**：删除账号只移除账号记录和 API 服务主账号池条目，不再扫描剩余账号、清理 API 服务深层引用或重载网关。
- **Codex 批量文件导入默认不检测账号额度**：文件导入会先解析并展示可选择账号列表，默认跳过额度检测并可通过开关恢复检测，导入选中账号的原有交互保持一致。
- **Codex 账号批量操作可作用于全部匹配结果**：全选当前页后可显式选择当前筛选条件下的所有账号，再执行删除或移动分组。

### 修复
- **Codex Chat Completions 协议供应商可重新通过实例专属 provider gateway 启动**：provider gateway 账号现使用独立资格校验，同时全局 API 服务普通账号池仍会继续拦截 Chat Completions API Key 账号。
- **Codex 配额刷新失败后也会更新账号列表状态**：当 usage 请求写入 token 已失效等配额错误时，即使刷新操作返回失败，也会重新拉取账号列表和当前账号状态。
- **Windows Antigravity 快捷方式启动能更可靠地解析真实应用进程**：通过固定快捷方式启动时会隐藏辅助控制台输出，并短暂等待实际 Antigravity PID，不再只返回临时 `cmd` 进程。
- **Windows Antigravity 账号切换和自动启动不再出现重复任务栏图标**：通过受管快捷方式启动时会避免在切号或自动启动过程中留下额外的任务栏入口。

---
## [0.25.5] - 2026-06-08

### 变更
- **Antigravity IDE 与 Antigravity 切号现保留官方 OAuth 元数据**：OAuth 导入、刷新、本地 IDE 登录态注入、账号记录和官方 Language Server 唤醒链路都会保留 OAuth client key 与 `id_token`，Antigravity IDE 本地状态也会基于同一组 token 元数据写入 `userStatus` 和企业项目偏好。
- **Antigravity 桌面版切号按客户端版本只走一条认证写入路径**：Antigravity 2.0+ 只写系统凭据，旧版 Desktop 继续写 SQLite state 数据库，避免切号时混写两套凭据。

### 新增
- **Codex 默认账号切换可在 Windows 上同步写入 WSL**：设置和快速设置新增 WSL Codex 目录配置；切换默认账号时会把所选账号的 `auth.json` 与 `config.toml` 投影写入该目录，包含绑定 OAuth 的 API Key 账号。

### 修复
- **Antigravity 从企业账号切到非企业账号时会清理旧企业偏好**：本地 IDE 状态会移除上一账号遗留的企业项目偏好，减少非企业账号被旧项目状态影响。
- **Windows WSL 和代理探测不再闪出控制台窗口**：WSL 网络前缀检测和 Windows 注册表代理读取会以隐藏控制台方式启动辅助子进程。

---
## [0.25.4] - 2026-06-08

### 新增
- **WebDAV 与本地备份保留天数可分别配置**：WebDAV 备份清理可使用独立保留策略，不再与本地备份共用同一个保留天数。

### 变更
- **Codex API 服务账号池变更不再等待网关重载后才返回**：保存 API 服务成员、删除账号后清理账号池时，会先更新本地状态并触发一次后台网关重载，让大账号量场景下的添加和删除流程保持响应。
- **Codex 大账号选择弹框改为分页展示**：API 服务成员选择弹框和 Codex 唤醒账号选择弹框现在按页展示账号，降低 1000+ 账号时的一次性渲染压力。
- **Codex 账号页的大列表处理更聚焦**：保存 API 服务成员时复用当前页面已有账号快照，不再额外读取一次全量账号；TEAM 账号资料补全也只处理当前分页。
- **APIKEY.FUN 展示在暗色主题下更清晰**：中转站文案调整为“Cockpit 官方合作中转站”，并为 APIKEY.FUN 页面补充面板、输入框、按钮、卡片、消息和密钥行的暗色主题样式。

### 修复
- **删除 Codex 账号时会完整清理 API 服务引用**：账号池、限定范围 API Key、自定义路由规则、账号模型规则、运行时缓存、响应亲和、冷却状态和绑定 OAuth 引用都会随账号删除同步移除。
- **Codex API 服务 sidecar 不再因单纯额度变化反复重启**：sidecar 指纹会忽略易变的剩余额度字段，同时继续识别真实的路由和账号配置变化。
- **Codex API 服务不再允许 Chat Completions API Key 账号加入普通账号池**：需要实例专属 provider gateway 的账号不再可选入全局 API 服务账号池，成员选择弹框会显示明确的不支持状态。
- **Codex API 服务在大账号量和大请求场景下更稳定**：macOS/Linux 启动时会提升进程文件句柄软限制，声明过大的 HTTP 请求体会在读取前被拒绝，sidecar 也能把 macOS/Windows 系统代理解析为显式上游代理地址。
- **CLIProxyAPI sidecar 会保留 manifest 模型的 Codex 思考强度**：模型注册表会继承 Codex 模型及别名的静态 thinking 能力，让 `reasoning.effort = high` 这类请求在 sidecar 转换路径中继续生效。
- **恢复备份不再覆盖无关配置字段**：导入和恢复流程会保留恢复范围之外的已有配置值。
- **MFA 备份字段在备份传输中处理更安全**：备份导入/导出避免对 MFA 备份字段做不安全的动态字段处理，并同步补齐相关翻译键。
- **WebDAV 服务地址输入框与其他设置项宽度对齐**：WebDAV 地址字段现在使用与相邻设置控件一致的宽度表现。
- **Windows runner 上的 PR 构建更可靠**：PR 构建改用独立的 Tauri CI 配置文件，不再依赖容易被 Windows shell 误解析的内联 JSON 参数。

---
## [0.25.3] - 2026-06-07

### 修复
- **Codex Chat Completions 供应商改为实例级独立本地网关**：配置为 Chat Completions 的 API Key 账号会为目标 Codex profile 启动专属 provider gateway，并使用独立本地端口，避免与全局 API 服务网关或其他 Codex 实例互相冲突。
- **Codex 默认实例进程匹配对齐官方客户端启动形态**：默认桌面实例识别不再要求 `CODEX_HOME` 或受管 profile 目录，提升官方默认实例的启动状态、停止行为、PID 跟踪和窗口定位准确性。
- **Codex config.toml 清理不再误删用户管理的供应商配置**：Cockpit 现在只移除自身写入的 provider gateway 模型目录和模型覆盖，保留外部 `model_catalog_json`、自定义 provider 以及其他用户配置。
- **Windows provider gateway 后台 sidecar 不再弹出可见控制台窗口**：Codex 供应商网关启动的后台 sidecar 会继续使用隐藏控制台窗口的启动方式。

---
## [0.25.2] - 2026-06-06

### 新增
- **Codex Chat Completions 供应商现支持切号后直接启动**：配置为 Chat Completions 的 API Key 账号，包括常见国产模型供应商，切换账号时会自动启用本地供应商网关、写入模型目录，并选中对应供应商模型。
- **Codex API Key 账号重新支持编辑**：账号卡片和账号列表恢复已保存 API Key 账号的编辑入口，可直接修改密钥、Base URL、协议、模型目录、视觉能力映射和图片路由模型，无需删除后重建。
- **Codex 批量导入体验升级**：导入多个 JSON 文件时会逐条解析并检查账号，实时展示进度、统计和扁平账号列表；支持取消后继续扫描、按全部/正常账号快速选择，并允许用户手动勾选异常账号后再导入。
- **Codex 供应商网关现支持显式图片路由模型**：供应商可配置默认图片路由模型，当所选模型不支持图片时，带图片的请求会改用可处理图片的模型。
- **Codex 默认实例启动在 macOS 和 Windows 上更可靠**：默认 Codex 启动会优先使用平台应用入口，更准确地探测启动后的进程，并在系统入口不可用时回退到可执行文件路径。

### 变更
- **Codex 供应商图片输入处理更可预期**：未配置路由模型且当前模型不支持图片时会返回 `unsupported_image_input`；配置路由模型后，图片请求会保留原始图片内容并转发到路由后的模型。
- **Codex 模型注入更收敛、影响更小**：注入器现在只针对指定 Statsig 配置 ID `107580212`，移除大范围对象图遍历，并用注入器版本 `2` 标识本次简化后的行为。
- **Codex 供应商管理更易浏览**：供应商卡片使用更简洁的标签，供应商设置里的视觉模型和路由模型提示也更清晰。
- **原始侧边栏间距更紧凑**：胶囊侧边栏缩小内边距与菜单项间距，降低原始布局的空旷感。

---
## [0.25.1] - 2026-06-06

### 变更
- **Codex 模型供应商切换体验更稳定**：切换模型供应商、API Key 账号或普通账号时，会更及时地应用到当前 Codex 配置，并在需要时自动修复历史会话显示，减少切换后会话突然不可见的情况。
- **Codex 模型供应商会保留用户原来的模型选择**：从第三方模型供应商切回普通账号后，会恢复切换前的官方模型选择，不再容易停留在上一个供应商模型上。

### 修复
- **修复 Windows 上部分 Codex 模型供应商启动失败的问题**：Windows Store 版或受保护安装路径下启动 Codex 时，会更可靠地带上实例目录、运行参数和环境配置。
- **修复第三方模型在本地网关中被误判为不可用的问题**：例如 `deepseek-v4-pro` 这类已配置到供应商模型目录的模型，现在不会再因为本地校验漏读而提示“不在当前 API Key 的可用模型范围内”。
- **修复模型供应商协议配置没有完整跟随账号保存的问题**：添加、编辑和快速切换供应商时，会保留 Responses 原生或 Chat Completions 的选择，让后续启动方式与界面配置一致。
- **修复 Codex 内模型列表偶尔没有及时显示供应商模型的问题**：模型目录写入较慢或 Codex 页面加载较早时，会等待并补充模型列表，减少切换后仍只看到默认模型的情况。

---
## [0.25.0] - 2026-06-06

### 新增
- **Codex 模型供应商现支持完整管理工作流**：Codex 模型供应商页新增单供应商多 API Key、可搜索的 API Key 与实例选择弹框、供应商搜索/筛选/排序、批量选择与删除、供应商服务面板、OAuth 绑定，以及与账号页卡片交互对齐的快速启用操作。
- **Codex 第三方 API Key 额度查询现支持 `new-api` 与兼容的第三方用量接口**：Cockpit 会探测支持的额度接口，缓存已识别的供应商类型，保留历史额度数据，跟随现有配额刷新策略，并在账号卡片、首页卡片、模型供应商卡片、服务面板和 macOS 菜单栏中按供应商类型展示核心字段。
- **Codex 供应商协议选择改为显式配置**：供应商添加默认使用 Responses 原生模式，仅已知 Chat Completions 供应商默认选择 Chat Completions；界面提供带说明的样式化协议选择器，并且只有 Chat Completions 供应商会走本地网关。
- **WebDAV 备份同步**：设置页新增 WebDAV 备份同步配置，并补齐服务调用、翻译和数据传输支持，可用于同步 Cockpit 备份数据。感谢 @xdd666t。
- **Codex 唤醒与会话修复吸收社区 PR 改进**：唤醒请求现在会注入官方 `StartCascadeRequest.source` 字段，Codex 可见性修复会在修复前协调 `session_index.jsonl`。感谢 @Slone123c 和 @andrew05060414。

### 变更
- **Codex 模型供应商现可接入 `deepseek-v4-pro` 等国产 Chat Completions 模型**：Responses 原生供应商保持直连，Chat Completions 供应商通过本地网关完成协议转换，并且模型目录与图片输入等网关相关配置只在选择该协议时显示。
- **Codex 模型供应商卡片与服务面板复用账号页配额展示风格**：供应商卡片会保留历史额度数据，提供手动刷新入口，按 `new-api` 与兼容的第三方用量接口 分别展示关键字段，并把供应商详情收敛到单个可滚动服务面板中。
- **Codex Linux OAuth 登录更稳定**：OAuth 回调处理避免重复完成，改善 Linux 登录流程。

### 修复
- **Codex 模型供应商 OAuth 绑定现在会在启用供应商时生效**：模型供应商的 OAuth 绑定会同步到实际用于启动的 API Key 账号，与账号页行为保持一致。
- **通过官方 Language Server 执行 Codex 唤醒不再因缺少请求来源失败**：唤醒请求现在会注入上游服务需要的官方 `StartCascadeRequest.source` 字段。感谢 @Slone123c。
- **Codex 会话可见性修复现在会先协调 `session_index.jsonl`**：修复流程会更新 session index，让隐藏或过期会话能够更可靠地修复。感谢 @andrew05060414。

---
## [0.24.12] - 2026-06-03

### 新增
- **Codex API 服务现更贴近官方 Codex 客户端流量行为**：Sidecar 请求增强了客户端指纹、reasoning/signature replay、清理后的请求签名，以及 Responses/WebSocket 处理；Legacy/WebSocket 网关也会补齐 Codex client metadata、turn metadata，并清理非法 reasoning signature，让账号池请求更接近官方客户端流程。
- **Codex 唤醒任务现支持执行模式**：每个 Codex 唤醒任务可选择直接执行，或在执行前要求确认并设置确认超时时间。感谢 @Ac-spider。

### 变更
- **Codex API 服务错误现保留更完整的诊断信息**：本地 API 服务测试、请求日志与上游失败会保留更完整的错误详情，便于区分鉴权失败、额度失败、代理问题和上游响应异常。
- **Codex API 服务账号池健康状态不再把单纯额度刷新失败当作异常账号**：非鉴权类额度刷新失败不会再按 401 类认证失败处理，减少不必要的账号排除。
- **Codex API 服务网关兼容性现覆盖 Legacy、Sidecar 与 WebSocket 路径**：路由、用量捕获、图片处理、reasoning 输出和流式完成行为会在维护中的多网关之间保持一致，而不是只偏向单一路径。
- **账号级刷新设置现与平台级刷新控件保持一致**：账号覆盖项使用与平台默认值相同的预设集合，并支持自定义分钟数，不再提供不一致的 30/60 分钟预设。感谢 @Ac-spider。
- **Windows Antigravity Desktop 版本检测更可靠**：可执行文件元数据探测改为通过进程环境传递目标路径，增加卸载注册表 `DisplayVersion` 兜底，并在选择 Desktop 认证模式前复用缓存版本信息。感谢 @insane66613。

### 修复
- **Codex API 服务认证投影不再为 API Key 绑定写出无效 OAuth 认证文件**：API Key 账号绑定到缺少 `id_token` 的 OAuth 快照时，会保留 API Key auth 形态，而不是生成无效的 OAuth `auth.json`。感谢 @luoyanglang。
- **外部导入 Deep Link 不再把可执行文件名当作导入参数**：single-instance 和 startup 导入处理会跳过 `argv0`，避免误导性诊断和 WSL 导入处理失败。感谢 @Disaster-Terminator。
- **Dashboard Antigravity 配额卡片现优先展示分组配额数据，再回退到规范模型**：仅能通过 display group 映射到配额的账号不再显示为“暂无数据”。感谢 @Hao-Wu。
- **Codex 唤醒任务执行模式控件现使用标准表单样式**：执行模式下拉框与唤醒任务表单里的其它控件保持一致的高度、内边距、边框、焦点态和字体。
- **Codex 更新后启动路径失效时会自动重探测并写回路径**：保存的 Codex 启动路径不可用时，启动链路会重新检测当前安装位置并更新配置，减少升级后需要手动修路径的情况。

---
## [0.24.11] - 2026-06-01

### 新增
- **Codex API 服务账号池现支持账号级禁用模型规则**：每个账号可配置禁用模型、批量应用规则，并让 Legacy、WebSocket 与 Sidecar 调度避开无法处理目标模型的账号。
- **Codex 唤醒任务现改为官方直连对话**：唤醒会通过所选 OAuth 账号直接请求官方 Codex 对话，无需 Codex CLI 或本地 API 服务处于运行状态，并沿用已保存的上游代理和超时配置，解析官方流式响应后以官方直连结果展示。

### 变更
- **Codex API 服务账号池控件视觉更统一**：Codex API/Cockpit API 文案、调度选项、复选框、表单控件高度和字体排版现使用更协调的布局。
- **Codex OAuth 绑定现允许任意带 `refresh_token` 的 OAuth 账号**：绑定筛选不再要求账号命中正常账号快捷过滤，绑定说明也与实际可选规则一致。
- **Codex 启动在切换启动凭据时会先修复会话可见性**：默认实例与受管实例在涉及启动凭据切换时，会先执行会话可见性修复再启动。

### 修复
- **Codex config.toml 受管写入会保留更多用户配置**：API 账号切换不再重建整个模型供应商表，API 服务接管恢复会保留当前插件设置，并在写入当前配置时自动压缩连续空行。
- **Windows Antigravity 本地账号导入现读取当前系统凭据路径**：本地导入会使用 Windows Credential Manager 中的 `gemini:antigravity` 凭据，并复用 refresh-token 导入流程；非 Windows 平台继续使用 state 数据库路径。

---
## [0.24.10] - 2026-05-31

### 新增
- **Codex API 服务测试现使用内置流式对话框**：API 服务测试操作会打开独立对话弹框，通过本地服务发起真实 `/v1/chat/completions` 请求，并将 assistant 输出流式回显到弹框中，不再依赖 Codex CLI 执行。
- **Codex API 服务卡片现可快速查看账号池健康**：账号卡片与快速配置面板会汇总可用、异常和冷却账号，并与额度池统计分开展示。
- **Codex 多实例会话记录新增手动与自动同步设置面板**：Codex 实例页新增记录同步设置弹框，保留手动全量同步，并可在所有 Codex 实例停止后自动合并本地会话记录。
- **Codex macOS/Windows 多实例启动现适配最新版 Codex App 运行方式**：macOS 与 Windows 上的受管 Codex 实例会同时写入 `CODEX_ELECTRON_USER_DATA_PATH` 与 `--user-data-dir`，让每个 `CODEX_HOME` 使用稳定且隔离的 Electron App 数据目录。
- **macOS App 包现包含显式 Info.plist 覆盖**：打包产物使用 Cockpit Tools 显示名称，并将 `LSRequiresCarbon` 设为 false。
- **唤醒任务现支持可选确认模式**：Codex 定时唤醒任务可先发送通知，并仅在用户于超时时间内确认后执行，便于在唤醒前确认 VPN 或代理环境已就绪。感谢 @Ac-spider。
- **账号现可单独覆盖自动刷新间隔**：账号级刷新设置可覆盖平台默认值，或对指定账号禁用自动刷新；未单独设置的账号继续继承平台默认配置。感谢 @Ac-spider。

### 变更
- **Codex API 服务调度现跳过已知异常账号**：连续出现阻断类鉴权、账号准备、Free 账号限制或额度失败的账号会从旧网关路由和 Sidecar 启动 manifest 中排除，优先使用健康账号。
- **Codex API 服务诊断现改为直接请求本地网关**：服务测试通过 Cockpit 的 Tauri 后端调用本地 OpenAI 兼容端点，避免 Codex CLI 特有行为，同时保留本地网关、API Key、模型和上游响应校验。
- **Codex OAuth 绑定现只允许带 `refresh_token` 的 OAuth 账号**：API Key 账号绑定与 Codex API 服务绑定都会按 `refresh_token` 过滤和校验，API 服务状态清理时也会移除不符合条件的旧绑定。
- **Codex API 服务客户端 Base URL 主机现可配置**：可选择 `localhost` 或 `127.0.0.1` 写入 Codex Provider 并复制给客户端，不改变服务监听地址。
- **添加账号弹框不再因点击遮罩而关闭**：各平台添加账号弹框仅能通过明确的关闭/返回操作或 Esc 关闭，避免误触中断填写。
- **Codex API 服务账号行更靠前展示 Token 用量**：账号级统计会在请求结果详情旁展示紧凑 Token 用量，旧本地访问账号表格也将统计列前置到配额列之前。
- **实例工具栏操作改为紧凑图标按钮**：新建、全部启动、全部关闭、刷新与 Codex 同步设置操作统一为带无障碍标签的图标按钮。
- **Codex 默认实例在切号和启用 API 服务后的重启速度更快**：当 profile 已由上游流程准备完成时，Cockpit 会跳过重复的绑定账号注入与启动前空闲会话同步，并在 Windows 上复用已缓存的 Store AppUserModelId 检测结果，优先使用基于 PID 的快速关闭/启动探测并记录阶段耗时。
- **`npm run tauri` 现会在启动 Tauri 前准备 Windows 构建工具链**：包装脚本仍会先执行版本同步；在 Windows 上会加载 Visual Studio Build Tools 环境和 Go 二进制路径，再调用本地 Tauri CLI；当工具链入口不可用时会回退到当前 shell 环境。

### 修复
- **Tauri 启动不再因 notification 插件配置失败**：应用配置不再向 `plugins.notification` 传入无效对象，避免应用初始化阶段 panic。
- **Antigravity Windows 账号切换现可容忍版本检测失败**：当无法检测已安装 Antigravity 版本时会安全回退，并同时尝试系统凭据与旧版 SQLite 状态数据库两条注入路径；仅在两者都失败时才报错。感谢 @xdd666t。
- **Antigravity Windows 版本检测现通过 PowerShell 参数传递可执行文件路径**：避免路径转义问题，保留 UTF-8 JSON 输出，并继续隐藏启动时的控制台窗口。
- **Codex API 服务网关探测不再重复拼接 `/v1` 路径**：fallback 健康检查会保留已包含 `/v1` 的 Base URL，避免本地 API 服务诊断误报 `endpoint not supported`。感谢 @wjh4sg。
- **Windows Antigravity 2.0 本地数据目录与进程识别现兼容 `Antigravity.exe` 安装**：本地导入、默认实例注入、切号、启动与 PID 匹配会优先使用 `%APPDATA%\Antigravity` 和 `Programs\Antigravity` 布局，并继续回退兼容 `Antigravity IDE`。感谢 @li6535202。
- **Antigravity 安装版本检测现覆盖常见 Linux 安装目录**：Linux 检测会纳入 Antigravity 与 Antigravity IDE 在 `/usr/share` 和 `/opt` 下的安装路径。感谢 @vadbes46。
- **Windows Codex 多实例共享存储不再依赖符号链接权限**：共享目录现使用目录联接，共享文件会复制到实例 profile，并且同步时可识别已有的 reparse-point 目录链接。
- **Windows Codex 共享目录联接创建更可靠**：Cockpit 现在会优先通过 PowerShell `New-Item -ItemType Junction` 创建目录联接，失败后再回退到带引号的 `mklink /J` 命令；创建失败时会同时报告两条命令的结果以及源路径和目标路径。
- **Windows Codex 默认实例检测现更可靠地匹配当前 App 数据目录结构**：默认 App 用户数据路径会识别 `%APPDATA%\Codex\web\Codex`，主进程匹配时会过滤 helper/resource Codex 进程，并避免把 Store 入口复用的既有实例误判为新启动进程。
- **Codex 受管进程关闭现会确认目标 PID 已实际退出**：优雅关闭和强制关闭流程会复查原始受管 PID 集合；若仍有进程存活，会返回明确的手动关闭错误，不再静默报告成功。

---
## [0.24.9] - 2026-05-26

### 新增
- **CLIProxyAPI sidecar 现支持 xAI 账号与 executor 路由**：已加入 xAI OAuth、token 刷新、模型思考配置、executor 绑定和相关服务测试，使 xAI 账号可进入 sidecar 账号池参与调度。
- **Codex API 服务 sidecar 现暴露 OpenAI 兼容图片与视频端点**：`/v1/images/generations`、`/v1/images/edits` 与视频处理器会通过 Codex Responses 工具链转发，并支持流式输出、multipart 图片输入、响应格式转换和用量捕获。
- **CLIProxyAPI sidecar 现包含 Codex 客户端模型目录生成能力**：sidecar 可拉取 Codex client models，内置生成后的 Codex 模型目录，并与内置模型定义一起使用。
- **Home relay 模式现支持集群发现与 mTLS 注册**：Home JWT 注册可申请并校验证书，配置 TLS Redis 客户端，发现集群节点，并在 Home 目标不健康时切换到更合适的节点。
- **Codex API 服务用量统计现区分客户端取消与流未完成结果**：总览、账号行与请求摘要会分别展示成功、失败、取消和流未完成数量。
- **Codex API 服务现支持配置超时与重试参数**：完整 API 服务页新增高级设置，可调整 Sidecar 流式超时、图片流超时、打开尝试次数、连接保活、启动重试、旧网关请求读取/上游连接/流式超时、WebSocket 超时、上游发送重试和单账号短重试，并内置长等待/短等待方案与自定义方案保存。

### 变更
- **Codex 账号 API provider 默认值现优先使用 OpenAI Official**：Cockpit API 预设从常规预设列表中隐藏，但已有 Cockpit API Base URL 仍会识别为 Cockpit 管理的自定义 provider。
- **CLIProxyAPI sidecar 请求处理增强了元数据、日志与 auth file 管理**：请求元数据、响应包装、auth file project ID、部分字段更新、Redis queue 处理和清理后的请求日志均补充了更完整的实现与测试。
- **Codex API 服务流式处理现读取运行时超时配置**：Sidecar 与旧网关会从已保存的 API 服务配置读取流式、WebSocket、重试和连接超时，不再依赖代码中的固定值。
- **Codex 同步会话元数据重建现改为 best effort**：project index 修复在元数据重建失败时仍会继续，并把会话可见性更新限制在可用数据范围内。感谢 @OvOYu。

### 修复
- **Codex 本地访问绑定失败后仍可修改端口**：启动绑定失败后，用户可以继续调整端口，不再被失败状态阻断。感谢 @Disaster-Terminator。
- **Codex 同步会话项目可见性修复更可靠**：会从可用 session 文件和官方 App 元数据重建同步线程元数据，并且不会因为非关键重建失败而中断。感谢 @OvOYu。
- **Codex 切号前现会刷新本地账号列表**：当目标账号已从本地存储消失时，会拒绝过期选择并显示明确提示。
- **Codex API 服务现将上游流未完成与普通失败分开分类**：legacy 与 sidecar 中的断流、incomplete EOF、缺少完成事件等错误会迁移并统计为 `stream_incomplete`。
- **Trae 账号认证存储现正确处理 iCube 密文记录**：共享 core 与 Tauri 模块都会按匹配的 cipher storage 路径读写加密认证记录。感谢 @wuhua111。
- **Fork PR 构建不再要求不可用的签名密钥**：build matrix 仅在所需密钥存在时应用签名配置。感谢 @OvOYu。

---
## [0.24.8] - 2026-05-25

### 新增
- **Codex API 服务现支持 Sidecar 与 Legacy 网关模式切换**：可在账号卡片和完整 API 服务页切换网关模式，请求日志会记录并按模式筛选，日志也会以 `[sidecar]` 或 `[legacy]` 标记来源，便于定位问题。
- **Codex API 服务新增调试日志开关**：开启后会记录 legacy 网关请求阶段、sidecar executor trace、上游耗时、已选账号、流式完成状态和超时诊断，同时保留常规请求日志。
- **Codex API 服务两种网关模式均支持隐藏的 `codex-auto-review` 审查模型**：Sidecar 与 Legacy 网关都会在本地 `/v1/models` 暴露该内部审查模型，在 Codex 客户端模型目录中标记为隐藏，并原样转发 `/v1/responses` 审查请求，避免 Codex 自动审批审查在本地模型策略校验阶段失败。
- **Codex API 服务现会在账号卡片引导用户切换网关**：首次显示不透明引导浮层，指向账号卡片的新旧网关选择器，同时不再把切换入口放回快速配置弹框。

### 变更
- **Codex API 服务现使用 `localhost` 写入本地客户端 Base URL**：生成的 Codex provider 配置改为 `http://localhost:<port>/v1`，不再使用 `127.0.0.1`，降低本机代理栈误拦截客户端到 sidecar 回环请求的概率。
- **Cockpit 启动的 Codex 进程现注入受管本机代理绕过设置**：Codex CLI 与官方 app-server 启动时会合并继承的 `NO_PROXY` / `no_proxy` 与 Cockpit 管理的回环地址，包括 `127.0.0.1`、`127.0.0.0/8`、`localhost`、`::1` 和 `::1/128`。
- **Sidecar 代理选择现与旧网关优先级对齐**：API 服务代理、Cockpit 全局代理、继承的环境代理与系统/默认代理发现会按旧网关同一套优先级解析。
- **Codex API 服务快速配置弹框现保持配置定位**：新旧网关切换已从弹框移除，完整 API 服务页和账号卡片继续负责网关模式切换。

### 修复
- **Codex API 服务降低了回环请求被本机代理工具误转发的概率**：Cockpit 现在会注入回环地址绕过规则，健康诊断也能识别 Clash/FlyingBird 等本机代理是否拦截了 `localhost` 或 `127.0.0.1` 的 API 服务流量。
- **Sidecar 流式请求在启动和空闲卡住时会更快失败**：首包超时、重试处理、空闲超时、完成状态校验与更清晰诊断可避免首字节前或半截流式响应后的长时间静默挂起。
- **Sidecar 启动跨平台稳定性提升**：Cockpit 会等待 sidecar stdout `ready` 事件，开发构建优先解析本地 sidecar 二进制，Tauri 构建脚本会跟踪 Go sidecar 源码，Windows sidecar 也不再依赖不可靠的父进程 PID 检查退出。
- **旧网关流式与 WebSocket 处理增强了超时和断开行为**：上游连接超时、流式空闲超时、总超时、心跳刷新、broken pipe 分类与首包/完成诊断让长请求更容易恢复和排查。
- **Codex API 服务请求日志现稳定保留网关模式与诊断字段**：数据库迁移会补充网关模式字段和相关索引，完整功能页请求日志可区分 Sidecar 与 Legacy 流量。

---
## [0.24.7] - 2026-05-24

### 新增
- **Codex API 服务现改由内置 CLIProxyAPI sidecar 与 Cockpit relay 运行**：Cockpit Tools 会构建并打包 `cockpit-cliproxy`，根据受管账号和客户端 Key 生成 sidecar 配置、manifest 与认证文件，保持现有 Base URL/API Key 使用方式，并通过 CLIProxyAPI 的 Codex executor 转发 OpenAI 兼容的 Chat Completions、Responses、图片、流式与 CORS 预检请求。
- **Codex API 服务现支持模型价格与估算价值统计**：内置价格预设覆盖包含 `gpt-5.5` 在内的当前 Codex 模型，模型页可编辑自定义 USD / 1M tokens 价格，总览、账号/模型/Key 统计与请求日志会按每次请求保存的价格快照展示估算价值。
- **Codex API 服务请求日志现包含请求级诊断信息**：sidecar 事件会携带稳定请求 ID、已选认证/账号元数据、HTTP 状态、重试详情、清理后的上游错误信息、客户端取消分类与账号调度上下文，便于在界面中追踪失败原因。
- **Codex 账号订阅期限现可手动刷新**：订阅信息缺失或已过期的 OAuth 账号会在卡片与表格视图中显示刷新操作，并在账号记录中保存查询尝试、成功时间、重试窗口和最近错误。
- **Antigravity 2.0 桌面版切号现写入官方系统凭据**：桌面 Antigravity `2.0.0` 及以上版本会把官方 `gemini` / `antigravity` 凭据写入 macOS Keychain、Windows Credential Manager 或 Linux Secret Service，旧版本桌面端继续使用 legacy state 数据库路径。

### 变更
- **Codex API 服务运行时接管现会保留官方 Codex profile 文件**：启用服务前会备份 profile 下的 `auth.json` 与 `config.toml`，再写入受管 `codex_local_access` provider 状态；停用服务时会恢复已备份文件，或只移除 Cockpit 写入的条目。
- **Codex API 服务启用期间现持续保持默认 Codex profile 接管状态**：状态快照会检查默认 profile 的配置/认证接管情况，并在 Base URL 或 API Key 过期时重新接管。
- **Codex API 服务 sidecar 现基于 CLIProxyAPI v7.0.2 使用 Cockpit relay runtime**：Cockpit 负责 HTTP 监听、请求策略、模型策略、用量捕获与本地统计管线，CLIProxyAPI 负责 Codex 认证合成、账号选择、刷新、重试与 executor 行为。
- **Codex API 服务 sidecar 流式响应现统一规范为 OpenAI 兼容 SSE 输出**：流式 Chat Completions 与 Responses 请求会稳定分帧，必要时把 JSON 分片和 `[DONE]` 转成 SSE，过滤 hop-by-hop 与代理专用响应头，本地 CORS 预检行为也与本地网关保持一致。
- **Codex 历史会话可见性修复现同时更新 rollout 元数据与 `state_5.sqlite` thread 记录**：需要时会把 SQLite 数据库纳入备份，无效数据库会跳过并给出明确结果，修复摘要会展示已更新的 SQLite 记录数。
- **Codex 应用多开启动现会识别账号/API 凭据来源变化**：实例在受管账号凭据与 API 凭据之间切换后启动时，会弹出既有的会话可见性修复弹框，并执行同一套跨实例修复流程。
- **Codex API 服务请求日志存储现保留诊断与价格字段**：日志行会保存请求 ID、HTTP 状态、清理后的错误详情、估算 USD 价值，以及本次请求使用的输入/输出/缓存输入价格快照。
- **本地运行时与配置持久化现统一使用原子写入和损坏文件隔离**：配置、公告、实例列表、OAuth pending 文件、唤醒状态/历史/验证、托盘布局、更新状态、指纹、Zed 运行时、Codex API 状态与 Codex API 日志存储会先隔离无效文件，再重建安全默认状态。
- **Antigravity 桌面版切号现会动态识别已安装鉴权模式**：切号前会先检测已安装桌面版版本，仅对低于 `2.0.0` 的版本写入 legacy state 数据库，并让当前桌面版的原生失败原因直接显示在账号页中。

### 修复
- **Codex 历史会话可见性修复更新 rollout 文件时不再改写会话时间顺序**：重写 rollout provider、备份与恢复时会尽量保留原始文件修改时间；若时间恢复失败，该非关键步骤不会阻断修复流程。
- **Codex API 服务流式响应不再泄露不兼容上游响应头或异常分片**：流式 relay 响应会保持单一且预期的 event-stream 内容类型，保留安全上游响应头，移除代理专用响应头，规范化不完整 SSE frame，并以 OpenAI 兼容 SSE 格式输出 `[DONE]`。
- **Codex API 服务默认 profile 接管现可修复过期的本地 Base URL 或 API Key 状态**：服务启用时会检测并重写过期的 `codex_local_access` provider 配置，避免官方 Codex profile 仍指向旧端口或旧 Key。
- **Antigravity 桌面版启动检测现优先使用当前 macOS 可执行文件名**：legacy Antigravity.app 解析会先检查 `Contents/MacOS/Antigravity`，再检查 `Electron`，与当前桌面包结构保持一致。

---
## [0.24.4] - 2026-05-23

### 新增
- **Codex API 服务新增独立管理页**：服务状态、访问地址、客户端 Key、账号池、模型规则、调度选项、健康状态与请求日志现在都可在同一个 Codex API 服务入口中管理。
- **Codex API 服务现支持命名客户端 API Key 与按 Key 设置模型策略**：Key 可创建、改名、停用、重置、删除，并可设置模型前缀、允许模型列表和排除模型列表。
- **Codex API 服务现可桥接官方 Codex 后端与 WebSocket 请求路径**：`/backend-api/codex/responses`、`/backend-api/codex/responses/compact` 与 Responses WebSocket 升级请求都可通过本地受管账号网关转发。
- **Codex API 服务现通过 `gpt-image-2` 暴露图片生成兼容能力**：`/v1/images/generations` 与 `/v1/images/edits` 会映射到 Codex Responses 图片工具，并结合服务级图片模式与账号能力检查。
- **Codex API 服务现记录用量统计与可检索请求日志**：支持按账号、模型和客户端 Key 统计日/周/月/全量用量，并可按模型、账号、Key、请求类型、状态和错误分类筛选日志。
- **开发运行现使用独立 Cockpit Tools Dev 配置**：`npm run tauri:dev` 会以独立 Tauri 标识、数据目录、API 端口和窗口品牌启动开发版应用。

### 变更
- **Codex API 服务弹框现保持快速配置定位，并提供“查看全部功能”入口**：高级统计、请求日志、image_generation 控制与命名 Key 管理统一放到独立页面。
- **Codex API 服务调度现加入会话亲和、可配置重试行为与账号健康跟踪**：连续轮次可保持在同一账号上，冷却中、额度耗尽或图片能力不可用的账号会在下次选号前被跳过。
- **Codex 官方 App 速度选择现写入当前官方 `config.toml` 桌面服务档位键**：“标准”会移除受管档位，“快速”会写入 `priority`，与当前 Codex 客户端落盘位置保持一致。
- **Cockpit 共享数据文件现统一通过同一数据目录解析**：账号分组、设备状态、配置状态与 Codex API 服务状态都会跟随同一配置目录或 profile 专属目录。
- **文档现补充葡萄牙语 README 与 WSL2 Ubuntu 24 构建说明**：项目本地化文档与 Linux 构建指引已与现有中英文文档并列提供。

### 修复
- **Codex 仅 access token 与 session token 导入不再因为缺少 `refresh_token` 被强制要求重新授权**：导入会识别 `session_token`/`sessionToken`，受管投影会保留预期的 `refresh_token` 字段，且无法刷新的账号会跳过主动续期。
- **仪表盘与平台切换现保持 Antigravity/Codex 分组条目一致**：分组卡片会去重，Codex API 服务导航保留在 Codex 分组内，切换器也不再把当前额外页面误判为平台不匹配。

---
## [0.24.3] - 2026-05-21

### 变更
- **紧急修复 Codex 本地 API 服务在未配置显式代理时的路由问题**：API 代理地址、Cockpit 全局代理与环境代理变量仍会按顺序优先使用；服务现在会继续进入 reqwest 的系统代理自动发现，而不是在系统自动代理路径生效前停止请求。
- **Antigravity 已安装版本读取现区分快速徽标读取与完整扫描**：总览徽标会短暂延迟后启动，优先使用可用缓存，并在后台完成更长的扫描，避免版本显示阻塞页面。
- **Codex 套餐徽标现复用账号原始套餐值与共享样式**：账号卡片、摘要与路由视图都会保留后端或本地套餐标签原值，同时通过统一展示路径生成徽标样式。

### 修复
- **Windows Antigravity 2.0 本地数据目录与进程识别现兼容 `Antigravity.exe` 安装**：当官方客户端安装在 `Programs\Antigravity` 且使用 `%APPDATA%\Antigravity` 数据目录时，本地导入、默认实例注入、切号、启动与 PID 匹配会优先使用该布局，并继续回退兼容 `Antigravity IDE`。
- **Antigravity 旧版切号不再因安装版本元数据缺失或无法解析而失败**：已缓存的明确版本仍会阻断 Antigravity `2.0.0` 及以上版本；缺少缓存信息时允许旧版路径继续执行。
- **Codex 自定义路由账号列表现将表头与行内容限制在固定滚动区域内**：弹框主体可正确滚动，套餐徽标在窄布局下也保持稳定尺寸。

---
## [0.24.2] - 2026-05-21

### 修复
- **紧急修复 v0.24.1 后 Codex 本地 API 服务代理路由异常**：API 代理地址为空时会依次回退到 Cockpit 全局代理和显式环境代理变量（`HTTPS_PROXY`、`HTTP_PROXY` 或 `ALL_PROXY`）；没有可用代理地址时，网关会拒绝官方上游请求，避免意外直连官方上游。
- **Codex 本地 API 服务上游失败诊断现标明实际代理来源**：502 诊断与日志会标明使用的是 API 服务代理、Cockpit 全局代理、环境代理或缺少代理配置，便于快速修正网络出口。

---
## [0.24.1] - 2026-05-21

### 新增
- **Antigravity 主页面现显示所选目标的已安装版本**：版本徽标会跟随当前 Antigravity 或 Antigravity IDE 目标，便于确认正在管理的本地客户端版本。

### 变更
- **Antigravity 现作为一个分组管理 Antigravity 与 Antigravity IDE 两个目标**：平台管理会保持 Antigravity 分组在首位，分组切换器会决定总览操作、版本读取与切号使用的目标。
- **Antigravity 旧版切号现按安装版本门禁执行**：低于 `2.0.0` 的 Antigravity 继续使用旧版落盘与启动路径；Antigravity `2.0.0` 及以上版本会阻断切号，并引导使用 Antigravity IDE。
- **Codex 本地 API 服务代理配置改为专用 API 代理地址**：服务会校验填写的代理地址，仅将其用于 API 上游请求；地址为空时直连上游。

### 修复
- **Antigravity IDE 路径与版本检测现适配官方重命名后的安装结构**：macOS、Windows 与 Linux 检测会区分旧版 Antigravity 和 Antigravity IDE，并解析正确的应用元数据与可执行文件候选路径。

---
## [0.24.0] - 2026-05-20

### 变更
- **Antigravity 集成已对齐官方 Antigravity IDE 客户端**：默认应用路径、用户数据目录、进程识别、唤醒 Language Server 元数据、README 文案与界面标签统一使用 Antigravity IDE；本地导入与切号也改为读写官方 `antigravityUnifiedStateSync.oauthToken` 状态。
- **MFA 保险箱现抽取共享解析与 TOTP 生成逻辑**：已保存验证码管理与快速取码入口复用同一套密钥解析、去重、历史迁移、刷新倒计时与验证码生成行为。

### 新增
- **Codex 本地 API 服务现可选择上游代理模式**：API 服务设置可在跟随应用全局代理与直连官方上游之间切换，并将所选模式持久化用于网关请求。
- **Codex OAuth 授权现内置 2FA 快速取码入口**：添加账号弹框可展示已保存 MFA 密钥、刷新倒计时与一键复制验证码；重新授权时会显示并可复制目标账号邮箱。

### 修复
- **Antigravity IDE 自动检测现适配官方重命名后的安装位置**：默认应用与 Language Server 解析覆盖 `/Applications/Antigravity IDE.app`、Windows `Antigravity IDE.exe` 和 Linux `antigravity-ide`，并可从旧 macOS 路径配置迁移到当前路径。
- **Antigravity Unified State 写入现保留其他同步条目**：OAuth token 注入只替换 `oauthTokenInfoSentinelKey` 对应行，不再覆盖整个 topic，避免影响其他 sentinel row。

---
## [0.23.11] - 2026-05-19

### 新增
- **Codex 本地 API 服务现支持自定义账号调度**：API 服务集合可选择“自定义”策略，为每个账号设置优先级与权重，批量调整已选账号，并把规范化后的调度规则写入网关选号逻辑。
- **Codex Token 导入现支持 ChatGPT/Codex session JSON**：可导入直接粘贴或包裹在 `session`/`session_json` 字段中的 session JSON，并复用现有 Codex OAuth 凭据导入流程。

### 变更
- **Codex 本地 API 服务上游连接失败现提供更可操作的网络/代理诊断**：网关会记录 502 失败状态，并把网络、代理或 `chatgpt.com` 可访问性问题提示成更清晰的错误信息。

---
## [0.23.10] - 2026-05-18

### 修复
- **Codex CLI 通过本地 API 服务访问时现可稳定使用 Cockpit 管理的 OAuth 账号**：`/v1/responses` 请求会先按 Codex 客户端兼容形状规范化，再转发到现有上游管线。
- **Codex 启动时不再因模型刷新结构不匹配报错**：当 Codex 客户端请求本地 `/v1/models` 时，会返回其期望的模型列表格式。
- **本地 Codex API 服务请求现可绕过 localhost 代理干扰**：`NO_PROXY`/`no_proxy` 会自动合并回环地址，系统代理开启时本地网关仍保持直连。

---
## [0.23.9] - 2026-05-17

### 新增
- **Codex Token 导入现支持仅 accessToken 与常见第三方导出格式**：Codex 导入可读取原始 JWT access token、`accessToken`/`access_token` 字段、camelCase token JSON、逐行 Token 输入，以及常见第三方导出 JSON 中的 OpenAI OAuth 账号。
- **macOS 菜单栏图标样式现可配置**：设置页可在系统单色状态图标和原彩色 App 图标之间切换；保存设置或导入用户配置变化后，会即时应用所选样式。

### 变更
- **Codex API Key 切号现写入官方运行时 provider 状态**：API Key 账号会将所选供应商写入受管 `codex_local_access` provider，并把 bearer token 写入 `config.toml`，同时保留供应商身份配置并避免残留 `openai_base_url` 状态。
- **Codex OAuth 导入现从 access token 保留更多身份元数据**：仅 accessToken 导入会在 claim 可用时提取邮箱、用户 ID、套餐、账号 ID、组织 ID 与订阅到期时间。

### 修复
- **macOS 打包版本现可正常显示单色菜单栏图标**：使用前会将 template 托盘图标规范化到菜单栏尺寸，并在托盘创建后再次应用 template 标记。
- **Codex 切回内置 OpenAI 时现会清理受管 API Key 运行时 provider 状态**：切回内置路径会移除 Cockpit 管理的 provider/token 条目，同时保留无关的手动 provider。
- **Cursor 额度徽标在 70%+ 用量时现使用预期的中档样式**：额度指示不再在达到临界范围前提前使用警告样式。

---
## [0.23.8] - 2026-05-17

### 新增
- **Codex OAuth 绑定弹框现可直接解除绑定**：API Key 账号与本地 API 服务在已绑定 OAuth 账号时，会展示明确的解除绑定操作。

### 变更
- **Codex API Key 账号与本地 API 服务现将 OAuth 绑定作为可选项**：未绑定时继续按原 API Key 流程运行；绑定后则继续使用所选 OAuth 登录态，并叠加对应 provider 配置。
- **Codex OAuth 绑定说明已对齐可选绑定行为**：绑定弹框会说明未绑定和已绑定两条运行路径，不再把 OAuth 绑定描述为必选前置条件。

---
## [0.23.7] - 2026-05-16

### 新增
- **Windows 上 Gemini 默认账号切换现可同步到 WSL 凭证目录**：切换默认 Gemini 账号时，可将 `oauth_creds.json` 与 `google_accounts.json` 同步到 WSL `~/.gemini`，并清理过期的 `gemini-credentials.json`。
- **账号与工具弹框补齐键盘/返回交互**：多个核心弹框新增 `Esc` 关闭与显式返回操作，优化键盘操作和多层弹框流程。

### 变更
- **Gemini WSL 同步新增用户可控开关（设置页 + 快捷设置）**：新增 `同步 WSL 配置` 选项，默认开启，用于控制切号时是否执行凭证同步。
- **Codex OAuth 绑定账号选择弹框的订阅徽标现与主账号视图样式一致**：绑定弹框中的套餐徽标已复用与 Codex 账号卡片/表格一致的视觉 class 与颜色语义。
- **Homebrew Cask 元数据在 v0.23.6 后已更新**：Cask 的版本与校验信息已刷新到最新打包产物状态。

### 修复
- **Windows 上 GitHub Copilot 切号/导入已支持 VS Code 共享存储路径**：导入与注入会同时读写旧路径 `User/globalStorage/state.vscdb` 和新路径 `.vscode-shared*/sharedStorage/state.vscdb`，优先读取共享存储并回退兼容旧路径，适配混合安装场景。

---
## [0.23.6] - 2026-05-16

### 新增
- **Codex API Key 账号与本地 API 服务现可绑定 OAuth 账号**：基于 API Key 的 Codex 使用会保留所选 OAuth 账号作为登录身份，同时由 API Key 账号或本地 API 服务提供运行时 provider。
- **Codex OAuth 绑定现提供可检索的账号选择器**：绑定弹框支持搜索、套餐/状态筛选、标签筛选、排序、分页，以及更紧凑的单选账号行，便于快速定位账号。

### 变更
- **Codex 本地 API 服务启动和检测前现要求完成 OAuth 绑定**：服务启用与健康检测会使用绑定的 OAuth 登录态，并叠加本地 API 服务的 provider 配置。
- **Codex 账号总览现内联展示 API Key 与本地 API 服务的 OAuth 绑定状态**：账号卡片可直接查看并调整绑定关系，本地 API 服务预览也会保留显示 2 个成员账号。
- **Codex OAuth 绑定弹框已重新设计**：弹框采用更紧凑的布局、内部账号列表滚动区域，以及蓝绿色分层视觉，确保保存操作默认可见。

---
## [0.23.5] - 2026-05-16

### 新增
- **Codex 本地 API 服务现支持带可操作诊断的真实 CLI 健康检测**：API 服务弹框可通过本地网关发起一次真实 Codex CLI 请求，并在结果中展示检测模型、耗时、返回内容，以及失败时的具体定位阶段。
- **Codex 本地 API 服务现可配置访问范围**：新建 API 服务集合默认仅允许本机访问，用户可在服务弹框中明确切换为“仅本机”或“局域网”监听。

### 变更
- **Codex 本地 API 服务状态现按真实可访问范围展示**：账号卡片与 API 服务弹框会显示当前选择的访问范围，不再固定展示“本机/局域网”。
- **Codex 外部导入现会保留 Cockpit API 账号的接口地址设置**：支持的导入链接可携带 API Base URL，导入后的 Codex API Key 账号会自动带上对应供应商配置。
- **Antigravity 悬浮卡片现展示更多额度信息**：Antigravity 账号弹窗最多可显示 3 条额度信息，不再只显示 2 条。

### 修复
- **Codex 本地 API 服务现会在应用更新前释放原端口**：更新重启会先停止进程内网关，再等待原端口可重新绑定；如果无法停止服务，会在更新弹框内提示错误。
- **Codex 切号后本地会话可见性更稳定**：在普通 Codex 账号与 API 服务模式之间切换时，如果底层 provider 变化，会自动修复受影响的本地历史会话可见性。
- **Kiro 账号导入不再把仅共享 AWS profile ARN 的不同账号合并**：账号匹配现会忽略作为用户 ID 的 ARN 值，并按真实用户身份、邮箱或 refresh token 去重。

---
## [0.23.4] - 2026-05-14

### 新增
- **Codex 本地 API 服务现会在可用时提供局域网地址**：账号总览和 API 服务弹框可在本机地址与检测到的内网地址之间切换，并复制所选地址供同一局域网内其他设备使用。

### 变更
- **Codex 本地 API 服务上游请求现跟随应用全局代理设置**：网关会在代理设置变化时重建上游 HTTP 客户端，支持 `no_proxy`，并可使用 SOCKS 代理地址。

### 修复
- **Codex API Key provider 状态现与非 OAuth 本地网关行为一致**：API Key provider 写入时不再声明 OpenAI 授权或 websocket 要求；切回内置 OpenAI 时会移除受管 API Key provider 配置，同时保留无关的手动 provider。
- **Codex 会话可见性修复现可恢复更多隐藏本地会话**：SQLite 修复会把已有首条用户消息的 thread 标记为用户可见，补齐缺失的 `thread_source`，并继续兼容只有 provider 字段的旧数据库结构。

---
## [0.23.3] - 2026-05-13

### 新增
- **Codex 官方 App 速度现可随账号、本地 API 服务和受管实例分别管理**：账号卡片/表格、API 服务卡片以及 Codex 实例列表/表单都可选择“标准 / 快速”，保存所选启动速度，并在切换账号、启用 API 服务和启动受管 App 前写入官方全局状态。

### 变更
- **Codex 默认 App 启动现会先准备真实启动状态再重启**：受管启动可在缺少路径时自动识别 Codex App，按默认 home/进程扫描关闭默认 Codex 进程而不只依赖已保存 PID，并在启动前写入所选速度。
- **macOS Dock 和菜单栏重新打开统一使用共享主窗口恢复链路**：重新打开时会通过同一套后端逻辑恢复、取消隐藏、激活并聚焦主窗口。

### 修复
- **Windows 源码构建在旧调试程序仍运行时不再因替换 exe 失败中断**：Tauri dev/build 会在 Cargo 替换调试二进制前清理过期的 `target\debug\cockpit_tools.exe` 进程。

---
## [0.23.2] - 2026-05-12

### 新增
- **Codex 实例现支持 Windows 启动与进程识别**：Windows 可解析 Codex 路径，按应用用户数据目录识别托管实例进程，并通过 PowerShell、Windows Terminal 或 cmd 打开 Codex CLI 会话。
- **Codex 会话管理现支持把选中会话复制到目标实例**：可将选中会话恢复到指定 Codex 实例，自动跳过目标中已有的同 ID 会话，写入前备份目标文件，并在目标实例运行中时提示可能需要重启后显示。

### 修复
- **Codex API Key 在不同 API 供应商之间切号后会话不再消失**：API Key 账号现统一向 `config.toml` 写入单一运行时 provider，保留所选 base URL 与 Responses wire API；切回内置 OAuth 时会移除该运行时 provider 状态。
- **macOS 上 WebKit LocalStorage WAL 文件不再缺少启动 checkpoint 而持续膨胀**：应用启动时会在后台对 WebKit LocalStorage SQLite 数据库执行 checkpoint，避免 WAL 文件随时间持续堆积。

---
## [0.23.1] - 2026-05-12

### 变更
- **基于主线状态重新发布，用于替换已撤回的 v0.23.0 构建**：本版本保留稳定的 v0.22.22 代码路径，不包含误发布到 v0.23.0 的实验性 PR 集成改动。

---
## [0.22.22] - 2026-05-12

### 新增
- **Codex 模型供应商管理现支持新的供应商预设**：账号与模型供应商流程可识别并管理新增的 API Key 模式供应商选项。

### 移除
- **CodeBuddy CN 每日签到功能已移除**：CodeBuddy CN 账号页签到入口、签到弹框、实例页签到徽标、前端服务调用与桌面命令均已删除。

---
## [0.22.21] - 2026-05-10

### 新增
- **官方 Linux 发布产物已恢复到发布链路**：CI 会构建 Ubuntu x86_64 与 ARM64 目标，发布 AppImage/deb/rpm 更新器元数据，README 安装说明也重新列出 Linux 安装包。
- **Codex 账号现支持独立账号备注字段**：可在账号总览中手动保存账号备注，并随 Codex 账号记录一起落盘。

### 变更
- **Codex 配额刷新网络失败现展示为可重试刷新提示**：请求发送失败会显示更轻量的“刷新失败”徽标与手动重试文案，不再暗示完整配额或授权异常。
- **Codex 账号卡片与表格现内联提供备注编辑入口**：加入 API 服务的账号会在服务徽标旁展示备注操作，每个账号也会在行/卡片操作区提供备注入口。

### 修复
- **Codex 本地 API 服务现可处理上游 `response.done` SSE 完成事件**：chat、image 与 Responses 适配器可读取具名 SSE 事件，捕获包含 cached tokens 在内的用量，并在上游 data 载荷缺少 `type` 字段时仍能转换完成响应。
- **流式 `/v1/responses` 请求现保持透传**：流式请求会继续使用上游流式适配器，不再被转入非流式响应解析路径。

---
## [0.22.20] - 2026-05-06

### 新增
- **Windsurf 账号管理现支持 2026-04+ 新账号使用的 Devin Auth 体系**：邮箱密码登录、`auth1_` token 导入、刷新与实例切号可走 Devin auth1 → session → one-time token → IDE token 链路，并保存 IDE 所需的 Devin account/org ID 与 user-status 数据。
- **Windsurf 账号页默认使用推荐排序**：账号总览新增“按推荐”排序，按本地保存的日/周配额、重置时间和周期结束时间评分，让剩余可用度更高的账号优先展示。
- **备份管理现支持按平台归档与下载**：自动/手动备份会保留可恢复 JSON，并同步生成 ZIP 压缩包，列表展示平台账号数量，支持按平台筛选，以及下载完整 JSON、ZIP 或单个平台 JSON。
- **Codex 本地 API 服务现会在账号总览展示额度池**：API 服务卡片会按订阅档位汇总成员账号，并分别展示 5 小时额度与周额度；档位较多时可打开完整额度池弹框查看。

### 变更
- **Codex 账号读取现兼容更多便携账号文件**：可把便携 token/API-key JSON 详情文件恢复到当前账号模型，并保留 API 供应商、时间戳、账号 ID、组织 ID、套餐与订阅字段。
- **Codex 账号总览会在本地 API 服务启用时把“当前”标识移到 API 服务入口**：该变化仅影响此账号列表页的展示，应用其他位置仍沿用原有当前账号逻辑。
- **Codex 本地 API 服务卡片现与普通账号卡片对齐**：卡片操作栏和悬浮样式跟随普通账号，主体内保留成员预览并在其下方竖排展示额度池统计。
- **Codex 实例账号选择现可识别 API Key 供应商**：API Key 账号在实例配额预览中展示供应商，也可按供应商名称搜索。
- **账号与配置文件写入现统一使用同步原子写入路径**：账号索引、OAuth pending 状态、`config.toml`、分组/同步设置、OpenCode/OpenClaw auth 文件和备份文件都会通过临时文件替换写入，并只从有效备份恢复。
- **配额和 Token 刷新现直接使用主刷新链路**：各平台刷新不再等待隐藏的延迟重试，失败时会更快暴露真实错误。
- **Homebrew Cask 元数据已补齐到 v0.22.19 发布产物**：Cask 版本与 SHA256 指向 0.22.19 universal DMG。

### 修复
- **Windsurf Devin 账号切入实例时会使用更新的 IDE 凭据**：实例启动前会预刷新 Devin 账号，写入稳定的 installation、onboarding、sign-in 与 user 字段，并带上 Devin account/org/protobuf 状态数据，避免启动后显示未登录或出现权限拒绝。
- **账号列表不再因存储临时返回异常空结果而消失**：共享账号 store 在异常空读取时会保留当前缓存账号与当前账号，同时仍允许用户主动删除后的真实空列表。
- **备份恢复与保留清理现一致处理 JSON/ZIP 配对文件**：读取备份时可从损坏或缺失的 JSON 回退到对应压缩包，过期清理也会同时清理 JSON 与 ZIP 备份。

---
## [0.22.19] - 2026-05-05

### 新增
- **Codex 外部账号导入链接现支持远端导入包**：`import_url` 深链参数可拉取 HTTP/HTTPS JSON 导入包、逐个导入账号，并在专用进度弹框展示总数、成功/失败统计与可复制失败项。

### 变更
- **Codex 账号导入后端现统一刷新 OAuth 额度信息**：从本地、JSON 或文件导入后会跳过 API Key 账号并刷新 OAuth 账号配额，再用刷新后的记录更新账号列表与托盘状态。
- **Codex 导入包现支持更多便携 JSON 形态**：远端导入包与粘贴 JSON 导入可读取根数组、字符串包裹载荷、直接 Codex Token 对象，以及每行一个账号对象的 JSON Lines。
- **Codex 便携导出格式现归一 Cockpit Tools JSON**：Cockpit Tools 导出会输出可移植的 Token/API Key JSON，CPA 文档会保留 Token 刷新时间与过期时间元数据。
- **Codex PRO 档位识别现与 CPA 20x 语义对齐**：未显式标记 `prolite` 的 `pro` 账号默认展示为 PRO Max/20x，并在本地 API 服务路由排序中按 20x 档位处理。
- **Codex 会话可见性修复备份现按实例保留最近一次**：执行新一轮修复前会清理旧的会话可见性修复备份目录，避免备份长期堆积。

### 修复
- **Codex OAuth 导入不再因 email 只存在于 OpenAI profile claim 中失败**：解析 `id_token` 时会在缺少顶层 email claim 时读取 `https://api.openai.com/profile.email`。
- **外部导入链接现会执行自动 token 导入请求**：带 `auto_import=true` 的 token/payload 链接会自动提交导入，短时间重复投递的同一导入请求会被忽略。

---
## [0.22.18] - 2026-05-04

### 新增
- **Codex 本地 API 服务现已支持官方生图 API 路径**：本地网关会暴露 `gpt-image-2`，支持 `/v1/images/generations` 与 `/v1/images/edits`，并将图片请求映射为 Codex Responses 的 `image_generation` 工具；普通 Responses/chat 会话也会注入生图工具，让 Codex 官方 imagegen skill 能通过同一个本地 API 服务使用。

### 变更
- **Codex API/账号切换现会自动修复会话可见性**：在 OAuth 账号、API Key 账号与本地 API 服务之间切换时，会展示检测到的来源与目标凭据类型，并在弹框内自动执行可见性修复、展示修复结果，不再需要单独手动点击修复。
- **Codex 额度刷新错误现避免误导为账号异常**：临时额度刷新失败时，会说明只是未能获取最新额度且账号状态不受影响。

### 修复
- **Codex 会话可见性修复与同步不再因无效 state 数据库失败**：遇到无法读取、损坏或结构不完整的 `state_5.sqlite` 时会跳过并在修复摘要中说明，其他有效的 rollout 与 SQLite 记录仍会继续修复或同步。

---
## [0.22.17] - 2026-04-30

### 变更
- **Codex API/账号切换现已分离真实切号与会话可见性修复**：在 OAuth 账号、API Key 账号与本地 API 服务之间切换时，会先完成真实账号切换，再显示后置的“Codex 会话不可见”弹框；弹框内提供显式的“修复可见性”入口、弹框内修复结果展示与“不再提示”选项。

### 修复
- **Codex API 服务启动取消后不再显示会话可见性弹框**：在 API 服务风险提示中点击取消会直接停止启动流程，不再继续展示切换后的修复引导。
- **Codex 切号后端不再自动执行历史会话可见性修复**：普通切号不再等待 rollout/SQLite 修复任务，避免用户只想切换账号时卡在处理中。

---
## [0.22.16] - 2026-04-30

### 变更
- **Codex OAuth Token 管理现改为受保护的官方客户端刷新链路**：刷新请求使用官方 JSON 请求体与 connector scopes；账号刷新前会先读取同账号更新的官方 Keychain/auth 快照；TokenKeeper 按 8 天周期执行受保护保活，确保已轮换的 Token 链先写回，避免继续复用旧 `refresh_token`。
- **WorkBuddy 切号现直接写入共享客户端 auth 文件**：切号、注入与本机导入统一使用 `CodeBuddyExtension/Data/Public/auth/workbuddy-desktop.info`，不再依赖 VS Code `state.vscdb` secret 注入，落盘结构与当前桌面客户端保持一致，也不要求用户先具备 Keychain 加密 secret。
- **GitHub Copilot 账号展示现可区分 PRO+ 高级额度**：套餐徽标、筛选、仪表盘卡片、悬浮卡片、实例徽标与额度展示均识别 PRO+，在拿到精确计数时会以已用/总量展示 premium requests。
- **Trae OAuth 登录现归一应用版本与产品信息检测**：登录上下文可从应用目录或可执行文件路径识别产品信息，授权请求的应用版本最低使用 `3.5.54`，不再回退到过旧的插件/本地版本字段。
- **Codex 账号概览现支持自定义排序与更安全的 API 模式切换**：用户可持久化自定义展示顺序；从 OAuth 切换到 API Key/API 服务时会提示会话可见性影响，并可在本次切换后立即执行一次修复。

### 修复
- **Codex 授权失败现会说明真实的 refresh-token 失败原因**：已复用、过期、被撤销、无效或缺失的 refresh token 会提示重新登录；`unsupported_country_region_territory` 会提示切换网络地区，不再把账号标记为永久需要重新授权。
- **实例后台自动刷新不再打断已打开的实例菜单或弹框**：当行内菜单或实例弹框打开时，后台实例刷新会暂停。

### 移除
- **已移除官方 Linux/Ubuntu 发布支持**：发布工作流不再构建 Ubuntu 安装包，更新器元数据不再要求 Linux AppImage/deb/rpm 资产，官方文档现仅将 macOS 与 Windows 列为受支持桌面平台。

---
## [0.22.15] - 2026-04-29

### 变更
- **Codex 本地 API 服务现已监听本机与局域网接口**：网关会绑定到全部 IPv4 接口，同时应用自身仍使用 `127.0.0.1` 作为基础地址，局域网客户端可直接通过宿主机局域网 IP 连接，不再需要额外配置 Windows `portproxy` 规则。
- **Codex 本地 API 服务现已支持更大的 Codex 客户端请求体**：请求读取上限从 8 MB 提升到 32 MB，以承载转发到上游前更大的代码上下文请求。
- **Codex API Key 账号添加流程现改为仅保存账号**：API Key 导入保存后刷新账号列表，移除独立的“添加并切换”操作，并在配额/订阅位置展示空状态，不再跳转到 OpenAI 用量页。
- **Codex 套餐识别现已支持当前 PRO 档位别名**：`pro-5x` 与 `codex-pro-5x` 会归一为 PRO Lite，`pro-20x` 与 `codex-pro-20x` 会归一为 PRO Max。

---
## [0.22.14] - 2026-04-28

### 新增
- **Codex 本地 API 服务路由现可优先选择订阅更早到期的账号**：账号池路由新增“优先近到期”策略，会读取已保存的订阅到期元数据，并在到期时间相同时继续按订阅档位和剩余配额排序。

### 变更
- **Codex 账号概览不再保留独立的订阅到期筛选**：账号页移除有效期筛选控件，并清理已持久化的该筛选状态，同时保留账号详情中的订阅元数据展示。
- **Codex Plus 账号现已使用独立徽标样式**：账号列表、本地 API 服务成员视图、仪表盘卡片、悬浮卡片与实例徽标可将 Plus 与其他套餐徽标分开展示。

---
## [0.22.13] - 2026-04-27

### 修复
- **Codex 配额刷新不再仅因 `id_token` 过期而强制轮换 OAuth Token**：配额刷新重新以 `access_token` 有效性为主，只在访问 token 过期或配额接口明确返回 token 失效时刷新，避免不必要的刷新导致 401。

### 变更
- **Codex 订阅元数据缺失时改用中性提示**：订阅列、筛选、卡片与悬浮提示改为“订阅信息/有效期”语义，订阅元数据缺失时显示“未获得订阅信息”，不再提示用户重新授权。
- **Codex PRO Lite 与 PRO Max 账号现保持 PRO 筛选并使用独立徽标**：账号列表、本地 API 服务、仪表盘卡片、悬浮卡片与实例徽标可分别展示 `pro_lite` 与 `pro_max` 样式，同时仍归入 PRO 筛选分组。

---
## [0.22.12] - 2026-04-27

### 修复
- **Codex 本地 API 服务端口冲突现可在应用内恢复**：网关重启前会先停止旧监听，端口被占用时展示明确的清理操作，并可清理当前配置的本地端口后重新启动服务。

### 新增
- **Codex 账号列表现已展示订阅到期状态**：OAuth 账号会保存 `chatgpt_subscription_active_until`，并在紧凑视图、卡片视图和表格视图展示到期状态，支持按到期状态筛选/排序，兼容第三方导出也会带上订阅到期信息。
- **GitHub Copilot 账号现已支持从本机 VS Code 导入当前会话**：导入弹框可读取 VS Code 当前 Copilot 绑定的 GitHub 登录名与匹配的 GitHub 认证会话，经官方 GitHub/Copilot API 校验后保存为受管账号。

---
## [0.22.11] - 2026-04-26

### 变更
- **Codex Token 管理现已以 Cockpit 账号中心作为唯一真源**：受管 Codex 工作流在注入前不再自动把未受管的官方 `auth.json` 或 Keychain 快照读回 Cockpit，避免旧本地凭证覆盖账号中心里已刷新的 Token。
- **Codex 受管 CLI 执行现已更可靠地保留轮换后的 refresh token**：同一账号的 Token 刷新、投影写入、官方 CLI 执行与执行后同步会串行处理，并只从 Cockpit 标记过的受管 home 回写，确保轮换后的 `refresh_token` 链在其他受管消费者复用旧值前写回账号中心。
- **Codex API Key 现已默认隐藏敏感内容**：API Key 账号卡片与凭证输入框默认隐藏密钥，仅在用户显式点击时显示；切换账号或受管供应商密钥时会重置显示状态。
- **仪表盘当前账户卡片现已兼顾只管理账号的用户**：当平台已有受管账号但未解析到当前账户时，仪表盘会展示账号数据里的第一个账号，不再让当前账户位置显示为空。
- **原始侧边栏布局现最多支持三个平台入口**：平台布局在原始布局下可选择最多三个侧边栏入口，侧边栏会在“更多平台”前直接展示三个入口。

### 新增
- **仪表盘平台卡片现已支持快捷隐藏**：可直接在仪表盘隐藏平台卡片，并复用“平台布局”里的仪表盘显示设置。
- **Codex 模型预设管理入口更易访问**：Codex 模型供应商管理中可直接打开预设编辑器，减少维护唤醒模型预设的操作步骤。

### 修复
- **Windows 托盘菜单在运行一段时间后不再因刷新卡死**：托盘重建不再额外包一层主线程调度，避免后台账号、额度或布局刷新触发 Tauri 菜单构建时形成主线程互等，菜单点击、页面跳转和恢复窗口保持响应。

---
## [0.22.10] - 2026-04-24

### 变更
- **Windsurf Auth1 账号注入现已与官方客户端 token 语义对齐**：Auth1 链路会把 `devin-session-token$...` 作为本地会话写入的主访问 token，在可用时同步写入 `sessionToken` 与 `authMethod=auth1`，并移除额外 synthetic API key 补拉请求依赖。
- **Windsurf 启动行为现已默认复用现有窗口，不再强制新开窗口**：默认启动命令不再强制 `open -n`；实例启动与默认启动统一跟随应用复用窗口行为。
- **Codex JSON 导出现已在同一弹框支持 CPA 多文档工作流**：CPA 导出可按账号卡片展示，支持逐条保存账号 JSON，也支持选择目录后一键批量下载全部文件。

### 修复
- **导出失败现已在当前导出弹框内直接提示**：复制/保存/打开目录失败会在弹框内固定错误区展示，并在重试、切换预览状态、切换导出格式或关闭弹框时清理旧错误，避免残留重复提示。
- **Windsurf 扩展状态现已为受支持前缀写入兼容迁移 token**：对 `sk-ws-01-`、`devin-session-token$`、`cog_` 令牌会同步写入 `windsurf.pendingApiKeyMigration`，避免启动后反复进入迁移链路。

---
## [0.22.9] - 2026-04-23

### 新增
- **Windsurf 账号登录/导入现已支持 Auth1 账号与 Devin Session Token**：导入时可直接识别 `devin-session-token$...`；邮箱密码登录会自动识别 Firebase / Auth1；Auth1 会话可补齐 synthetic API Key 与套餐快照。
- **日志查看器现已支持切换日志文件并按级别筛选**：弹框可浏览受管的 `app.log` / `codex-api.log` 日志文件，并按 `INFO` / `WARN` / `ERROR` 过滤日志条目。

### 变更
- **Codex 本地 API 服务现已移除手动“速度”档位，并改为跟随上游默认 tier 行为**：弹框不再展示速度选择；请求转发不再注入 `service_tier`；统计范围会记住上次选择。
- **Codex 本地 API 服务在账号池下的流式转发与路由开销已收敛**：`/v1/chat/completions` 流式响应改为边读边转，不再整段缓冲后回放；路由阶段会短暂缓存已准备账号；请求统计改为异步批量落盘。

### 修复
- **Codex 账号注入现已改为以账号中心存储为 Token 真源**：当前账号解析与实例注入不再回读受管本地 auth 快照，避免旧本地状态反向覆盖已刷新的凭据。

---
## [0.22.8] - 2026-04-22

### 新增
- **Codex 本地 API 服务现已新增“速度”选择（标准 / 快速）并支持持久化默认值**：账号页 API 服务弹框可保存默认速度；网关转发 `/v1/responses`（含 chat/completions 转译链路）时在“快速”模式注入 `service_tier: "fast"`，标准模式则不携带该字段。
- **Codex 切号与 API 服务激活后现可联动重启指定宿主应用**：设置页与快捷设置新增“切换 Codex 时重启指定应用”开关及路径选择/输入，切号或激活 API 服务后会按配置路径执行重启。

### 变更
- **本地 API 服务上游重试策略现已支持按重试提示执行并带总预算控制**：对 `429/5xx/timeout` 等瞬时状态会优先读取 `Retry-After`（HTTP 头或上游提示）并结合抖动退避重试，不再仅依赖固定的单账号状态重试。

---
## [0.22.7] - 2026-04-22

### 新增
- **Codex API 服务现已提供 OpenAI 兼容的 `/v1/chat/completions` 入口，并在网关内部转译为官方 Responses 协议**：双向归一化 model 快照别名、tools/tool_choice、response_format 与流式 tool-call 增量，第三方客户端可直接对接本地网关。
- **Codex API 服务管理面板现已展示 `API Port URL` 与可选 `Model ID` 列表**：弹框支持一键复制，并从后端运行态读取模型选项。
- **桌面端启动链路现已新增 `AppRuntimeGuard` 兜底层**：渲染崩溃或 chunk 加载失败时，会在应用内展示错误详情并提供刷新入口。

### 变更
- **Codex API 服务上游转发现已补齐瞬时故障重试策略**：请求发送错误及单账号 5xx/超时状态会执行有限退避重试，429 用量限流继续按模型级冷却处理。
- **Trae 刷新链路现已保护运行中客户端/实例绑定账号**：单账号刷新、批量刷新与 Token Keeper 在命中保护账号时改为“仅额度刷新”，同时继续更新配额/用量快照。
- **Trae 切号与实例启动链路现已加强前后校验**：注入/启动前先刷新账号，启动后执行严格 check-login 并在需要时静默修复；切号时若旧 Trae 进程无法正常关闭将直接中止并提示。
- **Codex 切号后现会统一执行历史会话可见性修复检查**：provider 变化会单独记录，provider 未变化时也会执行一致性检查。

---
## [0.22.6] - 2026-04-21

### 新增
- **外部导入现已覆盖启动期与运行期的 Deep Link 唤起链路**：启动参数、单实例唤起、`deep_link.on_open_url` / `get_current` 以及 macOS `RunEvent::Opened` 现已统一走同一导入处理器，并支持待处理 payload 投递。
- **Codex API 服务成员管理现已新增可持久化的“限制 Free 账号”开关**：集合配置新增 `restrictFreeAccounts`（默认 `true`），需要时可显式放开 Free 套餐账号。

### 变更
- **Codex API 服务账号过滤现已端到端遵循已保存的 Free 限制策略**：保存成员、运行时集合清洗、请求代理候选过滤现统一使用同一规则，不再固定强制屏蔽 Free 套餐。
- **Antigravity 外部导入 token 处理现已在打开添加弹框前自动归一化 OAuth 刷新令牌**：`1//...` 负载会自动包装为 JSON（`{"refresh_token":"..."}`），减少手工转换 token 的步骤。

---
## [0.22.5] - 2026-04-20

### 修复
- **Trae 账号 upsert 现已改为 `user_id` 优先识别，仅在必要时才回退到邮箱**：导入时不再因邮箱相同误合并不同用户，且占位邮箱 `unknown` 不再参与身份匹配。
- **Cursor 套餐徽标归一化现已把 `pro_student` 映射为 `pro`**：学生 Pro 订阅将显示预期的 Pro 徽标，不再暴露原始 membership 文本。

### 新增
- **Codex API 服务在“未启用”状态下切号前现会先弹出启用确认**：账号页操作会显示警告弹框，并支持一键“启用并切号”后继续执行。

### 变更
- **Gemini 默认实例设置现已端到端持久化 `working_dir`**：列表、更新、启动、停止链路都会读取并返回已保存的工作目录，不再固定为空。
- **API 服务激活链路现已不再自动触发历史会话可见性修复**：切换到服务模式时仅执行真实实例配置切换，历史修复改为显式触发流程。

---
## [0.22.4] - 2026-04-19

### 新增
- **设置页现已新增内置“更新记录”查看弹框，并支持按版本下载**：关于区域新增“更新记录”按钮，弹框可直接展示 changelog 历史，并对每个版本提供下载入口。

### 变更
- **更新器后端现已提供结构化发布历史接口（按语言读取本地 changelog）**：新增 `get_release_history` 命令，读取 `CHANGELOG.md` / `CHANGELOG.zh-CN.md` 并解析 `Added/Changed/Fixed/Removed` 分组，支持前端按语言与数量限制展示。
- **Codex 本地 API 服务成员资格现已端到端排除 Free 与 API Key 账号**：后端集合清洗/请求路由与前端选择保存链路统一执行同一规则，且对不支持账号显示不可选标记。
- **Codex 本地 API 服务在首次使用与缺失集合场景下的默认态已收敛**：运行时会在缺失时自动初始化为“停用”集合；总览卡片提供稳定的 Base URL / API Key 占位显示；空状态提示改为启动导向文案。

---
## [0.22.3] - 2026-04-19

### 新增
- **Codex 会话管理器现已支持按需加载会话 Token 使用统计**：展开分组时会读取 rollout `token_count` 事件并显示输入/输出/总 Token，行内提供加载态，后端通过分块逆向读取与元数据缓存避免重复全量扫描。
- **Codex 本地 API 服务相关操作现已在首次启动/切换前展示风险提示**：启动服务或切到服务模式前需显式确认，并可选择本地“我已知晓，不再提示”。

### 变更
- **Codex 快捷配置现已在多个入口统一为预设模式**：快捷设置、模型供应商快捷配置弹框和实例编辑器均支持 `默认 / 516K / 1M / 自定义`，直接写入 `model_context_window` 与 `model_auto_compact_token_limit`，并校验两个字段必须为正整数。
- **Codex 实例级快捷配置现已写入目标实例真实 `config.toml`**：后端新增按实例读取/保存/打开配置命令，不再只作用于默认 home。

---
## [0.22.2] - 2026-04-18

### 变更
- **Codex API 服务现已补齐总览入口控制与分时统计能力**：列表模式下服务卡片可折叠；设置页与快捷设置可隐藏或恢复该入口；隐藏入口时会同步停用当前本地服务；服务面板统计现可在日、周、月三个时间范围间切换。
- **当前账号识别现已改为跟随 Cockpit 显式切换结果，不再依赖兜底猜测**：各平台注入账号时会持久化当前账号映射，GitHub Copilot 已纳入该链路，账号索引修复或删除账号时也不会再静默指向首个剩余账号。
- **自动备份保留天数默认值现已调整为 15 天，并加入一次性历史迁移**：历史默认值为 `3` 的旧配置会在首次加载时自动升级到 `15`；迁移完成后，用户后续手动设置的值（包括 `3`）将被保留，不会再被自动改写。

---
## [0.22.1] - 2026-04-18

### 新增
- **账号总览页现已支持按平台维度的筛选记忆（默认关闭）**：快捷设置新增“记住账号总览筛选（不含搜索）”开关；开启后，会按平台持久化视图模式、标签/分组筛选与排序偏好。
- **桌面端长时间运行场景现已启用后端 OAuth Token 保活**：应用启动后会启动周期性保活任务，对即将过期的各平台 OAuth Token 执行刷新，并带失败退避与托盘状态刷新联动。

### 变更
- **Antigravity 自动切号现已在配额阈值之外新增 Credits 阈值触发能力**：设置页与快捷设置新增 Credits 监控选项，自动切号原因会展示 Credits 上下文，候选排序调整为先看配额再看剩余 Credits。
- **Codex API 服务卡片现已固定为账号总览首个入口卡片**：不再拆分为独立区域；空状态操作改为居中“添加账号”主按钮；成员选择弹框内套餐徽标与账号页样式保持一致。

---
## [0.22.0] - 2026-04-18

### 新增
- **已合入上游工作区/CLI 改造（PR #490，`dcdeda2`，基于 `ca5aade`）**：仓库已迁移为 Cargo Workspace，新增 `cockpit-core` 共享 Rust 逻辑层，并初始化 `cockpit-cli`（首版支持 Cursor / Gemini 账号列出与切换）。
- **Codex 账号页现已补齐本地 API 服务全量管理能力**：提供内联服务卡片与独立服务面板，可在同一流程完成集合成员维护、密钥显示/重置、服务端口设置、直接启动/测试，以及成员集合编辑。
- **API 服务现已记录并展示总量与按账号统计**：服务面板可直接查看请求数、Token 使用（输入/输出/缓存/思考）、平均延迟与成功率。

### 变更
- **已并入 `5a2d970` 的 Codex 调整**：导入时会保留 `auth_file_plan_type`（`prolite`/`promax`）并用于套餐徽标展示（`PRO 5x` / `PRO 20x`）；兼容第三方导出结构新增 `exported_at`、`type/version`、`proxies` 及账号级 `concurrency/priority` 字段。
- **Codex 实例绑定现已支持独立 API 服务目标（`__api_service__`）**：账号选择器、实例搜索与实例列表标签现已统一识别并展示 API 服务模式。
- **API 服务模式下启动 Codex 实例现已写入真实实例目录配置**：启动链路与普通实例切换一致走真实落盘路径，并在 provider 实际变化时自动触发历史可见性修复。
- **从 Codex 账号页激活 API 服务时，默认运行态指针现已同步**：会清空默认 current account 指针，并把默认 Codex 实例绑定更新为 API 服务模式。
- **Cockpit 启动时现会自动恢复已保存的本地 API 网关运行态**：已启用的 API 服务配置无需每次手动重新激活。
- **Codex 配额网络失败提示现已统一收敛**：手动刷新提示不再直接回显后端原始错误详情。
- **API 服务新增文案现已覆盖全部支持语言并保持 key 对齐**：`zh-CN`、`en-US`、`en` 以及其余非英语语言包均已同步补齐。

---
## [0.21.4] - 2026-04-16

### 新增
- **Codex 账号导出现已支持 Cockpit Tools、兼容第三方导出和 CPA 三种格式**：导出弹框可在预览、复制和保存前切换目标格式，便于把 Codex 凭证直接迁移到对应工具。
- **实例页账号选择器现已支持按标签筛选**：绑定账号时可在下拉内先搜索、再按标签收窄账号范围，大账号池里不再需要只靠邮箱硬找。
- **账号页现已支持键盘刷新快捷键**：`Cmd/Ctrl + R` 以及 Windows 下的 `F5` 会直接触发当前页面可见的刷新操作，无需再点工具栏按钮。

### 变更
- **按标签分组的账号视图现已把默认组放到最前，并在保存标签后保留滚动位置**：新加但尚未打标签的账号更容易被第一时间看到，编辑标签后也不会再把长列表强制拉回顶部。
- **Codex 与 GitHub Copilot 表格现已针对大屏做布局收敛**：订阅标签固定单行展示，粘性操作列与行背景保持一致，2K 宽度下的表格阅读更稳定。
- **悬浮卡片现已改为新配置默认不开机展示**：新安装或首次生成配置时不会再自动弹出悬浮卡片窗口，只有用户主动开启后才会在启动时显示。

### 修复
- **GitHub Copilot OAuth 导入现已在每次重试时重新申请新的设备码**：授权失败后重试不再复用已失效的 8 位码，也不再需要重启应用才能继续添加账号。

---
## [0.21.3] - 2026-04-13

### 新增
- **Windsurf 账号接入现已重新支持邮箱密码登录，并补充批量导入**：添加账号弹框现在既支持单个账号邮箱密码登录，也支持通过 JSON 数组或按分隔符逐行文本批量导入；批量失败项会返回明确的行级错误提示，成功登录后会立即同步受管账号数据。
- **Codex 账号分组现已支持组内快速加号、直接移出与删除分组流程**：可直接进入某个分组范围查看账号，通过选择器继续补充账号，按单个或批量方式把账号移出该分组，并在弹框内完成删除确认与错误提示。

### 变更
- **聚合账号页与 Codex 账号页现已补齐围绕分组视图的快捷操作入口**：分组卡片、表格行以及组内面包屑工具栏现在都提供直接加账号入口；在 Codex 分组间移动账号时，也会自动排除当前来源分组，避免出现无效目标。
- **打开当前生效的 Codex `config.toml` 现已统一改走桌面端后端命令**：快捷设置与模型供应商快捷配置卡片不再依赖前端直接按路径打开文件，而是通过 Tauri opener 命令解析并打开当前实际生效的配置文件。

---
## [0.21.2] - 2026-04-13

### 新增
- **设置页现已支持账号与应用配置的数据备份/导入包**：可分别导出或导入“仅账号”“仅配置”或“两者一起”；配置恢复覆盖分组、实例、唤醒任务、当前账号刷新设置与 Codex 模型供应商数据，旧版仅账号备份也仍可导入，并会提示未能重映射的绑定或需重启的配置项。
- **设置页现已新增“备份管理”能力，用于定期本地备份**：Cockpit 现可每天自动生成一份受管备份，统一保存在应用数据目录的 `backups` 文件夹中，支持配置保留天数，并可在同一弹框内立即备份、导入已有备份或删除旧备份文件。
- **Codex 会话管理现已支持把废纸篓中的会话恢复回原实例**：恢复时会一并放回 rollout 文件、`session_index.jsonl` 条目和 `state_5.sqlite` 线程记录，不再需要手工补文件。

### 变更
- **各平台账号页现已统一为同一套分页与筛选体验**：每个平台都可单独记住每页数量，表格/卡片视图下的选择与分组行为保持一致，标签和排序下拉在小窗口里也会自动翻转方向避免挡住内容。
- **Gemini 账号表格现已直接显示 Pro / Flash 配额状态**：无需切回卡片视图即可查看配额概览，剩余额度更容易快速扫读。
- **实例页账号选择器现已改为锚定浮层，并在靠近窗口边缘时自动调整展开方向**：长列表会自动滚动到当前选中项，Trae 实例搜索也新增支持按显示名匹配。
- **Codex 切号现已仅在实际 provider 发生变化后才自动修复历史会话可见性**：切号成功后会比较切换前后的 provider，仅在发生变化时才联动修复 rollout/session 元数据与 `state_5.sqlite`。

### 移除
- **Windsurf 账号接入现已不再提供邮箱密码登录**：添加账号弹框现在仅保留 OAuth、Token 和本地 JSON 导入三条路径。

### 修复
- **各平台账号页现已明确展示配额查询失败与无数据状态**：Cursor、Gemini、GitHub Copilot、Kiro、Qoder、Trae、Windsurf、Zed 以及聚合账号总览页现在都会持久化最近一次配额查询错误，界面会显示明确的失败提示，并在无有效配额数据时回退到清晰的“暂无配额数据”状态，不再静默渲染空白或含糊的配额区块。
- **Codex 账号状态现已更稳定地与本地 OAuth 登录态保持一致**：当前账号识别、切号准备、配额刷新和唤醒执行都会优先复用更新的本地登录数据，并把刷新后的 token 回写到受管目录，减少旧 token 残留导致的状态不一致。
- **后台自动刷新现已改为统一调度**：各平台的配额刷新与当前账号刷新更不容易互相重叠或重复触发，整体刷新稳定性更好。
- **Trae 刷新 token 时现会保留区域登录上下文并回写到本地认证状态**：后续注入与续期所需的 host、region 和 refresh 过期信息会一并保留。

---
## [0.21.1] - 2026-04-11

### 新增
- **Codex 实例现已支持按实例选择“桌面版 / CLI”启动方式**：CLI 模式可持久化工作目录，实例列表会显示启动方式状态，切换实例后还可在 macOS 上生成可复制或直接在终端执行的启动命令。
- **Codex 模型供应商页现已补充当前 `~/.codex/config.toml` 的快捷配置卡片**：可直接切换 `model_context_window = 1000000`、维护 `model_auto_compact_token_limit`、打开生效中的配置文件，并在保存供应商前查看写入预览。

### 变更
- **Codex API Key 账号现已连同 Base URL 一起持久化供应商身份，并同步把对应的 `model_provider` / `model_providers` 写入 `config.toml`**：托管供应商选择与 API Key 凭据更新现会和真实生效的 Codex 运行时供应商配置保持一致。
- **Gemini 启动弹框现已支持在直接执行前选择目标终端**：默认实例和普通实例的 Gemini CLI 启动弹框现在既可复制命令，也可直接在所选受支持终端中执行，不再只隐式依赖已保存的默认终端。

---
## [0.21.0] - 2026-04-11

### 新增
- **Codex 现已新增独立的“模型供应商”工作区，用于统一管理 API Key 账号的供应商与密钥复用**：可集中维护兼容供应商与多个 API Key，在新增或编辑 Codex API Key 账号时直接复用，并可在账号页内把现有 API Key 账号快速切换到已保存的供应商与密钥。
- **界面语言现已新增印尼语（Bahasa Indonesia）**：语言注册、设置页语言选择器与文档语言列表现已纳入印尼语。

### 变更
- **Gemini CLI 启动现已支持配置默认终端，并可在启动弹框内直接拉起终端执行**：可在设置页选择偏好的终端，切换实例后既可以复制启动命令，也可以直接从弹框内执行。
- **Codex 会话管理现已补充“一键修复历史可见性”能力**：会按各实例根目录 `config.toml` 中的 `model_provider` 修复 rollout 文件与 `state_5.sqlite` 的 provider 元数据，并在写入前自动创建备份。
- **Windows 桌面端 WebSocket 现已允许来自 WSL 本地桥接网段的客户端连接**：不再只接受 loopback，可直接接入运行在 WSL 内的本地插件或运行时客户端。

### 修复
- **各平台本地账号持久化现已改为原子写入，并在可恢复的 JSON 解析失败时自动回滚备份**：账号索引与详情文件会先写备份，再在检测到可恢复损坏时自动从 `.bak` 恢复，降低本地数据损坏风险。

---
## [0.20.19] - 2026-04-07

### 变更
- **所有平台现已支持“当前账号刷新间隔”独立配置，并同步提供快捷设置入口（默认 1 分钟）**：可在各平台设置与对应快捷设置分别调整，仅影响当前账号刷新频率，不改变该平台的全量配额自动刷新间隔。
- **Antigravity 与 Codex 唤醒任务现已支持“启动后”触发并可配置延时**：应用启动后会自动下发已启用的启动后任务，常规定时调度循环会跳过仅启动后触发的任务。
- **Codex 唤醒运行时配置现已支持显式指定 `codex` / `node` 路径并返回必填路径提示**：自动检测失败时，可在运行时引导中填写可执行文件或目录路径并立即重新检测生效。
- **自动切号范围现已支持按指定账号筛选（不再仅限模型分组）**：Antigravity 与 Codex 现在可在设置页与快捷设置中将监控与候选切号范围限制到指定账号 ID。
- **系统设置现已支持应用开机自启动并与原生自启动状态同步**：桌面端通过 autostart 插件读取并应用系统真实自启动状态，不再只依赖前端状态。

### 修复
- **Codex 账号导入现已在磁盘空间不足时快速失败并返回明确进度提示**：导入前会执行可写性预检，磁盘不足时返回显式错误，避免静默部分失败。
- **实例目录删除现已在各平台统一走回收站/废纸篓语义**：目录删除改为统一使用 trash 语义，避免平台间删除行为不一致。

---
## [0.20.18] - 2026-04-04

### 变更
- **Codex CLI 检测现已补充家目录下的常见用户级安装路径扫描**：运行时查找会覆盖 `~/.npm-global/bin`、`~/.local/bin`、`~/.cargo/bin`、`~/.volta/bin`、`~/.yarn/bin` 与 `~/bin`，提升非系统安装场景下的检测命中率。
- **唤醒调度现已让 crontab/间隔预览与实际运行规则保持一致**：桌面端与前端均支持完整 5 段 crontab 校验（含范围、步长、列表与星期归一化），间隔时间窗支持跨午夜区间，配额重置任务在时间窗外也可按 fallback 时间点触发。
- **Gemini 凭据同步现已优先使用 keychain，并强制按项目维度刷新配额**：本地凭据读取会合并 macOS keychain 与文件凭据，切号时会回写 keychain 并清理旧 file-keychain 文件，配额请求会稳定要求并传递已解析的 project id。
- **Antigravity 配额刷新现已区分手动批量与自动触发来源**：自动刷新会继续跳过禁用/forbidden 账号，手动批量刷新保持全量账号处理行为。

---
## [0.20.17] - 2026-04-01

### 变更
- **Antigravity 自动切号现已支持模型分组触发范围（`any_group` / `selected_groups`）与分组阈值判定**：快捷设置可指定分组，配置会持久化所选分组 ID，候选账号筛选也会按监控分组阈值执行。
- **Codex 共享资源链接同步现已在实例链接不一致时自动强制重建**：当实例目录/文件与全局默认共享资源不一致时，会自动清理旧目标并重新创建符号链接，不再卡在“需手工合并”错误。

### 修复
- **Antigravity 切号失败后现会先回读并修正当前账号状态再返回错误**：账号 store 会重新拉取账号列表与当前账号，仅在当前账号实际变化时再派发变更事件，避免失败后界面残留旧状态。

---
## [0.20.16] - 2026-03-31

### 新增
- **Gemini 账号现已支持按账号配置 GCP 项目（从云端项目列表选择）**：账号卡片/表格新增项目设置弹框，可拉取可访问项目、可切回自动项目识别，并持久化保存所选 project id。
- **Codex 实例现已在创建/启动时自动接入共享 Skills/Rules/AGENTS 资源**：`skills`、`rules`、`vendor_imports/skills` 与 `AGENTS.md` 会与默认 Codex Home 同步，并带迁移与冲突保护。

### 变更
- **Gemini 配额刷新与 CLI 启动现已优先使用已配置项目**：保存项目后会触发刷新，账号列表会显示当前项目，启动命令会注入 `GOOGLE_CLOUD_PROJECT`。
- **当前账号优先排序现已在账号页与实例选择器统一生效**：在 Antigravity、Codex、Gemini、Cursor、Windsurf、Kiro、Qoder、Trae、Zed、GitHub Copilot、CodeBuddy CN、WorkBuddy 等视图中，当前账号会在其它排序规则前优先置顶。
- **OpenCode 切号相关默认值现已改为默认关闭**：`sync_on_switch` 与 `auth_overwrite_on_switch` 在配置默认、设置页初始化与唤醒任务上下文中均改为默认关闭。
- **Codex 代码评审配额显示默认值现已改为隐藏**：仅在用户显式开启后才显示该指标。
- **Updater 依赖链路现已补齐 reqwest 的 socks 能力**：全局代理为 `socks5://` 时更新链路兼容性更好。

---
## [0.20.15] - 2026-03-30

### 新增
- **经典侧边栏现已新增独立的 2FA 管理页入口**：可在同一工作区完成 Base32 秘钥查询、动态验证码查看、收藏保存、近期查询记录查看，以及已保存记录的 JSON 导入/导出。

### 变更
- **Codex 多账号本地存储路径现已统一到 `~/.antigravity_cockpit`，并支持从旧路径一次性迁移**：旧目录中的 `codex_accounts.json` 与账号详情文件会迁移到新目录，且不会覆盖新目录中已存在的同名新文件。
- **账号页网格视图批量选择交互现已统一**：各平台账号页与共享账号视图在网格模式（含按标签分组）下均提供 `全选` 入口。
- **2FA 页面文案与操作入口现已全面接入多语言键**：导航标题、确认提示、表头与操作按钮文本均改为从 locale 资源读取，不再依赖硬编码字符串。
- **日志查看弹框底部现已增加显式关闭按钮**：可直接在弹框底部完成关闭，无需依赖顶部关闭控件。

---
## [0.20.14] - 2026-03-28

### 新增
- **CodeBuddy CN 与 WorkBuddy 现已统一为同一套账号工作区与签到流程，并保持能力同步**：两端账号列表/表格渲染、签到弹框交互与数据解析归一化链路已共用，实现账号操作与配额展示行为一致。
- **CodeBuddy CN 现已支持每日签到完整闭环**：账号页与桌面命令层已接入签到 API、状态展示与就地签到弹框交互。

### 变更
- **CodeBuddy CN 配额展示现已改为四类模型并统一聚合逻辑**：配额数据按 `base`、`activity`、`extra`、`other` 四类组织，账号页与仪表盘统计改为复用共享 suite 模型，结果一致。
- **设置页现已补齐 CodeBuddy CN / WorkBuddy 刷新配置闭环**：快捷设置与设置页对两端提供一致的刷新项，并复用统一自动刷新链路。
- **Cloud Code 配额请求现已按检测到的官方 Antigravity 安装信息动态构建 metadata 与 User-Agent**：本地配额拉取与 onboard 流程会动态带上 IDE 版本、平台与客户端请求头（含 `x-goog-api-client`），不再依赖硬编码版本/请求头。

### 修复
- **CodeBuddy 实例页与仪表盘卡片现已更准确地识别账号类型并聚合配额**：实例列表按共享账号类型映射展示，仪表盘卡片不再跨平台错误混合聚合结果。
- **签到相关多语言键现已在各语言中对齐（含 ar 与 zh-tw）**：补齐缺失键并移除英文值复用，确保签到 UI 文案完整。

---
## [0.20.13] - 2026-03-28

### 变更
- **Antigravity 唤醒现已可按官方客户端版本模式对齐 Language Server 启动参数**：唤醒任务与账户检测均新增 `>=1.21.6 / <1.21.6` 版本模式选择，所选模式会本地持久化并同步到桌面运行态；唤醒网关仅在 `<1.21.6` 模式下附加 `--random_port` 参数，以匹配旧版官方客户端行为。
- **唤醒账号选择器现已支持“搜索 + 类型/标签/分组”组合筛选，并按可见结果批量选择**：任务编辑、立即测试与账户检测都可按账号类型、标签、分组（含未分组）筛选，“全选”只作用于当前筛选结果。
- **Codex API Key 凭据输入现已在导入/保存前做字段意图校验**：当 API Key 看起来像 URL 时会直接拦截，Base URL 必须是合法 HTTP(S) 地址，同时禁止 API Key 与 Base URL 相同，避免字段填反。
- **Codex 缺失启动路径弹框现已支持在弹框内直接关闭“切号时自动启动”**：关闭后仍保留切号与登录覆盖能力，但不再自动拉起 Codex App，且该缺失路径提示不会再反复弹出。

---
## [0.20.12] - 2026-03-27

### 变更
- **macOS 托盘交互现已按原生习惯对齐左/右键行为，并在菜单关闭时清理残留高亮状态**：左键抬起会直接恢复并聚焦主窗口，右键按下会打开托盘上下文菜单，原生菜单收起时会显式清理状态栏图标高亮，避免图标长期停留在高亮态。
- **Antigravity 账号持久化现已只保存最小快照，并在 localStorage 超限时自动恢复**：持久化 token 会做脱敏处理，quota 快照不再落盘大体积模型数据，存储配额超限时会自动清理新旧账号缓存键，避免写入持续失败。

---
## [0.20.11] - 2026-03-27

### 新增
- **Codex 现已新增“会话管理”能力，用于多实例会话线程同步与废纸篓清理（感谢 @GiZGY，PR #324）**：可在同一入口把缺失会话线程同步到各实例，并按会话维度在分组视图中将选中会话移入废纸篓。
- **Codex 唤醒手动测试现已支持“运行中取消”**：测试执行会携带取消作用域，桌面端唤醒链路可中断仍在运行的 Codex CLI 进程，执行结果弹窗也支持在运行中直接取消测试。

### 变更
- **Homebrew Cask 元数据已刷新，发布分发配置与最新产物保持一致**：Cask 配方已同步到当前发布的二进制与校验信息。

---
## [0.20.10] - 2026-03-27

### 新增
- **Antigravity 唤醒手动测试现已支持在测试弹框内直接取消**：每次测试都会带上独立的取消作用域并贯穿桌面端唤醒链路，用户取消后会立即停止仍在进行中的请求，并显示单独的“测试已取消”提示，而不必继续等待全部请求跑完。

### 变更
- **经典侧边栏现已改为更扁平的导航结构，并在升级时自动迁移已有布局偏好**：经典模式不再依赖可展开的分组区块，未放入主侧栏的入口会直接出现在“更多平台”中，折叠手柄改为基于 transform 的动画移动，旧版侧边栏偏好键会在升级后自动迁移到新的持久化 store。
- **Antigravity 账号缓存持久化现已收敛到统一 store，并自动迁移旧版本地键**：缓存的账号列表与当前账号快照会从新的持久化 store 统一恢复，旧版本地键会在迁移完成后自动清理。

---
## [0.20.9] - 2026-03-25

### 新增
- **新增经典侧边栏布局模式，支持完整平台导航、侧边栏折叠、分组子项展开与侧边栏内日志入口**：用户可从紧凑原始导航切换为全高经典导航形态，在窗口高度受限时也会按自适应缩放保持可用。

### 变更
- **侧边栏布局配置现已支持按模式生效的管理行为**：设置页新增 `原始布局 / 经典布局` 切换；首次进入经典布局会按仪表盘可见项同步侧边栏入口；平台布局弹窗在经典布局下允许选择任意数量侧边栏入口，原始布局仍保持数量上限。
- **Antigravity 账号额度展示分组现已固定为内置模型族（Claude / Gemini Pro / Gemini Flash）**：账号页展示分组改为直接使用预置分组，不再依赖手动分组配置。
- **文档现已补充 Arch Linux 的 AUR 安装路径**：`README.md` 与 `README.en.md` 新增源码包（`cockpit-tools`）与预编译包（`cockpit-tools-bin`）两种安装方式说明。

---
## [0.20.8] - 2026-03-24

### 修复
- **当用户没有在应用内显式开启全局代理时，macOS 下通过 shell 启动时继承的代理环境现已继续生效**：应用启动和保存配置时不再直接清空启动时继承的代理变量，而是恢复这份继承环境，因此 `export http_proxy=... && open -a 'Cockpit Tools'` 这类用法会继续可用；只有用户在应用内主动配置全局代理时才会覆盖它。

---
## [0.20.7] - 2026-03-24

### 变更
- **悬浮账号卡片现已在多窗口之间实时同步导入、删除、OAuth 完成和当前账号切换结果**：各平台账号页与账号 store 现在会统一发出账号同步事件，悬浮卡片在账号管理动作完成后会立即刷新，不再需要手动重载或等窗口重新聚焦；实例绑定的悬浮卡片仍会保持绑定账号视图。
- **Windsurf 账号页里的官方配额面板现已补上每日/每周进度条，并区分 low 与 critical 两档告警颜色**：来自 Windsurf 官方 plan snapshot 的 quota 项现在会复用统一的配额进度条样式，不再只显示百分比文字，剩余额度风险一眼就能看出来。

### 修复
- **当前账户判定现已更严格地跟随真实本地状态，覆盖同步、删除、切换和“账号列表已空”场景**：当平台账号列表为空时，各平台 store 会清理陈旧的当前账号 ID；同步/删除/切换后会立刻向其它窗口传播新的当前账号；实例绑定的悬浮卡片也不会再因为平台暂时解析不到独立 current account 而显示空白。
- **Windsurf 的 quota 计费账号现已在账号页、托盘、macOS 原生菜单和诊断报表中稳定保持 quota 模式，并把官方剩余额度百分比正确换算为已用百分比**：额度视图现在会把 `dailyQuotaRemainingPercent` / `weeklyQuotaRemainingPercent` 视为“剩余配额”，在 quota 计费但缺少该字段时回退为“已耗尽”，避免 quota 账号误切到 credit 视图或把已用百分比显示反了。

---
## [0.20.6] - 2026-03-24

### 变更
- **Codex 唤醒账号选择器现已内联显示主/副配额徽标**：唤醒账号卡片会在掩码后的账号上下文旁展示两枚紧凑的标准配额指示，让用户在勾选账号前就能直接比较主配额与副配额状态，而不必先切回完整账号视图。

### 修复
- **跨平台桌面端 Rust 构建现已与目标平台编译规则保持一致**：Codex CLI 安装提示在 macOS 与非 macOS 目标下都可正常编译，Qoder OAuth 的路径处理工具也不再被错误地限制在 Unix-only import 上。

---
## [0.20.5] - 2026-03-24

### 修复
- **Windsurf 按 quota 计费的账号现已在账号页、托盘、macOS 原生菜单和诊断报表中一致展示官方“已用百分比”**：每日和每周额度用量现在会直接读取上游返回的 usage 百分比字段，不再把它误当成剩余百分比再反向换算，避免配额进度显示颠倒或被错误钉死为已耗尽。

---
## [0.20.4] - 2026-03-24

### 新增
- **Codex 唤醒现已端到端支持模型预设与任务级推理强度选择**：唤醒任务和手动测试都可选择受管模型预设及推理强度；执行记录会保存模型信息；执行时会把 `model` / `model_reasoning_effort` 直接传给 Codex CLI。
- **Codex 唤醒调度现已支持“配额重置后触发”并可选择触发窗口**：任务可按 `primary_window`、`secondary_window` 或二者任一重置后触发；调度器会基于账号真实配额重置时间计算当前可执行与下一次执行时间。

### 变更
- **启用配额重置任务时会自动收紧 Codex 配额刷新频率**：当存在至少一个启用中的配额重置任务时，Codex 自动刷新会调整为每 2 分钟一次，以确保及时捕捉重置触发。
- **桌面更新流程现已支持“关闭提醒”与“跳过当前版本”**：设置页新增更新提醒开关；更新弹窗可跳过当前检测到的版本；后续自动检查会忽略该版本；侧边栏快捷更新入口会跟随提醒开关，同时保留下载中和可重启状态的可见性。
- **账号页视图模式持久化已在各平台统一，且 Codex 新增紧凑视图**：Codex 总览新增紧凑布局；各平台账号页的列表/卡片模式会按平台维度持久化存储。
- **Codex 唤醒任务摘要与执行详情现已对账号邮箱做掩码展示**：任务卡片和执行结果列表不再直接显示完整邮箱，同时保留账号上下文信息和所选模型元数据。
- **悬浮账号卡片窗口现已关闭系统原生窗口阴影**：透明的桌面悬浮卡片窗口现在会以无原生阴影的方式创建。

---
## [0.20.3] - 2026-03-24

### 修复
- **桌面端更新提示现已统一收口到同一条应用级检查链路，不会再因为弹框内二次检查而把已发现的新版本吞掉**：启动检查和手动检查现在都会复用同一份 updater 结果；检测到新版本后不会再因为弹框再次执行 `check()` 而丢失提示；静默下载完成后会复用同一个更新弹框显示“立即重启”；应用保持运行时也会在首次启动检查后继续按小时轮询更新。

### 变更
- **Codex 唤醒现已改为为每个账号复用固定受管的 `CODEX_HOME`，而不再每次执行都创建临时 profile**：每个账号现在都会复用稳定的本地唤醒目录，`auth.json` 会在执行前以原子方式重写，唤醒任务触发时也不再每次新建并删除一套临时 profile 目录。
- **Windows 进程探测现已收敛为单一路径的内联 PowerShell 执行，不再保留临时脚本兜底**：Windows 下的探测与拉起辅助逻辑在内联 PowerShell 失败时不再写入临时 `.ps1` 文件，也不再通过 `ExecutionPolicy Bypass` 作为回退执行路径。

---
## [0.20.2] - 2026-03-23

### 修复
- **正式打包的 macOS Codex 唤醒版本现已能检测 Homebrew 安装的 Codex CLI 及其 Node 运行时，而不再依赖终端 PATH**：桌面应用现在会在打包 GUI 环境下额外补充 macOS 标准 CLI 安装目录，并用同一套运行时搜索路径解析 `codex` 启动器和所需的 `node` 解释器，避免发布后的 `.app` 在 `/opt/homebrew` 或 `/usr/local` 已安装 CLI 时仍误报“未安装 Codex CLI”。
- **Windows 下的 Codex 唤醒 CLI 检查现已不再在运行时探测时闪出黑色控制台窗口**：Codex CLI 的版本探测和唤醒命令启动现在都会统一应用隐藏窗口的进程标记，因此正式打包的桌面版本在检查 CLI 可用性或执行唤醒命令时，不会再短暂弹出黑色控制台窗口。

### 变更
- **Codex 唤醒 CLI 探测现已补充面向正式包排障的定向桌面日志**：CLI 重检、版本探测、运行时解析与唤醒执行现在都会输出带有 `[CodexWakeup][CLI]` 前缀的日志，记录搜索目录、启动器路径、Node 路径以及进程失败输出，方便直接从 `app.log` 诊断正式包环境问题。

---
## [0.20.1] - 2026-03-23

### 新增
- **Codex 唤醒任务现已新增“随时可看”的执行详情入口**：每张任务卡片都会提供独立详情图标，点击后可打开与手动测试共用的“执行结果”弹窗，在任务开始前先查看待执行账号，定时任务真正启动后也会继续在同一个弹窗里展示进度。

### 修复
- **Codex 唤醒任务卡片现已为手动执行补上确认步骤，并按任务批次统计触发历史数量**：点击手动执行按钮时会先弹出确认框，避免误触后立即唤醒账号；触发历史角标也改为按任务/测试批次分组统计，不再按账号执行条数放大数量。
- **发版资产上传现已改为先锁定单一 GitHub Release 再重建聚合元数据**：发布工作流现在会先创建唯一 draft release，再按 `releaseId` 上传矩阵构建产物，避免同一版本被拆成多个 draft release，进而导致 macOS、Windows、Linux 的合并 `latest.json` 与 `SHA256SUMS.txt` 生成失败。

---
## [0.20.0] - 2026-03-23

### 新增
- **Codex 现已新增面向 OAuth 账号的“唤醒任务”工作区**：Codex 页面新增“唤醒任务”页签，可创建按日、按周、按间隔执行的任务，检查 Codex CLI 可用性与安装指引，执行手动唤醒测试，预览接下来执行时间，并按账号查看实时进度与执行历史。

### 变更
- **Codex 唤醒执行链路现已从页面临时状态升级为桌面端持久化调度**：任务配置与执行历史会本地保存，桌面应用启动后会自动开启后台调度器，手动执行任务后会刷新 Codex 账号数据，且 Windows 下执行唤醒时不会再弹出黑色控制台窗口。

### 修复
- **账号、唤醒、验证、指纹与实例相关弹框的失败提示现已统一保留在当前弹框内**：删除、保存、绑定等操作失败时，弹框会保持打开，并在弹框内固定错误区显示错误、自动滚动到出错位置，同时在再次提交或关闭弹框前清理旧错误。

---
## [0.19.2] - 2026-03-23

### 修复
- **Windows 下悬浮卡片操作按钮不再被窗口拖拽命中逻辑吞掉点击**：点击悬浮卡片的关闭、置顶与账号翻页控件时，现在会稳定触发对应操作，不再因为命中 SVG 图标节点而被误判为开始拖动窗口。

---
## [0.19.1] - 2026-03-23

### 修复
- **正式打包的 macOS 菜单栏版本在打开原生 Swift 托盘菜单时不再崩溃**：原生菜单所需的平台图标现已随主应用资源一起打包，并从发布后的 app bundle 中读取；点击菜单栏入口时不再因 `Bundle.module` 缺失资源而触发断言崩溃。

---
## [0.19.0] - 2026-03-23

### 新增
- **新增独立悬浮账号卡片窗口，支持当前/推荐账号预览、快捷切换、置顶与实例绑定悬浮框**：应用现在可在启动后自动显示悬浮卡片，也可从“设置/托盘”手动重新打开；支持为受管实例打开绑定账号的独立悬浮卡片，记住窗口位置，并提供关闭确认与回到主页面的快捷入口。
- **macOS 托盘交互现已接入原生 Swift Popover 菜单用于账号总览与切换**：菜单栏入口现在会打开基于平台快照同步的原生平台切换器与账号卡片面板，可直接执行切换账号、打开详情页和重新唤起主窗口等操作。

### 变更
- **多个平台的当前账号判定现已统一改为读取真实本地绑定与运行态，而不再依赖前端本地存储猜测**：Cursor、Gemini、Kiro、Windsurf、CodeBuddy、CodeBuddy CN、Qoder、Trae、WorkBuddy 与 Zed 现在会通过后端 store 链路解析当前账号，仪表盘、账号页、托盘与悬浮卡片也统一复用同一份当前账号状态，不再各自依赖 `localStorage` 回退。
- **平台账号导出现已严格跟随页面当前筛选后的可见账号范围**：各平台账号页的批量导出现会按当前视图中筛选后仍可见的账号列表执行；若当前可见账号里存在选中项，则只导出这些可见选中账号，不再把筛选范围外的隐藏选中项一起导出。
- **当前账号刷新结果现会在同步或切换后立即传播到运行态入口**：Antigravity 在读取本地客户端状态后会立即刷新托盘；各平台 store 会在拉取账号列表或切换账号后同步刷新当前账号状态；共享账号页里的 `Available AI Credits` 文案也已改为走多语言键，不再硬编码。

---
## [0.18.3] - 2026-03-22

### 新增
- **当本地账号索引缺失、为空或损坏时，现已支持按账号详情文件自动修复各平台索引**：Codex、Cursor、GitHub Copilot、Gemini、Kiro、Qoder、Trae、Windsurf、CodeBuddy、CodeBuddy CN、WorkBuddy 与 Zed 现在会先备份异常索引，再重新扫描各账号详情 JSON 文件，按最近使用顺序重建账号列表，并在页面继续加载前把恢复后的索引重新写回磁盘。

### 变更
- **账号页现会更直接提示无法自动修复的本地文件损坏问题**：共享账号页已统一复用损坏文件解析逻辑，当自动修复仍无法恢复索引时，界面会直接展示损坏文件名，而不再只给出泛化错误信息。

---
## [0.18.2] - 2026-03-22

### 变更
- **账号分组现已改为遵循真实本地落盘路径，而不是只存在浏览器存储中**：分组定义现在会保存到 `~/.antigravity_cockpit/account_groups.json`，首次加载时会自动迁移旧版 `localStorage` 数据，分组间移动账号也会直接更新落盘分组文件，而不再只是改前端状态。
- **账号页里的分组管理现已更紧凑且更易操作**：列表视图与紧凑视图都会内联展示分组行；在分组内选中账号后可直接从面包屑操作区移到其他分组或移出当前分组；分组成员选择器也复用了主页同一套套餐/标签筛选能力。

### 新增
- **标签编辑现已支持写入随账号持久化保存的备注字段**：标签弹窗可同时编辑最多 200 个字符的备注，新备注会通过账号持久化链路写入账号记录，重启后仍会保留。

---
## [0.18.1] - 2026-03-22

### 变更
- **Zed 的账号展示现已在账号页、仪表盘与菜单栏之间统一对齐**：Zed 套餐标签现在会去掉 `zed_` 前缀并以上游原始后缀的大写形式展示；仪表盘订阅 badge 复用主页同款视觉样式；紧凑卡片中的 `Edit Predictions` 摘要会保持单行 `used / total` 展示。
- **Zed 的菜单栏显示现已严格跟随已保存的平台布局和桌面端真实状态字段**：在平台布局里关闭 Zed 菜单栏显示后不会再被旧版迁移逻辑自动加回；侧边菜单与平台布局入口重新可见；菜单栏摘要也改为与主页一致，只显示 `Edit Predictions` 与欠费状态，不再保留旧的 token 消耗行。

---
## [0.18.0] - 2026-03-22

### 新增
- **新增 Zed 账号管理全链路能力，支持官方 native-app OAuth、JSON 导入、本机当前登录状态导入，以及按官方客户端真实凭据位点应用账号**：新增独立的 Zed 账号页、本地账号索引与存储、当前会话运行态控制，以及与官方桌面端一致的账号应用与重启链路。
- **Zed 已接入仪表盘摘要、全局账号迁移包与平台设置**：仪表盘卡片、账号迁移导入导出、启动路径配置、自动刷新频率与配额提醒设置现已覆盖 Zed。

### 变更
- **Zed 配额展示已改为遵循桌面端真实账号接口，而不再依赖浏览器 Billing 页面**：页面现在聚焦 `/client/users/me` 中可直接读取的 `Edit Predictions` 与欠费状态，支持导入本机当前已登录账号，并在刷新时记录原始返回值用于排障。
- **Zed 平台展示已按当前发版形态收紧**：应用现已使用官方 Zed 应用图标；添加账号弹窗对齐共享的 `OAuth / Token / 导入` 结构；在暂停继续维护菜单栏入口期间，左侧侧边菜单中暂时隐藏 Zed 入口。

---
## [0.17.8] - 2026-03-21

### 修复
- **Codex API Key 账号在配置自定义 Base URL 时，现已向 `~/.codex/config.toml` 写入官方要求的 `openai_base_url` 键**：切换账号与本地注入流程不再落盘错误的 `base_url` 键，Codex 可以正确读取已配置的上游 API 地址。

---
## [0.17.7] - 2026-03-21

### 变更
- **仪表盘与托盘中的 Windsurf 用量摘要现已按官方 quota / credits 计费模型一致展示**：按 quota 计费的账号现在展示每日额度用量、每周额度用量与额外用量余额；按 credits 计费的账号继续展示剩余积分拆分，同时避免因枚举式 billing strategy 原值被误判。
- **多个平台的仪表盘账号卡片现更准确展示各自原生配额结构**：Kiro、Gemini、CodeBuddy、CodeBuddy CN、Qoder、Trae 与 WorkBuddy 卡片现在会通过共享 presentation 层展示正确的剩余/已用摘要、重置或到期时间，以及相关状态信息。

---
## [0.17.6] - 2026-03-20

### 变更
- **Windsurf 用量模式判定现已按官方 billing strategy 枚举值全链路对齐**：账号页会先归一化原始 `BILLING_STRATEGY_*` 值，再决定走 quota 还是 credits 展示，避免官方 quota 账号因枚举式原值而被误判。
- **Windsurf 的 quota 面板现保持官方三字段摘要完整可见**：按 quota 计费的账号现在始终展示每日额度用量、每周额度用量和额外用量余额；当本地快照缺少余额字段时，额外用量余额默认显示为 `$0.00`。

---
## [0.17.5] - 2026-03-20

### 变更
- **Windsurf 账号用量展示现已按官方计费模式对齐**：按 quota 计费的账号现在展示每日/每周额度用量、重置时间与额外用量余额；按 credits 计费的账号则展示合并后的剩余积分以及 prompt/add-on 明细。
- **手册帮助入口已在仪表盘与概览页头统一复用**：仪表盘和平台概览页头现在共用同一套帮助图标按钮，尺寸、悬停反馈与跳转行为保持一致。

---
## [0.17.4] - 2026-03-20

### 变更
- **主要账号页的套餐筛选现已支持多选**：Accounts、Codex、Cursor、Gemini、GitHub Copilot、Kiro、Qoder、Trae、Windsurf、CodeBuddy、CodeBuddy CN、WorkBuddy 页面现可一次选择多个套餐/状态类型进行筛选。
- **套餐筛选交互已统一为复用下拉组件**：新增通用多选筛选下拉，统一支持已选数量提示、一键清空与跨页面一致的筛选行为。

---
## [0.17.3] - 2026-03-20

### 新增
- **桌面端新增内置实时日志查看器用于运行态排障**：主窗口新增浮动日志入口，支持查看最新日志尾部、自动刷新、行数限制、清空/复制日志内容、复制日志路径与一键打开日志目录。
- **后端日志命令新增“最新文件快照 + 有界尾部读取”能力**：新增最新 `app.log*` 发现、尾部行数限制与跨平台日志目录打开命令，支撑前端诊断查看链路。

### 变更
- **CodeBuddy 与 WorkBuddy 的用量状态展示已统一并补齐异常详情**：账号卡片/表格统一展示异常状态与详情弹窗（含脱敏账号上下文），CodeBuddy/WorkBuddy 实例页配额预览统一复用 dosage-notify 渲染逻辑，展示口径保持一致。

---
## [0.17.2] - 2026-03-20

### 变更
- **Windows 下 Codex 启动默认改为对齐 Microsoft Store 系统注册入口**：启动优先使用 Store AppUserModelId（`shell:AppsFolder`），不再默认直启 `WindowsApps/.../Codex.exe`；仅在系统入口不可用时回退到 exe 路径启动。
- **Windows 下 Codex 启动前置校验改为优先检查商店安装可用性**：检测到 Store 注册入口即可通过启动可用性校验，只有必要时才回退到可执行路径校验。

### 新增
- **Windows 下 Codex 启动日志新增策略可观测性**：日志会明确打印本次走的是 `system-store-entry` 还是 `exe-path`，并附带命中的 app id/路径与解析到的 pid，便于排障确认。

---
## [0.17.1] - 2026-03-20

### 新增
- **网络设置新增“全局代理”能力并支持注入到受管启动进程**：新增 `global_proxy_enabled`/`global_proxy_url`/`global_proxy_no_proxy`，并在 Cockpit 启动的平台应用与实例启动链路中按 macOS/Linux/Windows 注入代理环境变量。
- **GitHub Copilot 切号新增 OpenCode 联动与启动开关配置**：通用设置与快捷设置新增 GitHub Copilot 自动启动、OpenCode 登录覆盖、切号后自动重启 OpenCode 三项控制。

### 变更
- **OpenCode 自动重启开关现在与登录覆盖开关保持依赖一致**：在设置页和快捷设置中，关闭登录覆盖时会自动关闭对应的自动重启开关，覆盖 Codex 与 GitHub Copilot 两条切号链路。

---
## [0.17.0] - 2026-03-19

### 新增
- **Codex 切号新增可选的 OpenClaw 登录覆盖开关**：设置页与快捷设置新增 `openclaw_auth_overwrite_on_switch`；关闭时仅切换 Codex，不改写 OpenClaw 当前登录态。

### 变更
- **Codex 到 OpenClaw 的凭据同步升级为 `openai-codex:default` 全链路写入与校验**：切号时会更新 OpenClaw `auth-profiles.json`、清理旧 `openai-codex:*` 档案、同步候选路径，并校验账号/邮箱/过期时间与 Codex 凭据一致。
- **macOS 上 Codex 切号会同时更新 Keychain 的 `Codex Auth` 记录**：保证 external-cli/OpenClaw 读取到的凭据与当前 Codex 账号一致。
- **OpenClaw 同步后的运行态刷新增加重试机制以加快生效**：同步后会尝试执行 `secrets reload` 与 `gateway restart`，失败时自动再试一次并输出可诊断日志。

---
## [0.16.3] - 2026-03-19

### 新增
- **Kiro Enterprise/IdC 本机导入账号现已支持 AWS IAM Identity Center OIDC 刷新链路**：刷新时会优先走 OIDC token 刷新，并在失败时回退到 Kiro `refreshToken` 接口以保持兼容性。

### 变更
- **Kiro 套餐/订阅标签显示改为优先使用原始订阅值**：账号页与实例页优先展示 `plan_name`/`plan_tier`/usage 原始标签，保持与官方客户端命名一致。
- **Kiro 导入解析器现保留 Enterprise 刷新上下文字段**：JSON 导入会保留 `authMethod`、`login_option`、`startUrl`、`client_secret` 及相关 IdC 字段，保证导入后可持续刷新。
- **Kiro 流程说明多语言文案已按真实 Enterprise 刷新网络范围同步**：文案明确包含 AWS OIDC 调用及所需 OIDC 认证字段。

---
## [0.16.2] - 2026-03-19

### 新增
- **Codex API Key 账号现已支持自定义 Base URL 全链路能力并真实落盘**：API Key 添加/导入/切号链路可读写 `base_url`（含 `config.toml`），并保持账号元数据与本地 auth 文件一致。
- **Codex API Key 账号支持原位编辑凭据**：账号卡片/表格新增 API Key + Base URL 编辑入口，后端会一次性同步账号 ID/索引、当前账号映射与实例绑定。

### 变更
- **Codex 配额异常区域新增 OAuth 快速重授权入口**：当出现 `401`、`token_invalidated` 等令牌失效错误时，可直接从配额异常提示跳转重新 OAuth 授权。

### 修复
- **本机导入后的账号列表刷新稳定性提升**：共享 Provider、Codex、Qoder 与通用账号页在导入后增加短延时二次拉取，减少索引写入延迟导致的短暂不显示问题。
- **Trae 刷新失败诊断信息更完整**：当上游返回非 JSON 响应时，错误信息会附带状态码、关键响应头和安全截断的 body 预览，便于定位问题。

---
## [0.16.1] - 2026-03-18

### 新增
- **Codex 新增 API Key 账号全链路接入与导入能力**：新增 API Key 专用添加流程，支持在 `~/.codex/auth.json` 以 `auth_mode=apikey` 真实落盘，并兼容 JSON/本地导入 API Key 账号数据。

### 变更
- **Codex 账号卡片/表格已按 API Key 账号行为自适配**：API Key 账号支持行内重命名、展示掩码后的密钥信息、隐藏不支持的配额刷新操作，并提供直达 OpenAI Usage 页面的入口。
- **Codex 后端刷新与注入链路已对 API Key 账号跳过 OAuth 专属操作**：资料刷新、配额刷新与批量刷新调度会自动跳过 API Key 账号，同时保持切号与 auth 文件写入遵循本地真实落盘规则。
- **Codex 实例页账号选择器已与账号列表统一展示名逻辑**：API Key 账号重命名后会在实例选择中保持一致展示。

---
## [0.16.0] - 2026-03-18

### 新增
- **设置页新增跨平台账号迁移中心**：新增全平台一键导出/导入能力，采用统一 JSON Bundle 结构，并提供按平台导入进度与弹窗/文件两种导入交互。
- **核心界面新增平台分组与快捷切换体验**：新增可编辑平台分组（分组名、图标、默认子平台、子级元信息），并在页头切换器、仪表盘分组卡片、侧边栏与平台布局弹窗中统一支持分组入口。
- **新增本地持久化的分组自定义图标库**：支持在平台布局中上传、复用、删除分组/子级图标，并自动清理引用状态。

### 变更
- **托盘布局模型升级为“入口顺序 + 平台分组”**：托盘持久化数据新增 `orderedEntryIds` 与 `platformGroups`，托盘菜单渲染支持分组入口，同时保留手动排序与显示控制能力。
- **macOS 启动链路统一为 LaunchServices `open -n -a` 并补齐实例 PID 探测**：Antigravity/Codex/VS Code/CodeBuddy/CodeBuddy CN/WorkBuddy 以及 Qoder/Trae/Cursor/Kiro/Windsurf 的启动路径统一为一致语义，并在启动后按目标实例目录探测真实 PID。
- **多平台账号刷新链路新增延时重试提升稳定性**：Antigravity 配额刷新与多平台 token/资料/配额刷新在首次失败后会统一执行一次延时重试并记录统一日志，再返回失败结果。
- **Codex OAuth 添加账号支持原位重试令牌交换**：当 OAuth 进入令牌交换失败状态时，可直接在当前流程内重试 token exchange，无需重新走完整授权。
- **设置页、仪表盘与侧边导航样式升级以适配分组操作**：新增分组布局弹窗、分组切换器、账号迁移区域相关样式，并补齐全语言键支持。

---
## [0.15.1] - 2026-03-16

### 变更
- **Codex 自动切号与配额预警现已全链路支持 `primary_window`/`secondary_window` 双阈值**：后端配置归一、候选账号筛选、冷却键计算与刷新后检查现统一按双阈值判断；当存在更优账号时会优先自动切号再决定是否预警。
- **Codex 快捷设置新增双窗口阈值控制项**：自动切号与配额预警均可分别设置 `primary_window` 和 `secondary_window` 百分比阈值，并在界面中展示 OR 触发条件与弹窗阈值文本。
- **Codex 刷新调度在启用自动切号或预警时新增 60 秒当前账号刷新**：在不改变原有全量刷新周期的前提下，提高触发判断的及时性。
- **切号触发的默认实例启动现会透传 Antigravity 与 Codex 已保存的启动参数**：切号链路与 Codex 默认实例启动路径都会复用配置中的 `extra_args`，不再静默丢失。
- **Codex 刷新后状态同步补齐当前账号**：手动刷新与批量刷新后都会同步更新账号列表与当前账号，保证界面状态一致。
- **Windows 主窗口默认宽度调整为 1250**：为账号页与快捷设置内容提供更充足横向空间。

---
## [0.15.0] - 2026-03-15

### 新增
- **WorkBuddy 平台已完成全链路接入，并支持与 CodeBuddy CN 账号同步及实例管理**：新增 WorkBuddy 前后端模块、OAuth/Token/JSON/本机导入、基于本地凭证注入的切号、仪表盘/设置/快捷设置/托盘接入，以及与 CodeBuddy CN 的双向账号同步。
- **新增带 Token 保护的 HTTP 用量报表服务，并支持可选网页渲染**：新增可配置 `/report` 接口（`report_enabled` + 端口 + token），聚合多平台配额摘要，支持 Markdown/YAML 原始输出和 `render=true` 的 HTML 渲染视图。

### 变更
- **CodeBuddy、CodeBuddy CN 与 WorkBuddy 三端运行时链路已统一结构**：跨平台同步与注入链路迁移至 WorkBuddy 领域模块，统一命令注册，减少重复维护路径。
- **账号注入与实例启动链路的稳定性和提示信息已增强**：CodeBuddy/CodeBuddy CN/WorkBuddy 注入现增加写后校验，并在 keychain/state.vscdb 异常时提供更明确的“先手动登录”引导。
- **报表渲染可读性与数据新鲜度元信息已增强**：渲染视图分组展示更清晰，时间字段增加本地可读格式，并在元信息中明确展示延迟刷新与历史数据提示。

### 贡献者
- `PR #213` by `@lihongjing-2023`：WorkBuddy 平台接入与账号同步。
- `PR #212` by `@lovitus`：带 Token 的网页报表服务与渲染视图优化。

---
## [0.14.5] - 2026-03-15

### 变更
- **升级后的启动链路已减轻首屏负载并改为分阶段执行**：启动时现在会直接以内置 `en`/`zh-CN` 资源完成首帧渲染，不再阻塞等待异步语言包；自动刷新初始化延后执行；首页各平台预取改为分批触发；前端 vendor/update 相关 chunk 也做了更细分包，以降低较大版本升级后的首次启动卡顿。

### 修复
- **Codex 账号刷新现已支持后端失效 token 的自动恢复**：配额刷新与账号资料检查现在会识别 `401 token_invalidated`，主动执行一次 refresh_token 交换、落盘新 token，并重试官方 ChatGPT usage/account-check 接口，避免同一账号在官方客户端仍可使用时却在 Cockpit 中被误报为“需要重新登录”。
- **macOS 上启动 Codex 默认实例时不再错误复用已运行的隔离实例窗口**：当非默认 Codex 实例已经启动时，默认实例启动现在会强制通过 LaunchServices 新开一个应用实例，避免只激活已有隔离实例而没有真正打开默认配置目录。

---
## [0.14.4] - 2026-03-14

### 修复
- **Cursor 账号列表在索引缺失或损坏时可自动自愈**：列表读取会从 `cursor_accounts/*.json` 回收账号并重写 `cursor_accounts.json`，避免仅索引文件异常时出现“账号和标签都不显示”。
- **Cursor 账号列表读取现与写操作共用同一索引锁**：`list_accounts` 与导入/删除/更新链路串行化，降低并发访问索引时的竞态窗口。

---
## [0.14.3] - 2026-03-14

### 修复
- **多平台 OAuth 添加账号弹窗现已支持稳定重复登录**：Codex 与通用 Provider OAuth 流程在授权成功后、以及弹窗关闭/标签切换时，会立即清理会话与界面残留状态（授权链接、超时/轮询/手动回调状态），修复后续登录停在 `OAuth start` 后不再继续的问题。

---
## [0.14.2] - 2026-03-14

### 修复
- **GitHub Copilot 切号现已自动回退识别 VS Code Insiders 本地存储**：当标准版 VS Code 的 `Code` 用户目录不存在时，默认实例与 Token 注入链路现在会继续探测 `Code - Insiders` 下的 `state.vscdb`、Windows `Local State` 与 VS Code Safe Storage 凭据，恢复仅安装 Insiders 用户的切号能力。

---
## [0.14.1] - 2026-03-14

### 新增
- **CodeBuddy/CodeBuddy CN 资源包配额已支持在应用内直接展示**：账号卡片与表格现可按资源包展示额度数值、进度条和刷新/到期时间（含加量包），不再依赖“仅网页查看”。
- **CodeBuddy CN Token 导入现在会立即补全配额元数据**：Token 导入时会同步拉取 dosage/payment/user-resource 并落盘到配额与用量字段，创建账号后即可展示。

### 变更
- **配额刷新链路改为使用 IDE Access Token，不再依赖 Cookie 绑定**：后端刷新改为调用 `/v2/billing/meter/get-user-resource`（Bearer Token + 身份请求头），并将刷新失败写入账号状态供前端展示。
- **前后端已移除手动配额绑定旧链路**：CodeBuddy 与 CodeBuddy CN 均删除 cURL 重放绑定、清除绑定命令，以及对应的 service/type 入口。
- **多语言文案已按新配额模型统一更新**：移除过时的 Cookie 绑定流程文案，网络范围描述统一为“资源包配额刷新”，并为基础体验包/活动赠送包补齐所有支持语言键。
- **配额接口压缩响应兼容性提升**：`reqwest` 现启用 `brotli`/`deflate`/`zstd`，提升计费接口压缩响应解析稳定性。

### 修复
- **配额摘要与推荐逻辑不再依赖旧绑定状态**：资源摘要在 `quota_binding` 缺失时不再直接返回 `null`，避免 token 刷新后推荐逻辑退化为仅按回退规则排序。

---
## [0.14.0] - 2026-03-13

### 新增
- **CodeBuddy CN 平台前后端全链路接入**：新增 CodeBuddy CN 模型、命令、模块、OAuth 流程、账号页、服务、store、图标、导航、仪表盘/托盘接入与应用多开管理支持。
- **CodeBuddy CN 账号生命周期能力**：新增基于浏览器的 OAuth 登录、Token/JSON 导入、本地客户端导入、本地凭证注入切号、标签管理与账号导出。
- **OAuth 回调地址支持手动输入**：所有基于本地回调端口的 OAuth 流程现已支持手动输入回调地址，在自动回调不可用时可通过手动方式完成授权，提升受限网络环境下的授权成功率。

### 变更
- **CodeBuddy/CodeBuddy CN 配额展示简化**：配额信息改为在网页中查看，移除应用内复杂的不稳定配额查询表单。
- **共享运行时能力现已覆盖十一个平台**：仪表盘、托盘、设置页、快捷设置、自动刷新调度、配额预警偏好、导航与 README/文档现已统一纳入 CodeBuddy CN。

### 修复
- **Qoder 导入现已正确刷新账号列表**：Qoder 平台的 JSON 和 Token 导入在成功后现会正确刷新账号数据，修复导入后账号未即时显示的问题。
- **多个平台本机导入后现会同步刷新托盘摘要**：Antigravity、Codex、Cursor、Kiro、Windsurf、Trae 与 Qoder 在本机导入成功后，会立即同步更新托盘菜单，避免导入后共享运行时摘要仍停留旧状态。

---
## [0.13.0] - 2026-03-12

### 新增
- **Qoder 平台前后端全链路接入**：新增 Qoder 模型、命令、模块、官方 CLI Device Login 授权流程、本机/JSON 导入、账号页、服务、store、图标、导航、仪表盘/托盘接入，以及套餐原始值与配额展示。
- **Qoder 切号与应用多开管理能力**：新增 Qoder 账号注入、默认实例绑定、隔离多开目录、启动/停止/打开窗口/全部关闭控制，并补齐 macOS、Windows、Linux 的启动路径探测。
- **Trae 平台前后端全链路接入**：新增 Trae 模型、命令、模块、OAuth 流程、本机/JSON 导入、账号页、服务、store、图标、导航、仪表盘/托盘接入，以及套餐与用量展示。
- **Trae 切号与应用多开管理能力**：新增按 Trae 客户端真实落盘规则写回本地登录态、默认实例绑定、隔离多开目录、启动/停止/打开窗口/全部关闭控制，并补齐 macOS、Windows、Linux 的启动路径探测。

### 变更
- **共享运行时能力现已覆盖十个平台**：仪表盘、托盘、设置页、快捷设置、自动刷新调度、配额预警偏好、导航与 README/文档现已统一纳入 Qoder 与 Trae。
- **设置页新增 Qoder/Trae 路径与配额控制**：通用设置现可统一配置 Qoder/Trae 自动刷新、启动路径与配额预警。
- **Gemini 平台命名现统一为 Gemini Cli**：共享导航、设置与账号管理文案已统一调整为 `Gemini Cli`。

### 修复
- **待完成的 OAuth 授权会话现在会在弹窗或页面关闭时自动取消**：Provider OAuth 流程在弹窗关闭、标签切换或页面卸载时会主动取消进行中的授权会话，避免残留待处理状态。
- **Windows 更新流程现已保持安装器类型一致，避免重复桌面图标**：Windows 更新检查会按当前安装形态显式传入 updater target（`windows-*-nsis` / `windows-*-msi`），并将合并 `latest.json` 的 `windows-x86_64` 回退项对齐为 NSIS，避免安装器类型漂移导致更新时重复创建桌面快捷方式。

---
## [0.12.3] - 2026-03-11

### 修复
- **macOS 权限弹窗不再归因到 Cockpit Tools**：macOS 上所有 IDE 启动（Codex、VS Code、CodeBuddy）统一改为通过 `open -a`（LaunchServices）方式启动，不再直接执行二进制文件，使 macOS TCC 权限弹窗（如"访问下载文件夹"）正确归因到被启动的 IDE 而非 Cockpit Tools。应用多开的 PID 跟踪通过启动后进程轮询实现，不受影响。

---
## [0.12.2] - 2026-03-11

### 新增
- **Linux 包安装现已支持应用内托管更新**：新增 `.deb`/`.rpm` 运行时识别、签名包下载、进度回传与提权安装链路，使 Linux 包管理器安装场景可直接在 Cockpit 内完成更新。
- **Antigravity 账号页现已支持本地账号分组**：在 Antigravity 账号页新增本地文件夹式账号分组，支持创建/重命名/删除、批量移入移出、分组浏览与按分组刷新配额。

### 变更
- **Windsurf 套餐展示现已识别更多官方层级**：Windsurf 账号卡片、徽标与筛选现可根据远端套餐信息和 teams-tier 元数据解析 Trial、Teams、Teams Ultimate 与 Pro Ultimate。
- **Linux 更新流程现已与包管理安装语义对齐**：对受包管理器接管的 `.deb`/`.rpm` 安装跳过后台静默下载，并在侧边栏和更新弹窗中展示授权与安装进度状态。
- **配额预警原生通知现已跟随界面语言**：后端通知文案改为从语言键解析，并统一覆盖 Codex、GitHub Copilot、Windsurf、Kiro、Cursor、Gemini 与 CodeBuddy。

### 修复
- **唤醒任务新建/测试前会先校验运行时可用性**：当唤醒运行时未配置时，“新建任务”和“测试任务”会先中断并复用现有缺路径引导。
- **设置与恢复类弹窗现在会直接展示操作失败原因**：快捷设置中的配置/路径操作失败、文件损坏弹窗的“打开文件夹”失败，以及全局弹窗动作失败，都会在界面内直接显示错误。
- **macOS 配额预警通知不再维持点击等待循环**：原生通知改为发出即返回，避免通知发送后额外维持后台能耗。

---
## [0.12.1] - 2026-03-10

### 新增
- **Codex 账号资料支持官方 account-check 接口回填**：新增 `refresh_codex_account_profile` 前后端链路，用于拉取并持久化 `account_name` 与 `account_structure`。
- **Codex 团队类账号自动资料补全机制**：针对缺少结构/名称信息的账号，新增 store 侧后台资料补全，并带并发去重与 5 分钟重试间隔。

### 变更
- **Codex 账号卡片与表格新增“账号上下文”展示**：账号行会基于结构、套餐类型与 workspace 元数据展示“个人账户”或团队/工作区名称。
- **Codex 实例页配额预览遵循 Code Review 可见性偏好**：当偏好设置隐藏 Code Review 配额后，实例页徽标、搜索文本与配额预览会一致隐藏该项。

---
## [0.12.0] - 2026-03-10

### 新增
- **CodeBuddy 平台前后端全链路接入**：新增 CodeBuddy 模型、命令、模块、OAuth 流程，以及前端账号页、服务、store、图标、导航、仪表盘接入和共享平台元信息。
- **CodeBuddy 账号生命周期能力**：新增基于浏览器的 OAuth 登录、Token/JSON 导入、配额查询与绑定、周期/资源包/加量包展示、标签编辑、批量操作、账号导出与本地凭证注入切号。
- **CodeBuddy 应用多开管理能力**：新增 CodeBuddy 实例 store 与命令，支持独立用户目录、账号绑定、实例创建/编辑/删除、启动/停止、打开窗口与全部关闭。
- **CodeBuddy 配额绑定支持完整 cURL 重放**：新增 `get-user-resource` 的 `Copy as cURL (bash)` 流程，按原始请求（方法/请求头/请求体）重放查询，提升绑定准确性并持久化归一后的配额绑定参数。

### 变更
- **CodeBuddy 已接入共享运行时配置面**：新增 CodeBuddy 启动路径探测、自动刷新间隔、配额预警设置、快捷设置、托盘摘要与全局刷新调度接入。
- **Cursor 切号后会尝试自动拉起默认实例**：切换 Cursor 账号时会同步更新默认实例绑定账号，并立即尝试启动 Cursor；若缺少启动路径，仍沿用统一的缺路径引导流程。
- **Codex 配额展示改为单列聚合布局**：账号页表格会在同一列中展示全部配额窗口，并支持通过偏好设置控制是否显示 Code Review 配额。

### 修复
- **Codex 切号已支持 `CODEX_HOME` 环境变量**：Codex 登录文件读写现在会遵循自定义 `CODEX_HOME`（含带引号的环境变量值），并在写入失败时输出包含目标路径的错误信息，便于定位问题。
- **非主窗口不再继承主窗口的关闭拦截逻辑**：非主窗口现在会直接关闭，不再被错误套用托盘最小化/关闭确认流程。
- **Windsurf Safe Storage 密钥查找改为平台专用**：macOS 与 Linux 下的凭证处理不再回退到通用 VS Code Safe Storage 条目，减少注入时读取错误密钥的概率。

---
## [0.11.3] - 2026-03-10

### 修复
- **Gemini OAuth 应用身份已对齐官方 Gemini CLI**：Gemini 授权流程改用官方 Gemini CLI OAuth 客户端凭据，授权页展示与 `Gemini Code Assist and Gemini CLI` 保持一致，不再显示旧应用身份。
- **Gemini 网页 OAuth 回调流程已对齐官方行为**：浏览器授权 URL 使用官方参数集合（移除额外 `prompt=consent`），回调结果改为跳转到官方 Gemini 授权成功/失败页面。

---
## [0.11.2] - 2026-03-08

### 修复
- **Antigravity 默认实例的自定义启动参数恢复生效**：默认实例启动时会解析并传递已保存的 `extra_args` 到实际启动命令。
- **可从 Cockpit 设置正确下发远程调试参数**：`--remote-debugging-port=9333` 这类参数在默认实例启动链路中不再被静默丢弃。

---
## [0.11.1] - 2026-03-08

### 变更
- **Gemini 导入后立即校验 token 状态**：JSON 导入和本地 `~/.gemini` 导入会在导入完成后立即触发一次 token 刷新，确保账号元数据导入后即同步到最新状态。
- **Gemini 刷新结果统一落盘状态字段**：刷新失败会写入账号 `status=error` 与 `status_reason`，刷新成功会清空错误状态，保证状态展示与真实刷新结果一致。

### 修复
- **Gemini 刷新失败不再只记录日志**：手动刷新或批量刷新失败时，失败结果会持久化到账号状态字段，界面可稳定感知错误状态。

---
## [0.11.0] - 2026-03-08

### 新增
- **Gemini 平台前后端全链路接入**：Tauri 侧新增 Gemini 模型/命令/模块/OAuth，前端新增账号页、服务、store、图标、导航与平台元信息接入。
- **Gemini 账号生命周期能力**：新增 OAuth 登录、Access Token/JSON 导入、本地 `~/.gemini` 导入、配额刷新、标签管理、账号导出与本地凭证注入切号。
- **Gemini 应用多开管理能力**：新增 Gemini 实例 store/命令，支持默认与自定义目录配置、账号绑定注入、启动命令生成、终端一键执行。
- **Gemini 设置与运行时接入**：新增 `gemini_auto_refresh_minutes`、Gemini 配额预警开关/阈值配置，并接入设置页、快捷设置、自动刷新调度、仪表盘与托盘/运行时链路。
- **Gemini 文档与多语言覆盖**：更新中英文 README，并补齐 Gemini 账号总览、实例流程、切号、导入与说明文案相关语言键。

### 变更
- **切号成功后支持平台扩展动作**：`useProviderAccountsPage` 新增注入成功回调，Gemini 账号总览接入后可在切号成功后立即弹出启动命令弹窗。
- **Gemini 启动语义与默认实例对齐**：默认实例启动命令改为直接 `gemini`；自定义实例保持 `GEMINI_CLI_HOME=... gemini`。
- **Gemini 启动弹窗标题改为通用语义**：启动弹窗标题由“应用多开”调整为“启动实例”。
- **Gemini 实例页按实际能力简化**：移除 Gemini 实例列表中的运行状态/PID/关闭能力预期，并将默认实例编辑行为与真实启动语义对齐。
- **共享平台与展示链路扩展 Gemini**：Gemini 已接入共享平台类型/导航/元信息，并在通用账号展示层统一 Gemini 套餐/配额展示口径。

---
## [0.10.1] - 2026-03-07

### 新增
- **Cursor 平台全链路接入**：新增 Cursor 账号管理与应用多开完整能力，覆盖后端命令/模块、前端页面/store/service、侧边导航、平台页签、仪表盘卡片与托盘集成。
- **Cursor 账号管理能力集**：新增 OAuth（PKCE）、Token/JSON 导入、本地 `state.vscdb` 导入、账号导出，以及向 Cursor profile 数据回写注入实现切号。
- **Cursor 配额与订阅数据链路**：新增官方接口刷新流程（`usage-summary`、`GetUserMeta`、Stripe profile），支持 Total/Auto/API/On-Demand 指标与团队额度解析。
- **Cursor 设置与自动化调度接入**：在设置页与快捷设置新增 Cursor 路径、自动刷新间隔、配额预警开关/阈值，并纳入全局自动刷新调度。
- **跨平台实例“使用已有目录”模式**：Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor 全部新增 `existingDir` 初始化模式，可直接登记本地已存在目录为实例。
- **设备指纹预览自动补齐支持**：新增“预览当前指纹缺失字段自动生成并回写”能力，前端支持字段级自动生成标识。

### 变更
- **应用主框架全局接入 Cursor**：新增 Cursor 路由/页面挂载、仪表盘“当前账号/推荐账号”卡片动作、平台类型与导航类型扩展，以及平台元信息接入。
- **系统托盘启动与渲染链路升级**：托盘改为先秒开骨架菜单，再异步加载完整账号菜单；同时接入 Cursor 托盘摘要与平台排序。
- **启动阻塞路径进一步收敛**：设置合并与日志清理改为后台线程执行；i18n 启动改为预置 `en` 资源并通过加载壳层完成初始化。
- **设置页/快捷设置/配置结构扩展**：新增 `cursor_auto_refresh_minutes`、`cursor_app_path`、`cursor_quota_alert_enabled`、`cursor_quota_alert_threshold`，并补齐兼容性归一逻辑。
- **实例流程跨平台增强**：Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor 在前后端统一支持并校验 `existingDir` 创建模式。
- **Codex 账号展示增强**：新增身份元数据解析（`Signed in with <provider>` + ID），并在卡片/表格新增 Code Review 配额指标。
- **套餐徽标样式统一**：引入共享 `--plan-*` 设计变量，账号页与实例页统一复用同一套套餐颜色映射。
- **本地化覆盖范围扩展到 Cursor 新增流程**：已补齐多语言下 Cursor 页面、OAuth/导入、实例 `existingDir` 模式、快捷设置与配额展示相关文案键。

### 修复
- **平台账号去重准确性提升**：GitHub Copilot 与 Windsurf 改为按 `github_id` 去重；Kiro 在 `user_id` 存在性冲突场景不再按邮箱误合并。
- **修复 Kiro 账号去重问题**：修复 Kiro 账号合并链路（`b045e1e2`）中“不同用户身份因同邮箱被错误合并并导致账号覆盖”的问题。
- **设备指纹预览数据一致性提升**：读取当前 profile 时会自动补齐缺失指纹字段，返回自动生成字段标记，并尝试回写本地存储。
- **Cursor 缺路径引导链路补齐**：`APP_PATH_NOT_FOUND:cursor` 已完整纳入统一路径设置/重置/探测/重试流程。

---
## [0.10.0] - 2026-03-07

### 新增
- **Cursor 平台全链路接入**：新增 Cursor 账号管理与应用多开完整能力，覆盖后端命令/模块、前端页面/store/service、侧边导航、平台页签、仪表盘卡片与托盘集成。
- **Cursor 账号管理能力集**：新增 OAuth（PKCE）、Token/JSON 导入、本地 `state.vscdb` 导入、账号导出，以及向 Cursor profile 数据回写注入实现切号。
- **Cursor 配额与订阅数据链路**：新增官方接口刷新流程（`usage-summary`、`GetUserMeta`、Stripe profile），支持 Total/Auto/API/On-Demand 指标与团队额度解析。
- **Cursor 设置与自动化调度接入**：在设置页与快捷设置新增 Cursor 路径、自动刷新间隔、配额预警开关/阈值，并纳入全局自动刷新调度。
- **跨平台实例“使用已有目录”模式**：Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor 全部新增 `existingDir` 初始化模式，可直接登记本地已存在目录为实例。
- **设备指纹预览自动补齐支持**：新增“预览当前指纹缺失字段自动生成并回写”能力，前端支持字段级自动生成标识。

### 变更
- **应用主框架全局接入 Cursor**：新增 Cursor 路由/页面挂载、仪表盘“当前账号/推荐账号”卡片动作、平台类型与导航类型扩展，以及平台元信息接入。
- **系统托盘启动与渲染链路升级**：托盘改为先秒开骨架菜单，再异步加载完整账号菜单；同时接入 Cursor 托盘摘要与平台排序。
- **启动阻塞路径进一步收敛**：设置合并与日志清理改为后台线程执行；i18n 启动改为预置 `en` 资源并通过加载壳层完成初始化。
- **设置页/快捷设置/配置结构扩展**：新增 `cursor_auto_refresh_minutes`、`cursor_app_path`、`cursor_quota_alert_enabled`、`cursor_quota_alert_threshold`，并补齐兼容性归一逻辑。
- **实例流程跨平台增强**：Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor 在前后端统一支持并校验 `existingDir` 创建模式。
- **Codex 账号展示增强**：新增身份元数据解析（`Signed in with <provider>` + ID），并在卡片/表格新增 Code Review 配额指标。
- **套餐徽标样式统一**：引入共享 `--plan-*` 设计变量，账号页与实例页统一复用同一套套餐颜色映射。
- **本地化覆盖范围扩展到 Cursor 新增流程**：已补齐多语言下 Cursor 页面、OAuth/导入、实例 `existingDir` 模式、快捷设置与配额展示相关文案键。

### 修复
- **平台账号去重准确性提升**：GitHub Copilot 与 Windsurf 改为按 `github_id` 去重；Kiro 在 `user_id` 存在性冲突场景不再按邮箱误合并。
- **设备指纹预览数据一致性提升**：读取当前 profile 时会自动补齐缺失指纹字段，返回自动生成字段标记，并尝试回写本地存储。
- **Cursor 缺路径引导链路补齐**：`APP_PATH_NOT_FOUND:cursor` 已完整纳入统一路径设置/重置/探测/重试流程。

---
## [0.9.17] - 2026-03-06

### 变更
- **Windows 下 Codex 路径重置探测改为“商店包优先 + 全盘符扫描”**：重置时优先扫描 `C:\Program Files\WindowsApps\OpenAI.Codex_*\app\Codex.exe` 与 `<盘符>:\WindowsApps\OpenAI.Codex_*\app\Codex.exe`，按最高版本包优先命中；若未命中再回退到 Appx `InstallLocation\app\Codex.exe`。
- **移除应用启动时自动路径探测**：应用不再在启动阶段自动执行路径探测；路径探测改为仅在用户主动重置或启动链路触发缺路径时执行。
- **公告触达继续保持非打扰模式**：新公告仍仅通过未读红点提示，不再强制弹出详情弹窗。

### 修复
- **修复 Windows 下 Codex 默认启动不可用问题**：补齐 Windows 默认实例启动链路，配置 `codex_app_path` 后可正常执行启动与切号后拉起。
- **修复实例停止后操作按钮仍灰置的问题**：实例关闭后，行内操作按钮会在当前页即时恢复可用，无需切页再返回。
- **修复 0.9.16 引入的 macOS Codex 多开回归**：回退 0.9.16 对 Codex 单实例限制在 macOS 上带来的影响，恢复到 v0.9.15 的多开启动与控制语义。
- **修复 macOS 下 Codex 实例 PID 识别缺失**：恢复基于实例目录的进程匹配链路，使运行中的 Codex 实例可正确识别并展示 PID。

---
## [0.9.16] - 2026-03-05

### 新增
- **新增 Windows Codex 桌面端控制管理能力**：首次支持在 Windows 下对 Codex 桌面进程执行启动、关闭、聚焦和重启（先关闭再打开）控制。
- **新增 Windows 商店版 Codex 路径自动探测**：通过 `OpenAI.Codex` 的 Appx `InstallLocation\\app\\Codex.exe` 自动解析可执行路径，提升微软商店安装场景下的识别成功率。

### 变更
- **公告触达改为非打扰模式**：新公告不再强制弹出详情弹窗，仅通过公告入口红点提示未读，用户可按需手动打开查看。
- **Codex 账号身份信息改为紧凑单行展示**：Codex 账号卡片/表格统一展示 `{{provider}} 登录 | 账号ID: <id>`，并移除默认空间名称显示以减少界面占用。
- **Codex 代码审查配额标签固定英文**：代码审查配额指标显示统一为 `Code Review`，不再随语言切换翻译。
- **Windows Codex 控制模型与官方单实例锁对齐**：在 Codex 实例管理中明确标注多开暂不支持，并提供原因说明文案；相关操作收敛为单实例控制语义。

---
## [0.9.15] - 2026-03-04

### 变更
- **发版“对外可见”时机改为等待整条流水线完成**：发布工作流现在先创建 Draft Release，只有在矩阵构建、合并版 updater `latest.json`、`SHA256SUMS` 上传、Homebrew Cask 更新全部成功后，才会将该版本发布为 `latest`。这样可避免产物尚未齐全时应用内提前弹出新版本提示。

---
## [0.9.14] - 2026-03-04

### 新增
- **侧边栏悬浮快捷更新入口**：在侧边栏上方新增紧凑更新按钮，状态随更新流程实时切换（`更新` / `下载中 %` / `重启`），无需反复回到设置页也可完成更新操作。

### 变更
- **更新检查/下载重试与失败处理加强**：为更新检查与下载加入指数退避重试和可重试错误分类，界面与日志同步展示重试状态，并对错误详情做脱敏展示。
- **更新检查基准周期改为 1 小时**：默认检查周期改为 1 小时；读取历史设置时会将旧的 6 小时/24 小时周期自动迁移为 1 小时。
- **macOS 桌面客户端进程探测改为 `ps` 优先**：Antigravity/VS Code/Codex/Kiro/Windsurf 的进程发现改为优先使用命令行探测，并保留 `.app` 根路径匹配，减少触发受保护目录访问，同时提升应用多开场景下的进程匹配稳定性。
- **Antigravity 在 macOS 的多开启动语义收紧**：非默认实例改为使用 `open -n` 启动且不再附加 `--reuse-window`，并在启动后增加目标 `user-data-dir` 的短轮询（最多 6 秒）以确认实例 PID。
- **Codex 配额刷新会回写订阅标识到账号索引**：`plan_type` 现在会从刷新后的 `id_token` 与配额接口响应同步回写到账号摘要索引，无需重新导入即可刷新订阅徽标。

### 修复
- **更新弹窗重复打开时可保持“已下载待重启”状态**：同一版本已下载后再次打开更新弹窗，将继续保持“可重启生效”而非回退为“立即更新”。
- **手动弹窗“立即重启”改为复用统一更新应用链路**：更新弹窗中的“立即重启”与静默更新走同一安装/重启流程，避免不同入口状态不一致。
- **修复 macOS 下 GitHub Copilot 实例注入因 Safe Storage 优先级错误导致的解密失败**：VS Code/Copilot 注入链路改为优先使用 Code 系列 Keychain 项，再回退 Antigravity 项，避免解密现有 `github.auth` 时出现 `AES-CBC decryption failed: Unpad Error`。

---
## [0.9.13] - 2026-03-03

### 新增
- **升级后更新说明本地缓存**：新增 `pending_update_notes.json` 持久化缓存，已下载更新的说明可在重启后离线展示，不再依赖在线 changelog 拉取。

### 变更
- **更新检查来源完全统一到 Tauri Updater 元数据**：移除后端 GitHub Releases API 轮询版本判断，更新可用性仅基于 updater 端点（`latest.json`）返回结果。
- **手动/静默更新说明统一读取 updater 发布内容**：更新弹窗与静默下载前缓存改为直接解析 updater `notes` 中的双语分段；仅在 updater 流程失败时保留浏览器下载兜底。

---
## [0.9.12] - 2026-03-03

### 新增
- **后台自动更新模式（零干预）**：在 `设置 > 通用` 新增“后台自动更新”选项。开启后应用按常规检测新版本，在后台静默下载更新包，准备完成后提示重启生效。
- **版本跳跃后的更新日志弹窗**：新增启动时版本跳跃检测（基于本地记录的 `last_run_version`）。升级后首次启动会自动弹出“新版本特性”窗口。
- **静默更新就绪提示 Toast**：后台下载完成后会在右下角显示更新就绪提示，提供“稍后”和“立即重启”操作。

### 变更
- **桌面端更新链路迁移到 Tauri Updater**：接入 updater/process 插件并启用 updater 产物与发布端点配置，应用内更新改为基于签名元数据执行。
- **手动更新弹窗支持应用内下载/安装进度**：更新弹窗新增下载进度、状态和错误展示；当 updater 流程失败时自动回退到 GitHub Release 页面下载。
- **更新设置持久化时序加强**：自动更新开关的读取/保存流程避免首帧渲染覆盖旧值，仅在确认状态变化后写回配置。
- **更新相关多语言文案覆盖补齐**：在全部已支持语言中补充更新开关、下载进度、重启提示、版本跳跃提示等键值。

---
## [0.9.11] - 2026-03-03

### 修复
- **修复 Windows 在中文路径下切号/启动链路崩溃**：Windows 扩展路径归一逻辑改为 Unicode 安全前缀处理，避免在非 ASCII 路径上触发 `byte index is not a char boundary` panic。

### 变更
- **账号验证“立即检测”默认模型优先选择 Flash**：模型默认选择改为优先匹配显示名称中包含 `flash`（不区分大小写）的第一项；未命中时回退到列表第一项。

---
## [0.9.10] - 2026-03-02

### 变更
- **唤醒链路稳定性进一步对齐官方客户端**：官方 LS 启动等待窗口提升到 60 秒，client-gateway 轨迹轮询窗口同步提升到 60 秒，并将 `app_data_dir` 调整为官方风格的 IDE 级目录（默认 `antigravity`，可通过 `AG_WAKEUP_OFFICIAL_LS_APP_DATA_DIR` 覆盖）。
- **唤醒网关的错误处理语义对齐长任务执行场景**：当轨迹状态仍为 `RUNNING` 时，中间出现的 `errorMessage` 不再立即判失败，而是继续轮询等待最终结果。
- **Antigravity 套餐徽标展示在多入口统一**：通过 `getAntigravityTierBadge` 统一档位徽标映射，并在账号页与验证详情页复用同一展示口径。
- **应用多开账号下拉顺序与账号页排序逻辑全平台对齐**：Antigravity / Codex / GitHub Copilot / Windsurf / Kiro 的实例账号下拉统一复用各自账号页排序规则，避免页面间顺序漂移。
- **全平台账号页排序偏好支持重启恢复**：所有账号页的排序字段与排序方向已持久化到本地，应用重启后自动恢复。
- **实例列表排序偏好按平台持久化**：实例列表排序字段（`createdAt` / `lastLaunchedAt`）与排序方向按平台类型分别持久化，重启后不再重置实例排序。

### 修复
- **唤醒链路对上游临时失败新增一次自动重试**：对于 `AG_WAKEUP_ERROR_JSON` 中 `temporary`/HTTP 5xx 类错误，增加延迟后的一次自动重试，再决定最终失败。
- **账号验证“查看详情”现在可直接看到后端错误文案**：详情列表新增 `lastMessage` 渲染（含截断），可直接看到如 `Agent execution terminated due to error.` 的用户态错误信息。
- **唤醒任务页账号邮箱脱敏覆盖补齐**：任务卡片、测试账号选择、历史记录与调试信息复制文本均统一走隐私脱敏展示。

---
## [0.9.9] - 2026-03-02

### 新增
- **内置功能使用手册页面**：新增独立 `manual` 页面，按场景组织快速开始、仪表盘、平台账号、应用多开、设备指纹、唤醒/验证、设置、导入导出与排障等章节，并支持关键词搜索与章节展开/收起。
- **关键页面增加一键查阅手册入口**：在仪表盘/页头及各平台账号空状态（Antigravity、Codex、GitHub Copilot、Windsurf、Kiro）新增手册跳转入口，降低首次上手成本。

### 变更
- **手册页面支持“就地跳转操作”快捷动作**：各章节可直接跳转到对应功能页（仪表盘、Antigravity、Codex、GitHub Copilot、Windsurf、Kiro、应用多开、设备指纹、唤醒任务、验证、设置），并可在手册内直接打开平台布局。
- **手册多语言覆盖扩展到全部语言包**：在所有已支持语言中补齐 `manual.*` 与 `nav.manual` 键，确保手册与导航文案在多语言环境下保持一致。

### 修复
- **修复 macOS 下启动第三方应用时权限弹窗归因到 Cockpit 的问题**：从 Cockpit 启动 Antigravity/Codex/GitHub Copilot/Windsurf/Kiro 时，受保护目录权限弹窗被归因为 Cockpit 的情况显著减少。

---
## [0.9.8] - 2026-03-01

### 变更
- **四平台账号页（Codex/GitHub Copilot/Windsurf/Kiro）重构为共享 Provider Hook**：引入 `useProviderAccountsPage` 与通用数据抽取工具，统一共享状态/动作并减少页面重复实现。
- **账号导出交互统一**：新增 `ExportJsonModal` + `useExportJsonModal`，统一批量导出与单账号导出流程，并补充导出弹窗“打开下载目录”能力所需权限。
- **OAuth 文案与标签在多语言下统一为“OAuth 授权”语义**：账号添加页的 OAuth 标签和说明文案统一收口。
- **OAuth 登录后增加“尽力刷新”链路**：新增授权完成后的配额/令牌刷新流程（Antigravity 配额、GitHub Copilot/Windsurf/Kiro 令牌快照），降低授权后页面短时旧数据概率。
- **路径缺失引导支持重试上下文**：`app-path-missing` 事件支持 `switchAccount` / `default` / `instance` 重试意图，保存路径后可继续原始动作。
- **唤醒链路改为严格无回退模式**：执行唤醒必须提供 `project_id`；模型拉取失败/为空不再回退硬编码模型；调度不再在时间窗外使用 `fallback_times` 补跑。
- **“打开实例窗口”语义收紧**：窗口聚焦失败时直接返回错误，不再自动拉起新进程。
- **账号身份匹配进一步收紧**：Antigravity/Codex 账号匹配移除“仅 email 合并”回退；Codex -> OpenCode 写入不再从 token 临时推导 `account_id`。
- **Windsurf/Kiro 的 token/刷新策略收紧**：Windsurf token 导入仅接受 API Key 或 Firebase JWT；Kiro 刷新失败或缺少 `refresh_token` 时直接报错，不再回退旧快照。
- **命令追踪链路补齐并改为按需开启**：补充命令 EXEC/RESULT/SPAWN 跟踪点，默认关闭，仅在 `COCKPIT_COMMAND_TRACE=1` 时开启。
- **Quick Settings 配额预警控件抽取复用**：将重复的配额预警开关/阈值 UI 收敛到共享渲染逻辑。

### 修复
- **启动路径校验前置到切换/启动执行前**：路径缺失或无效时先返回 `APP_PATH_NOT_FOUND:*`，避免先执行关闭/注入/重启再失败。
- **Windows 聚焦流程修复 `$PID` 只读变量问题**：聚焦脚本改为独立 PID 变量并加入 `MainWindowHandle` 轮询等待，降低窗口句柄尚未就绪导致的失败。
- **Windows 路径匹配稳定性增强**：补齐 `\\?\` / `\\?\UNC\` 扩展前缀归一、环境变量展开、命令行可执行路径提取兜底，以及 sysinfo 回退诊断日志。
- **路径缺失引导弹窗样式与设置弹窗统一**：复用 quick settings/settings 共享样式，统一标题区、路径区、图标与字体布局表现。
- **修复后端集成链路中的 Rust warnings**：清理 token model 与 wakeup gateway 预留代码路径中的告警点，保持该分支编译告警收敛。

---
## [0.9.7] - 2026-02-28

### 修复
- **修复 macOS 反复弹出隐私权限请求的问题**：将 `sysinfo` 进程扫描由"读取全字段（含 `cwd`/`environ`/`root`）"改为仅按需读取 `exe` 和 `cmd`，避免遍历其他进程的受保护目录，从根源消除 macOS 上反复弹出"访问音乐/照片/文稿"权限提示的问题。

### 变更
- **Kiro/Windsurf 配额周期重置时间改为"相对 + 绝对"格式**：重写 `formatKiroResetTime`，改为输出 `Xd Xh (MM/DD HH:mm)` 风格，与其他平台重置时间展示保持一致；不足一天时改为显示小时/分钟，不再向下取整到天。
- **Kiro/Windsurf 配额周期剩余时间不足 1 天时改为显示小时**：剩余时间不足 24 小时时，展示文案切换为"{{hours}} 小时后重置"，不再出现"剩余 0 天"。
- **Kiro 仪表盘卡片配额展示精简**：移除 Dashboard 中 Kiro mini 卡片内多余的 used/total 与 left 行，改为直接展示 `resetText` 或 `cycleText`，与 Windsurf 卡片风格保持一致。

---
## [0.9.6] - 2026-02-28

### 变更
- **五平台账号展示口径在多入口统一**：新增公共展示层，统一计算显示名、套餐标签（保留原始值）、配额指标、重置文案与用量摘要，并在仪表盘、账号列表、实例列表复用（Antigravity / Codex / GitHub Copilot / Windsurf / Kiro），减少多处改动导致的不一致。
- **Token 导入交互补充明确示例**：全语言更新 token/JSON 输入占位提示，并补充新增/导入弹窗中的格式说明样式，提升可读性。

### 修复
- **Antigravity 托盘配额行改为按分组配置展示**：托盘子菜单按显示分组聚合（含模型别名兼容），与页面分组卡片保持一致，不再按原始模型逐条直出。
- **分组配置变更后托盘可即时刷新**：保存/修改/删除/排序分组后会立即刷新托盘菜单，无需重启或额外手动操作。
- **账号删除后重新添加可复用历史指纹绑定**：新增“已删除账号指纹映射”持久化与查找逻辑，删除再添加时在可用场景下复用原指纹关联。
- **Antigravity 订阅标签显示统一为标准档位**：实例与账号页统一展示 `PRO/ULTRA/FREE/UNKNOWN`，不再出现原始 `subscription_tier` 字符串混用。
- **Antigravity Token 示例说明区改为完整走多语言键**：移除该区域硬编码中文文案，语言切换时展示保持一致。

## [0.9.5] - 2026-02-28

### 修复
- **Windows 唤醒不再弹出黑色终端窗口**：为官方 Language Server 启动及唤醒相关 Windows 命令探测（`netstat`、`where.exe`）补齐隐藏窗口标记。
- **本地唤醒网关的间歇性传输失败可自动恢复一次**：新增本地健康检查预热、传输错误分类，并在可恢复的本地连接/TLS/超时错误下自动清理网关地址缓存后重试一次。
- **本地网关请求强制绕过系统代理并统一回环地址**：本地网关/官方 LS 客户端启用 `no_proxy`，并将本地地址归一为 `127.0.0.1`，降低代理或拦截导致的请求失败。

### 变更
- **账号验证文案与操作统一切换为“检测”语义（全语言）**：新增并使用 `wakeup.verification.actions.runCheckNow`，更新 run-hint 文案，验证页主按钮与弹窗标题同步对齐。
- **GitHub Copilot 应用多开配额展示新增 Premium 维度**：实例账号配额摘要现同时展示 Inline、Chat、Premium 使用百分比。

---
## [0.9.4] - 2026-02-27

### 修复
- **Linux `.deb` 在部分环境下出现白屏/空白窗口**：默认关闭透明窗口（`transparent: false`），并在 Linux 侧补充 WebKitGTK 运行时兜底（未设置时自动注入 `WEBKIT_DISABLE_DMABUF_RENDERER=1`），提升渲染稳定性。
- **Windows 切号流程在探测 Antigravity 进程时可能卡住**：为 PowerShell 进程探测增加 5 秒超时，并在超时/失败后自动回退到 `sysinfo` 扫描，避免阻塞切号链路。
- **“切号成功但启动失败”现在可前端可见**：当账号落盘切换完成但启动 Antigravity 失败时，后端会返回明确错误信息，前端可直接提示失败原因。
- **全平台官方 LS 解析统一改为基于已配置 Antigravity 启动路径**：唤醒/验证在 Windows/macOS/Linux 均从 `antigravity_app_path` 推导 LS（按平台扩展目录与文件名优先级匹配）；若缺失则统一返回 `APP_PATH_NOT_FOUND:antigravity`，在执行前触发现有路径设置引导。

---
## [0.9.3] - 2026-02-27

### 修复
- **Linux（含 Arch）AppImage 因静态资源绝对路径导致空白页**：Vite 构建产物改为相对资源路径（`base: "./"`），确保 AppImage 内可正确加载前端 JS/CSS。

### 变更
- **发布流程文档口径对齐当前完成标准**：更新 `docs/release-process.md`，将“远端分支 + 远端标签”定义为发版完成；GitHub Actions 与发布资产更新改为发版后异步流程。

---
## [0.9.2] - 2026-02-27

### 变更
- **Windows 唤醒/验证改为执行前预检运行时就绪状态**：为“立即测试”和“批量验证”增加前后端预检门禁，先校验官方 LS 是否可用，不再在请求发出后才失败。
- **Windows 官方 LS 路径改为基于已配置的 Antigravity 启动路径推导**：运行时从 `antigravity_app_path` 推导 `resources/app/extensions/antigravity/bin` 下的 LS，按固定文件名优先级匹配，并在同目录内兜底匹配。

### 修复
- **缺失路径引导前置触发**：当 Windows 缺少 Antigravity 路径或 LS 二进制时，会在执行唤醒前直接触发现有 `app-path-missing` 引导，避免网关启动后出现 500 才报错。

---
## [0.9.1] - 2026-02-27

### 新增
- **桌面端公告系统**：新增完整公告能力链路，包含 Tauri 公告命令、前端 store/service/type 与公告中心 UI（列表/详情弹窗、未读角标、已读标记、刷新、弹窗公告、图片预览、tab/url/command 动作处理）。
- **开发调试公告源控制**：新增本地覆盖文件支持（`~/.antigravity_cockpit/announcements.local.json`）与 Debug 工作区公告源（`announcements.json`），用于 `npm run tauri dev` 调试，同时持久化已读记录与缓存文件。
- **仓库级公告种子文件**：新增仓库根目录 `announcements.json`，内置欢迎公告与反馈动作，便于本地调试并与远端公告源结构保持一致。

### 变更
- **普通用户公告策略改为远端优先**：非开发/运行时构建默认不再读取本地覆盖公告文件，统一走远端公告（含缓存与失败回退）。
- **仪表盘页头操作区调整**：将仪表盘右上角日期展示替换为内嵌“公告”按钮；公告入口改为仪表盘上下文显示，不再全局全页悬浮。
- **v0.9.0 公告内容已补齐全语言**：新增/补齐 `announcements.json` 中该公告的 17 种语言标题、摘要、正文与动作文案，确保各语言环境都能看到对应本地化内容。
- **GitHub Copilot 用量展示对齐（仪表盘 + 托盘）**：用量解析切换为结构化快照口径（`completions` / `chat` / `premium_interactions`），补充 `Included` 语义处理，并在仪表盘卡片与托盘摘要中新增 `Premium` 维度展示。
- **公告/托盘文案覆盖补齐**：为全部语言文件新增 `announcement.*` 文案键，并在托盘文案映射中补充 `Included` 与 GitHub Copilot 指标标签（`Inline` / `Chat` / `Premium`）。

---
## [0.9.0] - 2026-02-27

### 新增
- **独立账号验证工作台**：新增 Antigravity「账号验证」页面，支持按模型批量验证账号、实时进度、验证历史落库、批次详情查看，以及 `全部/成功/需要验证/失败` 状态筛选。
- **官方对齐的唤醒/验证链路**：新增 `本地网关 + 官方 Language Server 协议` 通道，按 `StartCascade` / `SendUserCascadeMessage` / `GetCascadeTrajectory` / `DeleteCascadeTrajectory` 执行，用于对话唤醒与账号验证调用。
- **403 验证快捷操作**：在“需要验证”结果中提供验证地址展示与快捷操作（`立即验证`、复制验证地址、复制调试信息），便于用户自助完成验证。

### 变更
- **模型列表规则统一**：唤醒任务模型选择、账号验证模型选择、配额相关模型展示统一按官方 `agentModelSorts[].groups[].modelIds` 生成；官方列表不可用时回退固定 6 个推荐模型。
- **Antigravity 分组展示收敛为 3 组**：默认分组调整为 `Claude / Gemini Pro / Gemini Flash`，移除 `Gemini Image` 分组并兼容清理旧映射，避免重复分组展示。
- **账号验证页交互与隐私展示对齐**：支持批量勾选/删除验证记录、可手动关闭结果提示，并与账号总览隐私开关联动（邮箱脱敏展示一致）。
- **GitHub Copilot（VS Code 口径）展示对齐**：套餐映射中 `individual` 统一归并为 `PRO`；用量展示改为按 `quota_snapshots.completions/chat/premium_interactions` 解析，卡片与表格新增 `Premium requests` 维度并支持 `Included` 展示。
- **唤醒任务自定义时间交互优化**：自定义时间保持“时间选择器 + 快速输入”交互；空值不再展示默认时间；输入但未点击“添加”的自定义时间也会参与“下次触发预览”和任务保存。

---
## [0.8.13] - 2026-02-24

### 新增
- **macOS 独立 Dock 图标显示开关**：在“设置 > 通用”中新增“是否隐藏 Dock 图标（仅 macOS）”选项，可与关闭/最小化行为独立控制。
- **macOS 窗口行为设置多语言文案补齐**：为 `minimizeBehavior`、`hideDockIcon` 相关选项补充多语言键。

### 变更
- **macOS 窗口行为配置模型拆分**：本地配置新增持久化字段 `minimize_behavior`、`hide_dock_icon`，并接入 Tauri 系统命令与 WebSocket 配置写入；应用启动时会按已保存配置应用 Dock 激活策略。
- **标签编辑弹窗样式优化（重点增强暗色主题）**：优化暗色背景、边框、标签样式、删除按钮，以及输入框/占位符/禁用态表现。
- **OAuth 授权 URL 参数精简**：生成授权链接时移除 `include_granted_scopes=true` 参数。

### 修复
- **macOS Dock 图标显示设置保存后立即生效**：修改 Dock 图标显示选项后会立即重新应用 macOS 激活策略，无需重启应用。
- **语言切换写配置不再丢失 macOS 新字段**：WebSocket 语言切换写回配置时会保留 `minimize_behavior`、`hide_dock_icon`，避免被意外重置。

---
## [0.8.12] - 2026-02-22

### 新增
- **GitHub Release + Homebrew Cask 一键发布脚本**：新增 `scripts/release/publish_github_release_and_cask.cjs` 与 `npm run release:github-and-cask`，支持 `universal.dmg` 构建、GitHub Release 上传与 `Casks/cockpit-tools.rb` 更新（含 `--skip-build` / `--skip-gh` / `--skip-cask` / `--dry-run` 等参数）。

### 变更
- **启动路径探测策略优化**：应用启动时改为先读取本地配置，仅探测未配置路径的平台，并使用延迟 + 错峰执行，降低启动阶段集中调用系统探测命令的概率。
- **发布流程文档补充 Homebrew 场景**：更新 `docs/release-process.md`，补充 `universal` 构建推荐方式、`SHA256SUMS` 生成示例、GitHub CLI/Rust target 前置条件及 cask 更新顺序说明。
- **Release 工作流恢复 Homebrew Cask 自动更新**：`release.yml` 恢复 `update-homebrew-cask` 任务，基于已发布的 `*_universal.dmg` 自动计算 `sha256`、更新 `Casks/cockpit-tools.rb` 并创建 cask PR。
- **仅自动合并 cask 自动生成 PR**：Release 工作流现仅对 `automation/update-cask-v*` 分支创建的 Homebrew cask PR 启用自动合并（squash + 删除分支），不影响其他普通 PR。

### 修复
- **Windows 启动黑色命令行窗口闪烁**：修复 VS Code 路径注册表回退探测中 `cmd /c reg query` 未隐藏窗口的问题，后台命令改为隐藏执行，减少部分 Windows 用户启动时出现多个黑色窗口闪现。
- **品牌名与套餐标签误翻译**：修复非英语语言中品牌名/产品名与原始套餐标签被本地化的问题，恢复 `Cockpit Tools`、`Antigravity`、`Codex`、`GitHub Copilot`、`Windsurf` 以及 `accounts.tier.*`、`codex.plan.*`、`kiro.plan.*` 的原始显示值。
- **翻译校验误报品牌名**：为多语言校验脚本补充品牌名英文复用白名单，避免后续再次将品牌名误判为“未本地化”。

---
## [0.8.11] - 2026-02-22

### 变更
- **Antigravity 配额后端获取流程对齐 Antigravity.app**：统一 `loadCodeAssist` / `onboardUser` / `fetchAvailableModels` 的 Cloud Code 域名选择逻辑（按 Antigravity 风格路由），后端请求补充透传 `cloudaicompanionProject`，`onboardUser` 改为“先 `POST` 再按 operation `GET` 轮询”（500ms 轮询间隔）。本地配额 API 缓存仍保留，同时缓存前的后端获取流程已完成对齐。

---
## [0.8.10] - 2026-02-22

### 新增
- **Windsurf 新增邮箱密码导入方式**：在 Windsurf 添加账号弹窗中新增“邮箱密码”页签，并接入 Firebase 登录流程以自动写入本地 Windsurf 账号。

### 变更
- **Windsurf Credits 口径改为月配额语义**：`availablePromptCredits` / `availableFlexCredits` 统一按“月总额度”解释，剩余额度按 `total - used` 计算。
- **密码登录输入处理调整**：邮箱仍会做 `trim` 归一化，密码改为保留原始输入（不再 `trim`），避免改写合法凭据。

### 修复
- **Windsurf 密码登录文案补齐多语言键**：补充 `windsurf.addModal.password` 与 `windsurf.password.*` 语言键，避免界面出现回退文案。
- **密码登录日志隐私修复**：移除 Windsurf 邮箱密码登录日志中的明文邮箱输出，降低 PII 泄露风险。

---
## [0.8.9] - 2026-02-21

### 新增
- **五平台账号卡片支持直接显示标签**：Antigravity、Codex、GitHub Copilot、Windsurf、Kiro 的网格卡片现可直接展示账号标签，便于快速识别账号用途。

### 变更
- **卡片标签展示规则统一**：各平台卡片标签统一为紧凑展示规则（最多显示 2 个标签，超出显示 `+N`）。

### 修复
- **Release 校验和上传流程不再依赖本地 git 仓库**：在校验文件上传任务中补充 `GH_REPO` 上下文，修复 `fatal: not a git repository` 导致的上传失败。

---
## [0.8.8] - 2026-02-21

### 变更
- **Codex 配额窗口改为按窗口存在性展示**：Codex 配额展示不再固定强制两行，改为依据接口 `primary_window` / `secondary_window` 是否存在动态显示。
- **Codex 窗口标签改为官方风格规则**：窗口标签统一按实际窗口分钟动态显示为 `5h`、`Weekly`、`Xd`、`Xh`、`Xm`。
- **Codex 应用多开账号选择新增订阅徽章**：Codex 应用多开中的绑定账号下拉/列表，现同时展示 `FREE/PLUS/PRO/TEAM/ENTERPRISE` 订阅徽章，降低免费账号识别歧义。
- **手动检查更新增加明确反馈**：点击“检查更新”后会显示检查中状态，并在无新版本或检查失败时给出明确提示，避免“点击无反应”。
- **Release 流程自动上传校验文件**：GitHub Release 流程新增自动生成并上传 `SHA256SUMS.txt`，无需手动补传校验文件。

### 重构
- **提取并复用 Codex 配额窗口统一逻辑**：Codex 账号页、仪表盘卡片与 Codex 应用多开共用同一套窗口标签与显示判断逻辑，避免多处规则漂移。

---
## [0.8.7] - 2026-02-21

### 变更
- **新增 UNKNOWN 套餐展示与筛选**：当账号订阅等级缺失时，不再回退为 `FREE`，统一按 `UNKNOWN` 展示；账号筛选下拉新增 `UNKNOWN` 独立筛选项。
- **UNKNOWN 徽章改为红色警示样式**：`UNKNOWN` 与正常 `FREE` 在视觉上明确区分，便于快速识别订阅识别异常账号。
- **配额详情弹窗徽章展示一致性优化**：配额详情弹窗始终显示套餐徽章，订阅缺失时也会显示 `UNKNOWN`。

### 修复
- **刷新后不再保留旧订阅等级**：移除后端“新配额无 tier 时保留旧 `subscription_tier`”逻辑，避免历史 `PRO/ULTRA` 被误保留。
- **订阅识别失败日志可诊断性增强**：订阅识别失败会明确输出 `UNKNOWN` 原因（含状态码/响应片段与 loadCodeAssist 上下文），可区分接口异常与“成功返回但无 tier”两类场景。

---
## [0.8.6] - 2026-02-21

### 变更
- **模型分组自动归类支持忽略版本号**：新增前缀/模式匹配，Claude 与 Gemini 模型按家族归组，不再依赖预置精确 ID。
- **“其他模型”归类优化**：Claude Sonnet/Opus 变体与 Gemini x Pro/Flash/Pro Image 变体会自动归入目标默认分组，不再落入 `其他模型`。
- **Gemini 默认分组名称升级**：默认分组展示名从 `G3-Pro`、`G3-Flash`、`G3-Image` 调整为 `Gemini Pro`、`Gemini Flash`、`Gemini Image`。

### 修复
- **旧分组名称兼容迁移**：读取历史配置时，旧 `G3-*` 分组名会自动迁移为新的 Gemini 命名。

---
## [0.8.5] - 2026-02-19

### 新增
- **Kiro 账号封禁状态识别**：新增对 Kiro 账号暂停/封禁（banned）状态的自动检测。配额刷新时若 API 返回封禁信息（如 403 FORBIDDEN），账号将自动标记为 `banned` 并记录原因。

### 变更
- **封禁账号 UI 展示**：账号卡片与表格新增 🔒 封禁标签（`forbidden` 状态徽章），卡片同时标灰显示，提升视觉区分度。
- **封禁账号操作限制**：封禁账号的切号按钮置灰，仪表盘推荐算法与配额预警建议均自动排除封禁账号。
- **批量刷新跳过封禁账号**：全量刷新时自动跳过已封禁账号，减少无效请求，并在日志中记录跳过数量。
- **配额预警排除封禁账号**：若当前账号处于封禁状态，不触发配额预警弹窗。

### 修复
- **错误状态区分**：配额刷新失败（`error`）与封禁（`banned`）现分别记录，避免所有刷新失败均被标记为错误状态。

---
## [0.8.4] - 2026-02-19

### 变更
- **Kiro JSON 导入支持原始快照格式**：导入链路现已支持 Kiro 风格原始 JSON 对象/数组（如 `accessToken`、`refreshToken`、`expiresAt`、`provider`、`profileArn`、`usageData` 等字段），并自动映射为本地标准账号结构。
- **Kiro 导入解析与 OAuth 快照逻辑对齐**：JSON 导入改为复用 OAuth/本地导入同一套快照解析路径，提升邮箱、用户标识、登录来源、套餐与额度字段的解析一致性。

### 修复
- **导入时间格式兼容增强**：Kiro 导入时可正确解析 `YYYY/MM/DD HH:mm:ss` 格式的过期时间（例如 `2026/02/19 02:01:47`）。
- **加赠额度到期天数回退补齐**：新增 `freeTrialExpiry` 字段回退解析，用于推导 Kiro Add-on 到期天数。

---
## [0.8.3] - 2026-02-18

### 变更
- **托盘平台矩阵补齐 Kiro**：托盘平台排序/显示与账号数量聚合已纳入 Kiro，并新增 Kiro 托盘账号摘要展示（套餐、Prompt/Add-on 剩余额度与重置时间）。
- **Kiro 上线兼容旧托盘布局**：读取旧版四平台托盘配置时，仅在“历史默认布局”场景自动补入 Kiro；若用户已自定义显示或顺序，则保持用户选择不被覆盖。
- **账号页套餐标签统一原始值**：Antigravity/Codex/GitHub Copilot/Windsurf 的账号卡片、表格与筛选项统一直接展示后端/本地原始 plan/tier 值，不再做本地化映射。

### 修复
- **自动切号阈值边界修复**：自动切号触发条件由严格小于阈值改为小于等于阈值（`<=`），避免刚好命中阈值时漏触发。

---
## [0.8.2] - 2026-02-18

### 变更
- **OAuth 回调服务加固**：重写本地 OAuth 回调服务器，改为循环处理请求模式，自动忽略非回调请求（如 favicon），仅对 `/oauth-callback` 路径做处理；新增 CORS 预检（OPTIONS）支持及未匹配路由的 404 响应。
- **OAuth CSRF 防护**：授权 URL 新增每次流程唯一的 `state` 参数，回调服务器在接收时校验 state 一致性，防止跨站请求伪造。
- **OAuth 流程超时与清理**：新增 OAuth 回调等待超时机制；超时或失败后自动清理流程状态并返回用户可读的重试提示。
- **OAuth 回调地址归一化**：OAuth 重定向地址由 `127.0.0.1` 统一为 `localhost`，提升跨浏览器/系统的重定向兼容性。
- **账号身份匹配逻辑重构**：将原先的纯 email 匹配替换为多因子精确匹配（`session_id` → `refresh_token` → `email + project_id`），upsert 场景额外保留单 email 兼容回退。
- **Google 用户 ID 持久化**：OAuth `UserInfo` 新增解析并存储 Google `id` 字段，登录完成时写入账号数据。

---
## [0.8.1] - 2026-02-17

### 变更
- **套餐标签改为原始值展示**：Antigravity/Codex/GitHub Copilot/Windsurf/Kiro 的账号卡片与表格订阅标签改为直接显示后端/本地原始 plan/tier 值，仅保留现有样式映射。
- **平台页签改为固定默认文案**：平台账号页的页签文案（账号总览/应用多开）改为直接使用默认值，避免不同语言环境下被平台分组翻译覆盖导致展示不一致。
- **平台名称统一使用原始标识**：共享平台名称渲染统一为 `Antigravity`、`Codex`、`GitHub Copilot`、`Windsurf`、`Kiro`。
- **Codex 切号启动行为可配置**：新增 `codex_launch_on_switch` 配置并打通后端配置模型、设置页与快速设置，可控制切换 Codex 后是否自动启动/重启 Codex App。

### 修复
- **首页隐私开关一致性**：仪表盘账号邮箱已接入与账号页/实例页同一隐私开关，并补充 focus/visibility/storage 同步，确保脱敏状态一致。
- **OpenCode 切号凭证同步可靠性**：修复 GPT 切号后未有效替换 OpenCode 登录凭证的问题，避免运行中仍停留在旧账号会话。(#51)
- **仪表盘卡片布局平衡性**：修复 Dashboard 中 Antigravity 账号卡片宽度表现，减少右侧明显留白并提升整体视觉平衡。(#49)

---
## [0.8.0] - 2026-02-17

### 新增
- **第五个平台上线**：Kiro 正式加入平台矩阵，支持与 Antigravity、Codex、GitHub Copilot、Windsurf 统一管理。
- **核心能力已完整接入**：Kiro 支持 OAuth/Token/JSON/本地导入、切号、配额刷新、应用多开与启动路径配置。
- **平台层能力重构**：实例服务、账号 Store 与页头 Tabs 已抽象为通用平台组件，后续新平台接入成本更低。
- **重点修复**：修复 Kiro 导入账号 ID 的路径穿越风险，并补齐多语言缺失键，改善阿拉伯语等非默认语言的展示一致性。

---
## [0.7.3] - 2026-02-15

### 新增
- **托盘平台布局持久化**：新增托盘布局配置文件（`tray_layout.json`）与 `save_tray_platform_layout` 命令，可保存托盘显示平台、排序和排序模式。
- **布局弹窗托盘显示开关**：平台布局管理新增 `菜单栏显示` 开关，并同步补齐该能力相关的多语言键。
- **托盘平台覆盖扩展**：托盘新增 GitHub Copilot 与 Windsurf 子菜单，支持账号/配额摘要和直接导航。

### 变更
- **托盘菜单架构重构**：托盘菜单改为动态多平台渲染，支持自动/手动排序与“更多平台”分组展示。
- **托盘刷新触发点补齐**：GitHub Copilot/Windsurf 的刷新、OAuth 完成、Token 导入、切号流程完成后会立即刷新托盘；语言变更也会触发托盘重建。
- **前端托盘事件处理增强**：`tray:refresh_quota` 改为一次触发 Antigravity、Codex、GitHub Copilot、Windsurf 四个平台刷新；托盘导航新增 `github-copilot`、`windsurf` 目标支持。
- **平台布局同步策略**：新增前端到后端的托盘布局防抖同步机制，并在应用初始化时执行一次同步。

### 修复
- **托盘可见性过滤正确性**：修复托盘平台过滤逻辑，已关闭的平台不会被默认补回；当未选择任何托盘平台时会显示空态提示。
- **日志隐私增强**：日志输出会自动脱敏邮箱地址，降低敏感标识暴露风险。

---
## [0.7.2] - 2026-02-14

### 新增
- **分组管理“其他模型”分桶**：新增自动汇总的 `其他模型` 分组，用于展示账号配额中发现的非默认模型。
- **授权模式模型黑名单过滤**：分组管理新增按模型 ID/显示名过滤黑名单，排除受限的 Gemini 2.5/chat 相关模型。
- **Claude Opus 4.6 映射覆盖**：将 `claude-opus-4-6-thinking` 与 `MODEL_PLACEHOLDER_M26` 纳入默认/推荐模型映射及唤醒任务推荐列表。

### 变更
- **分组配置迁移策略**：读取分组配置时改为增量补齐缺失的默认映射/名称/排序，同时保留用户自定义配置。
- **分组弹窗数据来源**：账号页向分组管理弹窗传递实时模型 ID 与显示名，提升模型名展示和“其他模型”归类准确性。
- **模型展示顺序对齐**：账号配额展示顺序已对齐，Claude 分组纳入 Claude Opus 4.6。

### 修复
- **分组管理多语言补齐**：已补齐全部语言的 `group_settings.other_group`，避免缺失键回退。

---
## [0.7.1] - 2026-02-14

### 新增
- **多平台配额预警链路**：新增 Antigravity、Codex、GitHub Copilot、Windsurf 的配额预警计算与事件派发，按平台识别模型/额度指标。
- **配额预警设置项**：在设置页和快速设置中新增配额预警开关与阈值配置，并同步补齐多语言键。
- **全局弹窗基础能力**：新增可复用的全局弹窗状态/Hook/组件（`useGlobalModal` + Zustand + `GlobalModal`），用于跨模块提示和预警操作。
- **通知能力接入**：接入 Tauri 通知能力到运行时与 capability，并补齐 macOS 点击通知回到主窗口的处理。

### 变更
- **配额刷新联动预警**：Codex/GitHub Copilot/Windsurf 的单账号与全量刷新成功后，会自动执行配额预警检查。
- **预警载荷模型**：`quota:alert` 载荷新增 `platform` 字段，前端弹窗“快捷切号”会按平台路由到对应切号流程和页面。
- **设置输入交互升级**：刷新间隔与阈值配置改为“预设 + 行内数字输入”模式，支持 Enter/失焦提交。
- **配置模型贯通**：`quota_alert_enabled` 与 `quota_alert_threshold` 已贯通命令读写和 WebSocket 语言保存链路。
- **日志保留策略**：日志初始化时会自动清理超过 3 天的 `app.log*` 过期文件。

### 修复
- **预警监听重复注册**：修复 React 异步退订时机导致的 `quota:alert` 监听重复注册风险。
- **0% 阈值一致性**：运行时阈值归一化改为支持 `0%`，与前端可选项保持一致。

---
## [0.7.0] - 2026-02-12

### 新增
- **Windsurf 全链路能力**：新增 Windsurf 从账号到实例的完整能力，包含 OAuth/Token/本地导入、账号持久化、配额同步、切换注入启动与多开命令。
- **Windsurf 前端模块**：新增 Windsurf 账号页、实例页、服务层/状态层/类型层，并补齐独立图标与导航资产。
- **仪表盘接入 Windsurf**：仪表盘新增 Windsurf 统计与账号卡片，支持与其它平台一致的快捷刷新/切换操作。
- **平台布局管理能力**：新增平台布局管理弹窗与布局状态存储，用于平台显示与排序管理。

### 变更
- **导航结构扩展**：侧边栏与路由结构扩展为支持 Windsurf 与平台布局入口。
- **设置模型扩展**：通用设置新增 Windsurf 自动刷新与启动路径配置，并同步到快速设置交互。
- **Windows 探测链路升级**：应用路径探测增强为多源探测，并加入 PowerShell `-File` 回退与 VS Code 注册表专项探测。

### 修复
- **Windows 探测稳定性**：改进命令输出为空/异常时的处理，降低 VS Code/Windsurf 路径探测漏判。
- **配额刷新容错**：刷新失败时保留历史有效配额快照，避免界面配额被错误清零。
- **切号/注入稳定性**：增强绑定注入与启动路径不匹配场景的处理和诊断能力。

---
## [0.6.10] - 2026-02-10

### 新增
- **隐私截图模式**：在 Antigravity/Codex/GitHub Copilot 的账号总览与应用多开页新增 Eye/EyeOff 开关，可对邮箱及类似标识做脱敏。
- **GitHub Copilot 一键切号链路**：新增默认 VS Code 配置目录的一键切号流程，支持注入并联动重启。
- **跨实例窗口定位能力**：补齐并多语言化 `openWindow` 操作，增强 Antigravity/Codex/VS Code 的 PID 定位与窗口聚焦能力。
- **配额/切号诊断日志**：增加刷新与切换过程的关键元信息日志，便于排障。
- **Codex 多团队身份支持**：新增基于 `account_id` / `organization_id` 的账号匹配策略，支持多团队账号并存。
- **macOS 分发后置处理**：Cask 增加 postflight 钩子，自动清理隔离属性（quarantine）。
- **发布流程模板与脚本**：新增发布规范文档、预检脚本与校验和生成脚本，便于版本发布标准化。

### 变更
- **账号总览切号统一走默认实例链路**：Antigravity/Codex/GitHub Copilot 账号总览切号统一为“PID 精准关闭 -> 注入 -> 启动”。
- **Copilot 流程对齐**：GitHub Copilot 的账号总览切号与应用多开启动逻辑对齐，统一注入与启动语义。
- **实例生命周期对齐**：Antigravity/Codex/VS Code 应用多开的启动/关闭/重启逻辑进一步统一，按受管目录匹配并跟踪 PID。
- **Windows VS Code 启动策略**：改为 `cmd /C code`，兼容 `.cmd` 启动器场景。
- **PID 解析语义对齐**：VS Code 的 PID 解析/聚焦改为 `Option<&str>` 语义（`None` 表示默认实例），与 Antigravity 保持一致，减少默认实例识别偏差。
- **文档与设置说明更新**：补充 README 与安全/设置相关说明，覆盖新切号与路径行为。
- **多语言补齐**：全语言同步新增/调整的切号、窗口定位、隐私模式及错误提示文案。

### 修复
- **错误兼容与提示链路**：完善刷新/切号的非成功状态处理与错误透传，提升异常可定位性。
- **PR 反馈修正**：增强异常处理、补齐注入链路的 SQLite 事务保护，并修复品牌文案不一致问题。
- **构建告警治理**：清理 Windows 相关编译告警，并处理/抑制历史遗留 dead code 告警。

### 移除
- **旧 Copilot 注入入口**：移除未使用的旧注入包装函数，统一收敛到实例化切号链路。

---
## [0.6.0] - 2026-02-08

### 新增
- **GitHub Copilot 账号管理**：支持 OAuth/Token/JSON 导入、配额状态、订阅标识、标签与批量操作，并提供账号总览界面。
- **GitHub Copilot 应用多开**：支持 VS Code Copilot 多实例管理，包含独立配置、启动/停止与实例生命周期管理。

### 变更
- **仪表盘与导航**：新增 GitHub Copilot 入口与总览卡片，和 Antigravity/Codex 并列展示。
- **启动路径行为**：回滚最近的路径自动重探测变更，恢复原有检测流程。

### 修复
- **Windows 构建告警**：收敛平台特定的进程处理逻辑，避免环境变量被 move 导致的编译告警。

---
## [0.5.4] - 2026-02-07

### 新增
- **Codex OAuth 登录会话命令集**：新增 `codex_oauth_login_start` / `codex_oauth_login_completed` / `codex_oauth_login_cancel`，统一以 `loginId + authUrl` 作为启动返回模型。
- **OAuth 超时事件协议**：后端新增超时事件载荷（`loginId`、`callbackUrl`、`timeoutSeconds`），用于前端做可控重试。

### 变更
- **Codex OAuth 流程对齐**：从“直接用 code 完成”调整为“会话化完成”（后端按会话缓存回调 code，前端按 `loginId` 完成登录）。
- **授权交互顺序**：先在弹窗内展示授权链接，再由用户手动点击打开浏览器。
- **超时重试交互**：超时后主按钮由 `在浏览器中打开` 切换为 `刷新授权链接`；刷新成功后自动切回 `在浏览器中打开`。
- **超时策略**：超时后不再自动循环重建授权，会话重试改为用户手动触发。
- **OAuth 日志收敛**：日志调整为会话创建/启动/超时/取消/完成等关键节点，移除冗长明细输出。

### 移除
- **旧版 Codex OAuth 命令**：移除 `prepare_codex_oauth_url`、`complete_codex_oauth`、`cancel_codex_oauth` 及前端/服务层回退链路。

### 修复
- **回调重复完成风险**：前端增加会话与并发保护，降低回调重复触发导致的二次完成竞态。
- **超时样式重复问题**：合并弹窗超时态展示，修复重复红色错误区样式。

---
## [0.5.3] - 2026-02-06

### 新增
- **空白实例初始化方式**：新建实例新增初始化方式单选（复制来源实例 / 空白实例），支持只创建空目录。
- **未初始化引导弹窗**：空白实例在未初始化时点击绑定账号会弹出引导弹窗，支持“立即启动”完成初始化。
- **实例排序控件**：应用多开工具栏新增排序字段（创建时间 / 启动时间）与正序/倒序切换。
- **应用内删除确认弹窗**：实例删除确认改为应用内弹窗（含右上角关闭），不再依赖系统确认框。

### 变更
- **实例状态模型扩展**：Antigravity/Codex 实例返回数据新增 `initialized` 状态，前后端统一使用。
- **绑定流程约束**：未初始化实例禁止绑定账号（前端置灰 + 后端校验），并返回明确错误提示。
- **实例列表布局优化**：状态独立成列并紧挨实例列；操作列改为 sticky 覆盖层，小窗口下始终可见且不透底。
- **下拉交互分离**：列表中的账号下拉改为 portal（容器外）渲染，弹框内下拉保持容器内渲染，避免裁切和样式串扰。
- **PID 展示逻辑**：实例未运行时不再显示 PID。
- **启动后自动刷新**：实例启动后增加约 2 秒延迟刷新，减少“已初始化但列表仍显示待初始化”的滞后。
- **国际化补齐**：补齐并对齐 17 种语言的相关新键（初始化方式、待初始化提示、排序等）。

### 修复
- **删除确认卡住问题**：修复在特定交互状态下删除确认框点击无响应的问题。

---
## [0.5.2] - 2026-02-06

### 变更
- **账号切换绑定同步**：切换 Antigravity 账号后，默认实例绑定账号会自动同步为当前所选账号。
- **Codex 账号切换绑定同步**：切换 Codex 账号后，默认 Codex 实例绑定账号会自动同步为当前所选账号。
- **实例账号下拉交互**：实例列表内联账号下拉改为统一开关状态控制，同一时间仅展开一个下拉菜单。
- **实例页面 UI 优化**：优化列表/表格布局、内联账号选择器可读性，以及深色模式和移动端展示效果。

## [0.5.1] - 2026-02-05

### 新增
- **唤醒调度后端同步**：新增调度同步命令，并提供后端历史记录加载/清理接口。
- **下载目录辅助**：新增获取下载目录的系统接口。
- **启动路径管理**：通用设置新增 Codex 启动路径，并提供启动路径探测/设置命令。

### 变更
- **唤醒历史存储**：历史记录改为后端持久化，保留数量提升至 100 条。
- **macOS 启动策略**：优先直接执行可执行文件（可拿 PID），失败后 `.app` 走 `open -a` 兜底。
- **重置默认路径**：改为自动探测并回填，而非清空。
- **账号切换**：启动后更新默认实例 PID；路径缺失时触发应用路径弹框事件。
- **文档**：补充 Antigravity/Codex 应用多开说明与图片占位。
- **国际化**：新增启动路径相关翻译键并保持一致性。

### 修复
- **macOS 应用选择**：优化 `.app` 选择/启动流程，减少权限错误。

## [0.5.0] - 2026-02-04

### 新增
- **Antigravity 最新版本兼容性**: 增强对 Antigravity 1.16.5+ 版本的账号切换支持。
  - 支持新的统一状态同步格式（`antigravityUnifiedStateSync.oauthToken`）。
  - 向下兼容旧版本的数据格式。
- **Antigravity 多实例支持**: 支持同时运行多个 Antigravity IDE 实例。
  - 每个实例使用独立的用户配置文件和数据目录运行。
  - 支持不同账号同时登录不同实例。
  - 通过专用管理界面创建、启动、重启和删除实例。
  - 自动检测正在运行的实例并实时显示状态。
- **Codex Mac 桌面端多实例支持**: 支持在 macOS 上同时运行多个 Codex 桌面实例。
  - 每个实例使用独立的用户配置文件和应用数据目录运行。
  - 支持不同账号同时登录不同实例。
  - 通过专用管理界面创建、启动、重启和删除实例。
  - 自动检测正在运行的实例并实时显示状态。
  - 智能重启策略：在切换账号时可选择"始终重启"、"从不重启"或"询问我"。

### 变更
- **实例管理界面**: 新增专用的实例管理页面，采用现代化列表界面。
- **导航菜单**: 在侧边栏中新增"实例管理"菜单项，可快速访问实例管理功能。

---
## [0.4.10] - 2026-01-31

### 变更
- **单账号配额刷新**：单个卡片刷新现在总是请求实时 API，不再受 60 秒缓存限制。
- **缓存目录隔离**：桌面端配额缓存目录改为 `quota_api_v1_desktop`，避免与插件端共享/覆盖。

## [0.4.9] - 2026-01-31

### 新增
- **配额错误详情**：记录账号最近一次配额错误，并在独立错误详情弹窗中展示（支持链接渲染）。
- **403 禁止状态展示**：账号被拒绝访问时显示锁定状态，并在配额区域提示。

### 变更
- **配额查询结果**：返回结构化错误信息（code/message）并写入账号状态。
- **账号状态提示**：合并禁用/刷新异常/无权限提示文案。
- **账号操作区**：收紧卡片操作按钮间距与尺寸。

### 修复
- **国际化**：补齐账号错误操作与错误详情字段的缺失翻译。

## [0.4.8] - 2026-01-30

### 新增
- **OpenCode 同步开关**：在 Codex 账号管理中加入开关，用于控制 OpenCode 同步/重启。

### 变更
- **OpenCode 认证同步**：切换账号时同步 auth.json，补齐 OAuth 字段并使用跨平台路径。
- **OpenCode 启动逻辑**：未运行则直接启动，运行中则重启。
- **AccountId 对齐**：账号 ID 提取逻辑对齐官方扩展（仅 access_token）。
- **界面文案**：OpenCode 启动路径提示去掉固定默认路径文案。

### 修复
- **i18n**：补齐缺失翻译并确保各语言键一致。

## [0.4.7] - 2026-01-30

### 新增
- **授权接口缓存**：缓存授权接口原始响应，落盘到 `cache/quota_api_v1`。
- **缓存来源标记**：接口缓存新增 `customSource` 字段，用于标记写入来源。
- **缓存命中日志**：配额刷新新增缓存命中/过期日志。

### 变更
- **旧缓存桥接**：旧缓存读取逻辑改为读取新的接口缓存，保持启动期快速回显。

## [0.4.6] - 2026-01-29

### 新增
- **更新通知**：更新弹窗现在会显示更新内容，支持中英文本地化。

### 修复
- **国际化**：修复 Codex 添加账号弹窗中缺失的翻译（OAuth、Token、导入选项卡）。
- **可访问性**：改进 FREE 订阅标签的对比度，提升浅色模式下的可读性。
- **国际化**：修复删除标签确认对话框中硬编码的中文字符串。

---
## [0.4.3] - 2026-01-29

### 新增
- **Codex 标签管理**：新增 Codex 账号全局标签删除功能。
- **账号过滤与标签**：
  - 支持账号标签管理，可为账号添加/删除标签。
  - 支持按标签过滤账号列表。
- **紧凑视图**：
  - 新增账户列表紧凑视图模式，显示更紧凑的信息。
  - 支持在紧凑视图中查看账号禁用及警告状态图标。
  - 支持在紧凑视图中自定义模型分组显示。

### 优化
- **智能推荐**：优化仪表盘推荐算法，自动排除已禁用、受限或无模型的无效账号。
- **界面优化**：
  - 优化紧凑视图的交互体验。
  - 移除列表视图中冗余的标签渲染，提升界面整洁度。

## [0.4.2] - 2026-01-29

### 新增
- **更新弹框**：检查更新统一为弹框提示，支持从“关于”页直接触发。
- **刷新频率**：新增 Codex 账号自动刷新频率设置（默认 10 分钟）。
- **账号警告**：账号刷新失败时在列表中标记警告，支持凭证无效提示。

### 变更
- **更新体验**：更新提示样式统一为非透明弹窗，风格与现有弹框一致。

## [0.4.1] - 2026-01-29

### 新增
- **关闭确认弹窗**：新增关闭窗口确认弹窗，支持最小化/退出并可记住选择。
- **关闭行为设置**：在 设置 → 通用 中支持配置默认关闭行为。
- **托盘菜单**：新增系统托盘菜单，提供导航快捷入口与配额刷新操作。
- **排序增强**：支持按分组配额重置时间排序，以及 Codex 周配额/5 小时配额重置时间排序。

### 变更
- **国际化**：补齐关闭弹窗、关闭行为与重置时间排序的 17 种语言翻译。
- **界面优化**：为新关闭弹窗及相关布局做了样式优化。

## [0.4.0] - 2026-01-28

### 新增
- **可视化仪表盘**: 全新的仪表盘界面，提供 Antigravity 和 Codex 账号状态的一站式总览。
- **Codex 支持**: 全面支持 Codex 账号管理。
  - 查看 5小时 (Hourly) 和周 (Weekly) 配额。
  - 自动识别账号订阅计划 (Basic, Plus, Team, Enterprise)。
  - 独立的账号列表和卡片视图。
- **品牌重塑**: 项目正式更名为 **Cockpit Tools**。

### 变更
- **字体优化**: 默认字体切换为 **Inter**，提升阅读体验。
- **文档更新**: 全面更新 README 文档，增加最新截图和结构化的功能概览。
- **国际化**: 更新所有 17 种语言的翻译，覆盖新的仪表盘和 Codex 功能。

## [0.3.3] - 2026-01-24

### Added
- **账号管理**: 新增按创建时间排序功能。账号现在默认按创建时间倒序排列（新创建的在前）。
- **数据库**: 为 `accounts` 表新增了 `created_at` 字段，支持精确的账号追踪。
- **国际化**: 为全部 17 种语言完善了"创建时间"相关的翻译支持。

## [0.3.2] - 2026-01-23

### Added
- **工程化**: 新增版本号自动同步脚本。`package.json` 版本号现在会自动同步到 `tauri.conf.json` 和 `Cargo.toml`。
- **工程化**: 新增 Git pre-commit 钩子，强制要求在版本变更时更新 Changelog。

## [0.3.1] - 2026-01-23

### Changed

- **Qoder 和 Qoder CN** 在添加账号时选择导入来源，在账号切换弹框中选择客户端。客户端和实例的初始化提示可直接打开对应应用。
- **维护**: 常规版本更新与依赖维护。

## [0.3.0] - 2026-01-22

### 新增
- **模型分组管理**: 新增分组管理弹窗，支持自定义模型分组显示名称。
  - 四个固定分组：Claude 4.5、G3-Pro、G3-Flash、G3-Image。
  - 自定义分组名称会应用到账号卡片和排序下拉菜单。
  - 分组配置本地持久化，首次启动时自动初始化。
- **账号排序**: 为账号列表新增排序功能。
  - 默认按综合配额排序。
  - 支持按特定分组配额排序（如按 Claude 4.5 配额）。
  - 分组配额相等时，按总配额进行二次排序。
- **国际化**: 为全部 17 种支持语言添加了排序和分组管理相关翻译。

### 变更
- 账号卡片上的模型名称现在动态反映自定义分组名称。
- 移除"其他"分组显示，简化分组模型。
- 解耦桌面应用与 VS Code 插件之间的分组配置。

---

## [0.2.0] - 2026-01-21

### 新增
- **更新检查**: 实现通过 GitHub Releases API 自动检查更新。
  - 应用启动时自动检查新版本（默认每 24 小时检查一次）。
  - 发现新版本时，右上角弹出精美的毛玻璃风格通知卡片。
  - 在 **设置 → 关于** 页面新增手动"检查更新"按钮，支持实时状态反馈。
  - 点击通知或下载按钮可直接跳转到 GitHub Release 页面下载。
- **国际化**: 为全部 17 种支持语言添加了更新通知相关翻译。

---

## [0.1.0] - 2025-01-21

### 新增
- **账号管理**: 完整的账号管理功能，支持 OAuth 授权。
  - 通过 Google OAuth 授权流程添加账号。
  - 支持从 Antigravity Tools (`~/.antigravity_tools/`)、本地 Antigravity 客户端或 VS Code 插件导入账号。
  - 导出账号为 JSON 格式，便于备份和迁移。
  - 支持删除单个或多个账号，带确认提示。
  - 支持拖拽排序账号列表。
- **配额监控**: 实时监控所有账号的模型配额。
  - 卡片视图和列表视图两种显示模式。
  - 按订阅类型（PRO/ULTRA/FREE）筛选账号。
  - 自动刷新，可配置刷新间隔（2/5/10/15 分钟或禁用）。
  - 一键快速切换账号。
- **设备指纹**: 全面的设备指纹管理功能。
  - 生成新指纹，支持自定义名称。
  - 捕获当前设备指纹。
  - 将指纹绑定到账号，实现设备模拟。
  - 从 Antigravity Tools 或 JSON 文件导入指纹。
  - 预览指纹配置详情。
- **唤醒任务**: 自动化账号唤醒调度系统。
  - 创建多个唤醒任务，支持独立控制。
  - 支持定时、Crontab 和配额重置三种触发模式。
  - 多模型和多账号选择。
  - 自定义唤醒词和最大 Token 限制。
  - 触发历史记录，包含详细日志。
  - 全局唤醒开关，快速启用/禁用。
- **Antigravity Cockpit 集成**: 与 VS Code 插件深度集成。
  - WebSocket 服务器实现双向通信。
  - 支持从插件端远程切换账号。
  - 账号导入/导出同步。
- **设置**: 完善的应用设置功能。
  - 语言选择（支持 17 种语言）。
  - 主题切换（浅色/深色/跟随系统）。
  - WebSocket 服务配置，支持自定义端口。
  - 数据目录和指纹目录快捷入口。
- **国际化**: 完整的国际化支持，覆盖 17 种语言。
  - 🇨🇳 简体中文, 🇹🇼 繁體中文, 🇺🇸 English
  - 🇯🇵 日本語, 🇰🇷 한국어, 🇻🇳 Tiếng Việt
  - 🇩🇪 Deutsch, 🇫🇷 Français, 🇪🇸 Español, 🇮🇹 Italiano, 🇵🇹 Português
  - 🇷🇺 Русский, 🇹🇷 Türkçe, 🇵🇱 Polski, 🇨🇿 Čeština, 🇸🇦 العربية
- **界面体验**: 现代精致的用户界面。
  - 毛玻璃设计风格，配合流畅动画。
  - 响应式侧边栏导航。
  - 深色模式支持，无缝主题切换。
  - 原生 macOS 窗口控件和拖拽区域。

### 技术栈
- 基于 Tauri 2.0 + React + TypeScript 构建。
- 使用 SQLite 数据库进行本地数据持久化。
- 使用系统钥匙串安全存储凭证。
- 跨平台支持（当前以 macOS 为主，Windows/Linux 计划中）。
