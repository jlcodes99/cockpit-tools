# 平台账号接入 Codex Provider Gateway

Cockpit 的 Provider Gateway 可以把部分平台账号作为本地、可复用的上游来源提供给 Codex 等客户端。

## ZCode 支持范围

当前 Native Rust 网关支持 **ZCode API Key 和 OAuth 账号**：

- ZCode 账号仍保存在加密的 `zcode_accounts` 存储中；
- Codex 只保存 `apiCredentialKind` 与 `apiCredentialRef`，不保存 API Key 或 OAuth Token；
- 请求发送前，Native Rust 网关按引用读取 ZCode 账号，在内存中生成认证头；
- API Key 账号使用 Z.ai/BigModel Anthropic endpoint 与 `x-api-key`；
- Z.ai OAuth 个人账号（Start Plan）使用 ZCode Plan Anthropic endpoint 与 ZCode session JWT；
- BigModel OAuth 账号（Coding / Team Plan）需要项目 API Key，Cockpit 当前未收集该字段，在绑定、网关预检与实际请求三个入口 fail closed，并提示改用 BigModel API Key 账号；
- 绑定和每次推理前都检查已保存的订阅记录，只有活跃套餐明确属于个人 Start Plan 时才使用 OAuth。缺少记录时请在 ZCode 页面刷新额度；
- Gateway 不自行使用 `refresh_token` 刷新凭据。失效时 fail closed，并提示用户回到 ZCode 面板重新登录；
- 使用已有的 Responses → Anthropic Messages 转换和流式适配；
- 若选择旧 sidecar 网关，会显式拒绝该账号，不会把凭据或外部引用写入 sidecar 配置。

ZCode OAuth 的请求头和 Plan 路由遵循 ZCode 客户端契约；Cockpit 不依赖外部 provider 进程，也不复制其他工具的账号存储。

## WorkBuddy 与 Antigravity

从平台账号打开 Codex 启动预览，选择默认、已有或新建实例，再选模型和思考程度。每份实例配置分别保存可选的 Codex OAuth 登录和生图来源。对话使用所选平台账号，生图由指定的图片来源执行。

切换时只准备实例配置。启动客户端或 CLI 时，Cockpit 为目标实例启动本机网关。共享 API 服务单独管理，添加、移除共享成员与删除 Codex 连接互不影响。详见[启动和迁移说明](workbuddy-codex-native-tools.md)。

在同一 Codex 实例手动切换账号或平台后，目标账号会收到续聊所需的消息、附件和工具结果。切回曾用账号时，网关会核对历史并补齐缺少的部分。共享 API 服务自动换号只选择同平台、同模型且在授权范围内的成员。指定账号的实例不会自动改用其他账号。

网关优先使用请求中已有的历史。本机托管实例通过回环连接、当前密钥和实例凭据校验后，可按对话索引只读恢复对应的 Codex 历史。其他 API 客户端使用本机加密的有限历史，不会因提供对话 ID 而取得 Codex 本机历史。原生 CLI 工作目录也可能包含对话内容。可在数据管理中预览并清理缓存。自动维护会跳过使用中的会话，清理 30 天未使用的数据，超过 1 GiB 时优先回收较旧的运行缓存。

## 使用方式

在 ZCode 账号页的 API Key 或 OAuth 账号卡片上选择「接入 Codex 网关」。这会创建一个可删除、可独立配置模型目录的 Codex 供应商账号；重复操作会复用同一条绑定记录。
