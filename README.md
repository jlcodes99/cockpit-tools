# Cockpit Tools

[English](README.en.md) · [Portuguese (BR)](README.pt-br.md) · [한국어](README.ko.md) · 简体中文

[![GitHub stars](https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold)](https://github.com/jlcodes99/cockpit-tools)
[![GitHub downloads](https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue)](https://github.com/jlcodes99/cockpit-tools/releases)
[![GitHub release](https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat)](https://github.com/jlcodes99/cockpit-tools/releases)
[![GitHub issues](https://img.shields.io/github/issues/jlcodes99/cockpit-tools)](https://github.com/jlcodes99/cockpit-tools/issues)

一款**通用的 AI IDE 账号管理工具**，目前支持 **Antigravity IDE**、**Codex**、**GitHub Copilot**、**Windsurf**、**Kiro**、**Cursor**、**Grok CLI**、**CodeBuddy**、**CodeBuddy CN**、**Qoder**、**Qoder CN**、**Trae**、**TraeWork**、**Trae CN**、**TraeWork CN**、**Zed**、**ZCode**、**T3 Code**、**Orca** 和 **WorkBuddy AI**，并支持多账号多实例并行运行。


> 本工具旨在帮助用户高效管理多个 AI IDE 账号，支持一键切换、配额监控、自动唤醒与应用多开并行运行，助您充分利用不同账号的资源。

**功能**：一键切号 · 多账号管理 · 应用多开 · 配额监控 · 唤醒任务 · 插件联动 · GitHub Copilot 管理 · Windsurf 管理 · Kiro 管理 · Cursor 管理 · Grok CLI 管理 · CodeBuddy 管理 · CodeBuddy CN 管理 · Qoder / Qoder CN 管理 · Trae 套件管理 · Zed 管理 · ZCode 管理

**WorkBuddy AI 国际版**（macOS、Windows）：支持浏览器授权、本机或 JSON 导入、积分余额和桌面客户端切号。

**Gemini 桌面版**（仅 macOS）支持账号授权、额度和 AI 点数查询、切号和启动，以及账号备注的 JSON 导入和导出。

**T3 Code**：在统一列表中管理已接入的提供方账号，添加、移除或设置默认账号，并查看真实订阅与剩余额度。启动 T3 Code 后，可在聊天输入框查看当前账号的额度。

**Orca**：支持默认实例 9 个受支持平台的账号关联（含本地 Codex API 服务）、工作区与运行参数管理、账号代理同步、本机 Orca Codex / Claude Code 配置导入，以及本地 Token 用量统计和仪表盘 / 托盘配额展示。

**语言**：支持 18 种语言

🇺🇸 English · 🇨🇳 简体中文 · 繁體中文 · 🇯🇵 日本語 · 🇩🇪 Deutsch · 🇪🇸 Español · 🇫🇷 Français · 🇮🇹 Italiano · 🇰🇷 한국어 · 🇧🇷 Português · 🇷🇺 Русский · 🇹🇷 Türkçe · 🇵🇱 Polski · 🇨🇿 Čeština · 🇸🇦 العربية · 🇻🇳 Tiếng Việt · 🇮🇩 Bahasa Indonesia

**官方支持平台**：macOS、Windows、Linux。

---

## 赞助商

<table>
  <tr>
    <td width="120" align="center">
      <a href="https://apikey.fan/register?aff=COCKPIT">
        <img src="src/assets/icons/apikey-fun.png" alt="APIKEY.FUN" width="72" />
      </a>
    </td>
    <td>
      <a href="https://apikey.fan/register?aff=COCKPIT"><strong>APIKEY.FUN</strong></a> 是一家专业的企业级 AI 中转站，致力于为企业和个人开发者提供稳定、高效、低成本的 AI 模型 API 接入服务。平台支持 Claude、OpenAI、Gemini 等主流热门模型，价格低至官方原价的 7%。<a href="https://apikey.fan/register?aff=COCKPIT"><strong>通过 Cockpit 专属链接注册</strong></a>。
    </td>
  </tr>
  <tr>
    <td width="120" align="center">
      <a href="https://roxybrowser.cn?code=0326VTDA">
        <img src="src/assets/icons/roxybrowser.jpg" alt="RoxyBrowser" width="96" />
      </a>
    </td>
    <td>
      <a href="https://roxybrowser.cn?code=0326VTDA"><strong>RoxyBrowser（Roxy浏览器）</strong></a> 是面向多账号运营与 AI 自动化场景的指纹浏览器，支持独立浏览器指纹环境、Cookie / 存储隔离、Roxy 原生住宅 IP、团队协作与 API / MCP 自动化能力，适合需要管理 AI 账号矩阵、降低账号关联风险、提升长期使用稳定性的用户。通过 Cockpit <a href="https://roxybrowser.cn?code=0326VTDA"><strong>邀请链接</strong></a> 注册或购买，可享受 10% 粉丝折扣。
    </td>
  </tr>
</table>

---

## 功能概览

### 1. 仪表盘 (Dashboard)

全新的可视化仪表盘，为您提供一站式的状态概览：

- **十六平台支持**：同时展示 Antigravity IDE、Codex、GitHub Copilot、Windsurf、Kiro、Cursor、Grok CLI、CodeBuddy、CodeBuddy CN、Qoder、Trae、TraeWork、Trae CN、TraeWork CN、Zed 与 ZCode 的账号状态
- **配额监控**：实时查看各模型剩余配额、重置时间
- **快捷操作**：一键刷新、一键唤醒
- **可视化进度**：直观的进度条展示配额消耗情况

> ![Dashboard Overview](docs/images/dashboard_overview.png)

> 界面截图更新于 2026-11-02，使用 Cockpit Tools v1.3.78 实机拍摄；账号信息已隐藏。

### 2. Antigravity 账号管理

- **统一账号入口**：从账号页打开启动弹框，选择 Antigravity、Antigravity IDE 或官方 CLI（`agy`）。可以仅切号，也可以切号后启动。CLI 支持指定工作目录。
- **共享登录**：IDE 2.6 起，默认 IDE、采用系统凭据的 App 和使用 Google 登录的 `agy` 可以共用登录凭据。旧版 IDE 使用独立的本地登录状态。
- **CLI 独立登录**：选择账号 → Antigravity CLI → 勾选「为 CLI 使用独立登录」→「独立启动」。可在桌面端保持账号 A，同时用账号 B、C 分别运行官方 `agy`（1.5.22 起）。每个账号使用单独的主目录、配置、历史和本地登录文件，工作目录仍可自选。移入回收站时会尝试清除该账号的独立登录文件，保留历史。已运行的进程不会被强制退出。未勾选时沿用共享登录。
- **账号导入**：支持 OAuth 授权、Refresh Token 和插件同步。粘贴令牌、批量文本或导入 JSON 时自动识别授权方式。优先用官方 `agy` 刷新并核对账号。若未安装或版本过低，旧版或未标明授权方式的令牌会通过 Google OAuth 刷新，再向 Google 查询账号邮箱。统一授权仍需 `agy`。
- **唤醒任务**：定时唤醒 AI 模型，提前触发配额重置周期

> ![Antigravity IDE Accounts](docs/images/antigravity_list.png)
>
> *(唤醒任务)*
> ![Wakeup Tasks](docs/images/wakeup_detail.png)

#### 2.1 Antigravity 应用多开

在同一个多开页面内可以分别管理 App 和 IDE 实例。点击实例的启动按钮，可选择对应客户端的桌面实例，也可在终端中启动 CLI。

使用独立 SQLite 登录状态的旧版 IDE 支持多账号多实例并行运行。IDE 2.6 起采用共享登录，独立实例目录仅隔离项目和本地设置。

- **独立账号**：使用独立登录的旧版 IDE 可以为各实例绑定不同账号
- **并行项目**：多实例同时处理不同任务/项目
- **参数隔离**：支持自定义实例目录与启动参数

> ![Antigravity IDE Instances](docs/images/antigravity_instances.png)

### 3. Codex 账号管理

- **专属支持**：专为 Codex 优化的账号管理体验
- **配额展示**：清晰展示 Hourly 和 Weekly 配额状态
- **计划识别**：自动识别账号 Plan 类型 (Basic, Plus, Team 等)
- **原生下一步预测（Tab）**：可在 Codex 增强设置中为本地 API 接入开启，默认关闭；使用当前对话的供应商和模型，额外消耗 API 额度。保存后通过 Cockpit 重启目标 Codex 实例生效，详见[功能说明](docs/codex-native-predictions.md)。
- **ChatGPT 官方授权**：在“API 服务 → 管理成员（添加账号）”中主动选择官方通道，可在独立弹框中为已有 Codex 账号绑定 OpenAI Sign in with ChatGPT 授权。打开后自动准备并显示授权链接和手动回调输入，可复制链接、使用无痕窗口或手动提交回调；授权窗口可以取消；未加入服务的账号仅保存授权，不会自动加入。卡片和添加账号列表以紧凑的「官」标识显示官方授权绑定状态；有效绑定始终高亮，不受是否加入 API 服务影响，服务成员状态单独显示。API 服务选择“官方优先”后，优先使用已绑定的官方授权；遇到可安全重试的授权拒绝、通道或连接异常时，先尝试同账号原有的本地 OAuth 通道，再沿用当前 Key 范围内的账号池规则。“仅本地”保留明确选择；回退不解除授权，仍执行账号、模型、额度、并发与代理限制。已输出内容或执行状态不明的请求不重放。资格拒绝会暂停官方通道，检查或重新授权后可恢复；临时错误按退避时间重新尝试官方。官方通道按默认速度发送，不传递 Fast/超快等速度覆盖；此适配不视为授权拒绝，也不触发回退或暂停模型。若随后因真实异常回退本地，则保留原始速度选择，由本地上游决定是否支持。请求记录显示原始速度、官方默认速度适配、源账号、实际拒绝、预检或暂停跳过、本地尝试、上游请求 ID 与最终结果；上游回报的档位单独保留，不据此推断实际加速。鹈鹕测智和手动、定时唤醒优先使用原账号绑定的官方第三方授权，未绑定时沿用原通道，不依赖 API 服务是否启动或加入集合。测智与唤醒在已绑定但失效时仍提示处理授权，不静默改用原凭据，不换号或重复生成。服务成员始终使用原账号，成员弹框在账号名和优先级之间用下拉选择“官方优先 / 仅本地”，其余字段位置不变；未授权时选择官方会打开授权弹框，成功后更新草稿，取消保持原方式。勾选和保存集合均不弹引导，保存时统一提交成员与接入方式，关闭弹框仍保留已完成的账号授权。本版本取消启动、页面进入和普通账号添加时的官方授权自动提示及新功能提醒；没有官方授权时默认使用本地网关，已有明确接入方式仍保留。后续可在“API 服务 → 管理成员（添加账号）”中选择接入方式或进入授权管理，统计区和总览工具栏不再单独放入口。名称、套餐、额度和分组始终沿用原账号资料。不改变原 Codex 客户端登录、切号或实例绑定；两套凭据独立加密保存并自动刷新。首次授权完成后直接保存并绑定；授权及加入流程无需选择模型、唤醒或发送测试推理。移除 API 服务成员会保留授权和上次接入方式，重新加入时直接复用，必要时自动续期。授权作为原账号的附加能力，列表只保留“授权/管理授权”，管理操作打开独立弹框；管理与重新授权不会自动加入服务。切换接入方式保留服务成员及 Key 范围和优先级；解除官方授权时明确选择改用本地网关或暂停，成员继续保留。暂停仅影响当前 API 服务，Rust 引擎会阻止该成员处理新请求，不改客户端登录；只有显式移出服务才移除成员。检查授权不会生成回复；官网撤销后会在检查、请求或续期时识别，不提供实时撤销通知。官方通道生图固定禁止。Rust 原生引擎通过官方公共 Responses HTTP/SSE 调用，支持本地 function/custom 工具、客户端工具发现和结果回传；工具由客户端执行，网关不代为执行本地操作。客户端 WebSocket 由本地网关转为 HTTP/SSE，连续对话仅使用经过调用者与账号归属校验的本地历史，未知 `previous_response_id` 仍需补齐完整 `input`。套餐通道不提供 compact、音频或官方未开放的托管工具。未知订阅不显示 Free；本地请求与 Token 统计仅代表本服务用量，剩余套餐额度和授权在 ChatGPT 设置中查看与管理。
- **混合账号池中的 Tool Search**：如果第三方 Responses 账号也提供同名模型，却没有声明支持 Tool Search，Codex 可能在首轮请求中内联全部工具定义。要让该模型只走本地 Codex OAuth 通道，在 API 服务的「禁用模型」中为每个冲突的第三方账号添加该模型 ID（例如 `gpt-6.3-astra`）。规则对使用该账号的所有 Key 生效，其他模型仍可使用该账号。若只希望限制一个客户端，请为它创建独立 Key，在「账号轮转范围 → 自定义账号池」中仅选择兼容账号。
- **自动能力兜底**：当前账号不支持请求能力时，API 服务自动在当前 Key 已授权的账号池中寻找兼容账号，无需单独开启或填写备用名单。候选继续受模型映射、配额及并发限制；未知能力先由当前上游处理，不发起付费探测。换号会发送必要的对话内容并消耗目标账号额度，请求详情保留相关证据。仅对明确执行前拒绝、历史完整且可安全迁移的请求换号；不重放已输出或执行状态不明的请求，不丢弃私有文件、向量库、容器引用或不兼容密文。Files、向量库和容器管理接口不属于此功能。
- **Claude 模型网关**：在 Codex「模型供应商」选择 Anthropic 协议，填写网关地址与 Key，选择 `x-api-key` 或 Bearer 鉴权；可从剪贴板导入 Claude Code settings 或桌面端 Gateway 配置，获取或手动填写模型目录。将对应 API Key 账号加入 API 服务后，模型会进入服务目录及接管的 Codex 模型选择器。Claude 协议行为参考 CLIProxyAPI `9717e325`：Rust 引擎支持流式回复、客户端工具发现、function/custom/namespace 与 MCP 工具回传、网页搜索结果及引用回放，以及 `/responses/compact` 和会话内压缩。搜索结果按调用方、账号与会话缓存，便于在 Codex 保存历史时缺少专有字段的情况下继续回放；压缩使用当前 Claude 模型生成摘要并保存为可继续使用的状态。终端、文件修改和多 Agent 等客户端工具仍由 Codex 执行并受其权限控制。结构化输出采用格式指令适配，不保证严格 JSON Schema 约束；网页搜索需要上游开放相应工具，Claude 协议适配本身不会增加生图等上游未提供的服务端能力。
- **API 服务**：统一由宿主内的 Rust 引擎运行，支持 Responses HTTP/SSE/WebSocket、上下文压缩及 Chat Completions、Claude、Gemini、Ollama 协议兼容。旧 Go/legacy 选择自动迁移，保留账号池、代理、设置、端口、API Key 与历史记录；实例网关继续按 profile 隔离。已移除 Go 引擎和切换入口，不再依赖 Go 工具链或 sidecar。
- **请求身份对照**：Rust 的请求记录「详情」可对照客户端原始 `Session-Id`、`Thread-Id`，以及每次上游尝试使用的请求头、账号和传输方式。关闭或清除正文快照仍保留这些本地诊断信息；客户端未提供与历史未采集分别显示，不按当前配置补填旧记录。这些头值不代表上游已接收请求。
- **自动续接上下文**：Rust 默认自动尝试续接历史对话，支持切换账号，缺少本地归属记录不再单独阻断请求。调用方、账号池权限及 profile 隔离继续生效。完整 Responses 历史原样保留，包括 reasoning、compaction、工具与子 Agent 密文及 `item.id`／`call_id`；不解密、不丢弃，也不以摘要替代。完整自包含 `input` 可在授权目标账号建立新的上游 Session／Thread，保留客户端 Thread；增量请求继续使用有效上游状态、完整检查点或 WebSocket 历史，缺失上下文或上游明确拒绝时仍可能失败并保留原历史。Rust 在转发完整官方 Agent 通信工具调用前登记消息密文归属；缺少记录的历史通信密文也自动尝试续接，新的续接归属仅在有效完整响应后保存。Rust 保留本地 `codex_native_api/identity.sqlite` 明文／密文历史缓存，实例网关使用各 profile 隔离目录内的 `native-identity.sqlite`，独立于正文诊断／快照开关。缓存上限为每个检查点 8 MiB、总计 64 MiB 和 128 个检查点，淘汰不删除会话或密文归属。重放可能增加输入 token，上游对跨账号密文的接受情况仍待真实请求验证。失败不覆盖已成功代次，已成功代次在升级和重启后保留；新的上游对话不改变目标账号身份。
- **语音反代**：支持 Codex backend 实时语音路由与 `/transcribe` 转写入口，并提供 `/v1/audio/transcriptions`、`/v1/audio/translations`、`/v1/audio/speech` 及无 `/v1` 的别名。OAuth 转写使用 ChatGPT backend：兼容入口支持 `file`、`language` 和 JSON／纯文本返回，`model` 仅作为兼容字段，实际模型由 backend 决定；字幕时间戳、流式转写及其他音频操作需使用支持相应接口的 API Key 供应商。原生 `/transcribe` 请求保留原有 multipart 参数，供应商侧未指定模型时使用 `gpt-4o-mini-transcribe`。请求上限为 26 MiB，超时为 2 分钟，音频内容不写入请求快照。只处理实际发送到本地网关的请求；客户端仍直连官方转写服务或自行限制麦克风时，不会因设置模型供应商而自动改走本地网关。 OAuth 转写可能被上游拒绝（包括 `403 cloudflare challenge`），本地适配无法保证上游接受。API 服务绑定的 Codex 客户端保留原生听写入口与转写流程，是否显示和可用由客户端原生能力与设置决定；Cockpit 不接管听写或强制启用麦克风。当前官方实时语音按钮仍要求 ChatGPT 登录态；网关实时语音从账号池选择 OAuth，不要求该账号就是绑定账号，尚未开放纯 API Key 实时语音路由。

> ![Codex Accounts](docs/images/codex_list.png)

通过 Codex API 调用 ACP 代理时，若代理报告了正数的上下文占用，可读取 Responses 对象的 `metadata.cockpit_acp_context_used` 和可选的 `metadata.cockpit_acp_context_window`（流式请求见 `response.completed` 的 `response.metadata`）。两者为十进制字符串，单位为 token。缺失表示未知。即使没有单步 `usage` 也可显示占用，请勿将其计入本轮消耗。

#### 3.1 Codex 应用多开

**Windows 插件授权**　部分插件通过浏览器回到 `codex://`，Windows 可能启动默认实例。若发起连接的实例仍显示未连接，且默认实例日志出现 `pending_state_missing`，请在默认实例使用目标账号发起并完成连接。需要在独立实例访问 GitHub 时，可在该实例单独配置 GitHub MCP Server（STDIO）并完成其自身授权。这不会连接桌面版 GitHub 插件。请勿复制或转发授权回调链接。

**退出 Cockpit 后 Codex 断网**　使用官方账号直登时，在账号代理中选择「使用客户端原设置」，然后重启对应的 Codex 实例。网络允许直接访问时也可选择「强制直连」。如果实例绑定的是本地 API 服务，实际请求仍需经过 Cockpit，请保持服务运行。

Codex 同样支持多账号多实例并行运行。比如同时打开两个 Codex，分别绑定不同账号，分别处理不同项目，互不影响。

- **独立账号**：每个实例绑定不同账号并独立运行
- **并行项目**：多实例同时处理不同任务/项目
- **参数隔离**：支持自定义实例目录与启动参数
- **批量续跑** 在「应用多开 → 会话续跑」选择桌面实例，启用续跑，将目标设为「停止前所有正在执行的会话」并填写提示词。通过 Cockpit 切号、重启或先停止再启动时，前后台会话会按实例分别核对。只向本次中断且未自行恢复的原会话各发送一次提示。已结束、有新回合、仍在运行或等待审批及输入的任务会跳过。
- **运行中自动切号** 默认关闭。默认桌面实例启用自动切号和切号后启动 Codex 后，可在快捷设置开启「允许任务运行期间自动切号」。达到阈值且有可用账号时，倒计时期间可取消或选择等任务结束。此时按实际中断的会话恢复，使用已启用的续跑提示，否则使用默认提示。原有四种目标在其他操作中保持原行为。

启动进度会逐条显示恢复结果。可取消尚未发送的提示，或单独重试确认未发送成功的会话。结果不确定时请先核对原会话，Cockpit 不会重发可能已送达的请求。上述功能依赖 Cockpit 启动的桌面实例，无法完整识别运行状态时不会强制自动切号。

> ![Codex Instances](docs/images/codex_instances.png)

### 4. GitHub Copilot 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入
- **配额视图**：展示 Inline Suggestions / Chat messages 使用情况与重置时间
- **订阅识别**：自动识别 Free / Individual / Pro / Business / Enterprise 等计划类型
- **批量管理**：支持标签与批量操作

#### 4.1 GitHub Copilot 应用多开

基于 VS Code 的 Copilot 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 5. Windsurf 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入与本地导入
- **配额视图**：展示 Plan、User Prompt credits、Add-on prompt credits 与周期信息
- **批量管理**：支持标签与批量操作
- **切号注入**：支持切号后注入并启动 Windsurf

#### 5.1 Windsurf 应用多开

支持 Windsurf 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 6. Kiro 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入与本地导入
- **配额视图**：展示 Plan、User Prompt credits、Add-on prompt credits 与周期信息
- **批量管理**：支持标签与批量操作
- **切号注入**：支持切号后注入并启动 Kiro

#### 6.1 Kiro 应用多开

支持 Kiro 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 7. Cursor 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入与本地导入
- **配额视图**：展示 Total Usage、Auto + Composer、API Usage、On-Demand 与周期信息
- **批量管理**：支持标签与批量操作
- **切号注入**：支持切号后注入并启动 Cursor

#### 7.1 Cursor 应用多开

支持 Cursor 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭


### 8. Grok CLI 账号管理

- **OAuth 授权**：支持 xAI 官方 OIDC device flow，在浏览器完成验证后自动保存账号
- **接入 Codex API 服务**：在 **Grok CLI** 页面完成 OAuth 授权，再打开 **Codex → API 服务 → 添加账号**，按 **Grok** 筛选、勾选账号并保存。Cockpit 会创建与该 Grok 账号绑定的供应商条目，并为服务准备 xAI 凭据。
- **API Key 与第三方接口**：支持官方 xAI API Key，也支持配置 OpenAI 兼容的第三方 `Base URL` 与模型 ID；配置写入账号专属 `config.toml`，密钥只在启动对应 CLI 进程时通过环境变量注入
- **导入与脱敏导出**：可从默认 `~/.grok/auth.json` 或指定 JSON 导入官方凭据；账号页导出及通用账号备份均不含 access token/refresh token，不能用于恢复登录，迁移时需单独导入官方 `auth.json`
- **真实切号**：将选中账号按 Grok CLI 官方 registry 格式写回默认 `~/.grok/auth.json`，并保留文件中其他 registry scope
- **配额与套餐**：查询官方 billing/user/subscriptions 接口，展示周期、用量、产品配额和套餐原始值，并记录 Grok Code 访问能力
- **Token 维护**：支持 access token 自动刷新、refresh token rotation 与配额预警

#### 8.1 Grok CLI 多实例

Grok CLI 默认实例通常直接沿用官方 `~/.grok` 目录，启动时不设置 `GROK_HOME`；受管实例使用独立目录。API Key 账号（含第三方接口）为避免被官方 OAuth session 抢占凭据优先级，也始终通过账号专属 `GROK_HOME` 启动。

- **账号绑定**：默认实例可跟随当前账号，每个受管实例可绑定不同账号
- **运行隔离**：受管实例的 `auth.json`、`config.toml`、工作目录与启动参数互相独立
- **终端启停**：支持生成或执行终端启动命令、停止实例与批量关闭
- **目录保护**：非默认实例目录仅允许位于默认受管根目录；删除时移入回收站，历史配置中的外部目录只解除登记且不会被写入或删除

### 9. CodeBuddy 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入
- **配额视图**：支持配额查询、周期信息与加量包展示
- **批量管理**：支持标签与批量操作
- **切号注入**：支持切号后注入并启动 CodeBuddy

#### 8.1 CodeBuddy 应用多开

支持 CodeBuddy 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 10. CodeBuddy CN 账号管理

- **账号导入**：支持 OAuth 授权、Token/JSON 导入与本机客户端导入
- **配额视图**：展示套餐与用量状态，并支持跳转官方网页查看配额详情
- **批量管理**：支持标签与批量操作
- **切号注入**：支持切号后按客户端本地认证存储规则注入并启动 CodeBuddy CN
- **桌面版和 CLI 启动**：在账号总览点击「启动」后选择桌面版或 CLI。CLI 按账号记住工作目录，未检测到时可查看安装指引。

#### 9.1 CodeBuddy CN 应用多开

支持 CodeBuddy CN 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

#### CLI

- 在 CodeBuddy 或 CodeBuddy CN 的账号总览选择账号，即可启动官方 `codebuddy` CLI。需预先安装 [CodeBuddy Code CLI](https://www.codebuddy.cn/docs/cli/installation)。
- 在对应版本的「应用多开」切换到 CLI，可管理绑定该版本账号的命名实例。每个实例拥有自己的工作目录和 CLI 配置。

### 11. Qoder 账号管理

- **账号导入**：支持本机导入与 JSON 导入
- **配额视图**：展示 Credits 使用、剩余额度与套餐原始值
- **批量管理**：支持标签、筛选、导出与批量删除/刷新
- **切号注入**：支持切号后注入并启动 Qoder

#### 10.1 Qoder 应用多开

支持 Qoder 多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 12. Trae 账号管理

- **账号导入**：支持本机导入与 JSON 导入
- **配额视图**：展示套餐原始值、美元消耗/总额度与重置时间
- **批量管理**：支持标签、筛选、导出与批量删除/刷新
- **Trae 套件**：支持 Trae、TraeWork、Trae CN、TraeWork CN 默认客户端的本机导入与切号注入，默认独立展示，可在顶部布局中手动分组
- **切号注入**：支持切号后按各客户端真实落盘规则写回并启动目标客户端

#### 11.1 Trae 应用多开

支持原 Trae 客户端多实例管理，支持独立配置与生命周期控制。

- **独立配置**：每个实例拥有独立的用户目录
- **快速启停**：一键启动/停止/强制关闭实例
- **窗口管理**：支持打开实例窗口与批量关闭

### 13. Zed 账号管理

- **账号导入**：支持官方 OAuth 授权、JSON 导入与本机当前登录状态导入
- **配额视图**：展示订阅状态、Edit Predictions、Token Spend、Spend Limit 与账期结束时间
- **批量管理**：支持标签、筛选、导出与批量删除/刷新
- **切号注入**：支持切号后按 Zed 客户端真实落盘规则应用账号，并可按需重启官方客户端

### 14. ZCode 账号管理

- **官方登录**：关闭 ZCode 后，可在 Cockpit 内置授权窗口完成 Z.ai 或 BigModel OAuth；窗口直接拦截 `zcode://` 官方回调并保存账号
- **导入导出**：支持读取本机 `~/.zcode/v2/credentials.json` 加密凭据、JSON 导入导出与账号备份
- **配额视图**：查询订阅套餐与按模型拆分的额度，并保留套餐原始值
- **批量管理**：支持标签、搜索、套餐筛选、导出与批量删除/刷新
- **真实切号**：按 ZCode 官方凭据格式加密并回写默认客户端登录数据

#### 13.1 ZCode 应用多开

支持 ZCode 多实例管理，每个受管实例使用独立的 Electron 用户数据、会话数据和 ZCode 数据目录。

- **账号绑定**：每个实例可绑定不同账号，也可跟随当前账号
- **独立运行**：实例凭据和业务数据互相隔离
- **生命周期管理**：支持启动、停止、聚焦与批量关闭实例

### 15. 通用设置

- **个性化设置**：主题切换、语言设置、自动刷新间隔
- **平台配置**：统一管理 Grok CLI / CodeBuddy CN / Qoder / Trae 套件 / Zed / ZCode 等平台配置与配额预警

> ![Settings](docs/images/settings_page.png)

---

## 安全性与隐私（简明版）

下面是最关心的几个问题，尽量用直白语言说明：

- **这是本地桌面工具**：不需要单独注册平台账号，也不依赖项目自建云端来存你的账号列表。
- **数据主要保存在本机**：
  - `~/.cockpit_tools`：各平台账号、公共配置、日志、备份与实例配置；开发环境使用 `~/.cockpit_tools_dev`，`COCKPIT_TOOLS_DATA_DIR` 可指定自定义目录
  - 可选的主窗口样式：在当前数据目录创建自己编写的 UTF-8 文件 `custom.css`（最大 256 KiB），重启后生效。移走文件并重启可恢复默认样式。只使用可信样式，它们可以隐藏或改变重要提示。符号链接、包含反斜杠、`@import` 或 `url()` 等资源引用的文件会被跳过。
  - 已有安装会在后台自动为 `~/.antigravity_cockpit` / `~/.antigravity_cockpit_dev` 建立新名称的兼容入口（Unix 符号链接 / Windows 目录联接），无需手动迁移。旧物理目录和已有实例路径保留，两入口读写同一数据；当前会话保持原路径，后续启动使用新入口。无法建立链接时继续使用旧目录；新旧均为独立目录时保留旧目录，不自动合并或覆盖
  - 受管实例默认位于公共目录的 `instances/<平台>`；Windows 部分平台的实例位于 `%APPDATA%\.cockpit_tools\instances\<平台>`，其旧目录同样自动兼容；自定义目录保持原样
  - `~/.codex`：Codex 官方当前登录 `auth.json`
  - `~/.grok`：Grok CLI 官方默认实例与当前登录 `auth.json`
  - `~/.zcode/v2`：ZCode 官方当前登录加密凭据与配额缓存
  - 已保存的 2FA 及查询历史在应用数据目录的 `mfa_vault.sqlite` 中加密保存，APIKEY.FUN 保存的密钥写入加密文件 `apikey_fun_vault.json`。加密材料保存在应用数据目录中的私有密钥文件，旧 WebView 数据在迁移期间保留。
  - 系统应用数据目录下 `com.jlcodes.cockpit-tools`：宿主应用的 WebView 状态等；历史 `com.antigravity.cockpit-tools` 目录仅用于旧数据兼容导入
- **Grok CLI 凭据不加密**：access token/refresh token 以明文 JSON 保存在本机，主要依赖操作系统账号隔离与本地文件权限保护；Unix 系统上凭据目录设为 `0700`、凭据文件设为 `0600`。脱敏导出不包含 token，不能作为登录备份
- **WebSocket 默认仅本机访问**：监听 `127.0.0.1`，默认端口 `19528`，可在设置中关闭或改端口。
  首选端口被占用时，备用端口也仅监听 `127.0.0.1`。WSL 插件无法通过 Windows 主机的局域网或虚拟网卡地址连接，请在 Windows 上运行插件，或使用能访问 Windows 回环地址的 WSL 网络配置。
- **什么时候会联网**：OAuth 登录、Token 刷新、配额查询、版本更新检查等官方接口请求。
- **macOS 隐私权限弹窗说明**：在 Cockpit Tools 中启动 Codex/agent 后，如果 agent 执行的 shell 命令访问桌面、文稿、下载、照片等受保护目录，macOS 可能会把权限请求显示为“Cockpit Tools 想要访问……”。这是因为这些命令是 Cockpit Tools 启动的子进程，系统会把权限归因到宿主应用；这不等同于 Cockpit Tools 主程序主动扫描这些目录。是否允许取决于你是否信任当前 agent 任务和它将要执行的命令；不确定时可以选择拒绝，或先把项目放在普通工作目录中运行。
- **实用安全建议**：
  1. 不使用插件联动时，可关闭 WebSocket 服务。
  2. 不要把用户目录直接打包分享；备份前注意脱敏 token 文件。
  3. 在公共或共用电脑上，使用后删除账号并退出应用。

### WebSocket 账号切换 API

`request.switch_account` 支持明确选择 Antigravity 客户端。未传 `runtime_target`，或传 `"antigravity_ide"`，选择 IDE。IDE 2.6 起使用共享凭据，启用切号启动时通过重启加载新账号。旧版 IDE 继续使用现有启动和无感切号设置。

切换 Antigravity 桌面版及使用同一系统凭据的 `agy` CLI，可发送：

```json
{"type":"request.switch_account","payload":{"account_id":"<account-id>","request_id":"x","runtime_target":"antigravity","launch_on_switch":false}}
```

- `runtime_target: "antigravity"`：复用桌面版切号认证规则；2.0 及以上版本写入系统凭据，并同步桌面版的本地回退文件 `~/.gemini/jetski-standalone-oauth-token`，并同步已初始化的 `agy` 会话。凭据文件保留 `id_token`，Unix 权限为 `0600`。旧版桌面 App 写入本地 SQLite 登录状态。只有真实凭据及回退文件写入成功后才更新当前账号、默认实例绑定并通知切号结果。回退文件同步失败会明确报告系统凭据已写入并提示重试。
- `launch_on_switch`：仅用于 `"antigravity"`，默认 `false`；不关闭或启动客户端，已运行桌面版可能需下次启动才使用新账号。显式传 `true` 时只启动或重启桌面版。IDE 请求沿用已保存的隐式启动偏好和无感切号设置。
- `request_id`：可选，传入后返回对应的 `response.success` 或 `response.error`。不支持的目标、凭据写入失败或并发桌面切号会返回错误，不报告成功；凭据已切换但启动失败会明确报告启动错误。无效目标返回 `WS_SWITCH_TARGET_INVALID`，在 IDE 请求中传启动策略返回 `WS_SWITCH_LAUNCH_POLICY_INVALID`；并发桌面切号返回 `ANTIGRAVITY_SWITCH_BUSY`，账号准备超时返回 `ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT`。
- `ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED` 表示客户端凭据已切换，但 Tools 当前账号状态保存失败，请重试切号。共享登录会同步保存两端的默认账号绑定。

## 设置项说明（小白版）

如果你只想“能用、稳定、不折腾”，优先按“推荐值”设置即可。

### 通用设置

| 设置项 | 这是做什么的（通俗） | 推荐值 | 什么时候改 |
| --- | --- | --- | --- |
| 显示语言 | 改界面文字语言 | 你最熟悉的语言 | 只在看不懂时改 |
| 应用主题 | 改亮色/暗色外观 | 跟随系统 | 长时间夜间使用可改深色 |
| 窗口关闭行为 | 点关闭按钮后的动作 | 每次询问 | 想后台常驻选“最小化到托盘” |
| Antigravity IDE 自动刷新配额 | 后台定时更新 Antigravity IDE 配额 | 5~10 分钟 | 账号多、想更实时可改 2 分钟 |
| Codex 自动刷新配额 | 后台定时更新 Codex 配额 | 5~10 分钟 | 同上 |
| GitHub Copilot 自动刷新配额 | 后台定时更新 GitHub Copilot 配额 | 5~10 分钟 | 同上 |
| Windsurf 自动刷新配额 | 后台定时更新 Windsurf 配额 | 5~10 分钟 | 同上 |
| Kiro 自动刷新配额 | 后台定时更新 Kiro 配额 | 5~10 分钟 | 同上 |
| Cursor 自动刷新配额 | 后台定时更新 Cursor 配额 | 5~10 分钟 | 同上 |
| Grok CLI 自动刷新配额 | 后台定时刷新 token 并更新配额 | 5~10 分钟 | 同上 |
| CodeBuddy 自动刷新配额 | 后台定时更新 CodeBuddy 配额 | 5~10 分钟 | 同上 |
| CodeBuddy CN 自动刷新配额 | 后台定时更新 CodeBuddy CN 配额 | 5~10 分钟 | 同上 |
| Qoder 自动刷新配额 | 后台定时更新 Qoder 配额 | 5~10 分钟 | 同上 |
| Trae 自动刷新配额 | 后台定时更新 Trae 套件账号配额 | 5~10 分钟 | 同上 |
| Zed 自动刷新配额 | 后台定时更新 Zed 配额 | 5~10 分钟 | 同上 |
| 数据目录 | 存账号与配置文件的位置 | 默认即可 | 仅用于排查、备份 |
| Antigravity IDE/Codex/VS Code/Windsurf/Kiro/Cursor/Grok CLI/CodeBuddy/CodeBuddy CN/Qoder/Trae/Zed/OpenCode 启动路径 | 指定应用可执行文件位置 | 留空（自动检测） | 自动检测失败、或你装在自定义路径时 |
| 切换 Codex 时自动重启 OpenCode | 切换 Codex 后自动同步 OpenCode 账号信息 | 使用 OpenCode 就开启；不用就关闭 | 频繁切号且需要 OpenCode 同步时开启 |

补充说明：
- 自动刷新间隔越小，请求越频繁；若你更关注稳定，间隔可适当拉大。
- 当启用“配额重置唤醒”相关任务时，部分刷新间隔会有最小值限制（界面会提示）。

### 网络服务设置

| 设置项 | 这是做什么的（通俗） | 推荐值 | 风险/注意点 |
| --- | --- | --- | --- |
| WebSocket 服务 | 给本机插件/客户端实时通信用 | 不用插件联动就关闭 | 开启后仍是本机 `127.0.0.1` 访问 |
| 首选端口 | WebSocket 监听端口 | 默认 `19528` | 若端口冲突可改，保存后需重启应用 |
| 当前运行端口 | 实际已使用端口 | 只读查看 | 配置端口被占用时会自动回退到其它端口 |

### 三套推荐配置（直接抄）

1. **稳定省心**：自动刷新 10 分钟 + WebSocket 关闭（不用插件时）+ 路径保持默认。  
2. **高频切号**：自动刷新 2~5 分钟 + 需要联动时开启 WebSocket + OpenCode 联动开启。  
3. **安全优先**：WebSocket 关闭 + 不共享用户目录 + 定期清理不再使用的账号。  

---

## 安装指南 (Installation)

### 选项 A: 手动下载 (推荐)

前往 [GitHub Releases](https://github.com/jlcodes99/cockpit-tools/releases) 下载对应系统的安装包：

*   **macOS**: `.dmg` (Apple Silicon & Intel)
*   **Windows x64**：`_x64_en-US.msi`（推荐）、`_x64-setup.exe`，或 `x64-portable.zip`（解压即用）
*   **Windows ARM64**：`_arm64-setup.exe`

Windows 便携包解压后直接运行其中的 `Cockpit Tools.exe`（或同名主程序）。系统需要 Windows 10/11 的 Microsoft Edge WebView2 Runtime；账号和配置仍按当前 Windows 用户目录保存，不会随 ZIP 文件夹自动迁移。便携版更新时请下载新版便携 ZIP，退出旧版后完整解压并从新版目录启动。
*   **Linux**: `.deb` (Debian/Ubuntu)、`.rpm` 或 `.AppImage`

Ubuntu 20.04 无法安装当前 `.deb`，其软件源缺少 `libwebkit2gtk-4.1-0`。当前 x64 AppImage 的主程序需要 glibc 2.34，Ubuntu 20.04 提供 glibc 2.31。可使用 Ubuntu 24.04 LTS，源码构建见 [Ubuntu 24.04 编译指南](docs/build-wsl2-ubuntu24.md)。

### 选项 B: Homebrew 安装 (macOS)

> 需要先安装 Homebrew。

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

macOS 正式包的发布流程要求 Apple Developer ID 签名与公证；正常安装无需添加 `--no-quarantine`。历史未签名版本不会因流程更新而自动获得签名。

如果提示已存在应用（例如：`already an App at '/Applications/Cockpit Tools.app'`），请先删除旧版本再安装：

```bash
rm -rf "/Applications/Cockpit Tools.app"
brew install --cask cockpit-tools
```

或者直接强制覆盖安装：

```bash
brew install --cask --force cockpit-tools
```

### 🛠️ 常见问题排查 (Troubleshooting)

#### 切号后找不到 Codex 本地项目？

先查看桌面端左上角的视图选择器。如果当前是 ChatGPT（Work），请切回 **Codex** 再查看项目列表。两个视图显示的项目可能不同，切换视图后无需重新添加目录。

如果能看到会话标题却打不开正文，请先核对切换前后使用的实例和 `CODEX_HOME`。侧栏索引或项目分区只有引用。仅有索引时，需先确认原实例中是否仍有会话正文或可恢复的备份。请保留原实例和备份，避免用空目录覆盖。

#### 为什么退出 Cockpit 后 Codex 无法联网？

普通订阅账号如果要沿用自己的网络设置，在该账号的代理设置中选择 **使用客户端原设置**，再重新启动 Codex。若实例连接的是本地 API 服务，或请求必须经过本机协议网关，请保持对应服务运行。修改账号代理不会替换客户端连接的 API 地址。

#### 当前会话指定账号时提示无法转移历史？

先恢复 **自动选择**，让原账号完成未结束的工具调用。如果需要立即改用另一个账号，请新建会话。反馈时提供错误码、发生时间和是否正在使用插件即可，无需提交对话正文或令牌。

#### 如何核对不明的 Codex 额度消耗？

按相同时区对照 **额度趋势 → 明细**、官方用量和 **API 服务 → 请求日志**。按账号、实例和连接来源筛选，查看是否有内部调度、唤醒或测智请求。`会话用量` 与网关日志可能记录同一请求，不宜直接相加。网关只记录经过它的请求。反馈时请遮挡邮箱、IP 和密钥，保留时间、模型、状态及用量。

#### WSL 同步和独立启动命令有什么区别？

启用 WSL 同步并指定配置目录后，Windows 默认实例通过本地 API 服务启动时，会在后台向该目录同步连接配置。WSL 需要能访问对应的本机服务。**WSL 独立启动命令** 仅为终端里的 Codex CLI 指定独立目录，首次需自行登录，不会改变桌面端的 WSL 连接。

#### Windows：Codex 反复提示“Windows 设置未完成”？

若当前错误为 `helper_sandbox_lock_failed` 且 `.sandbox-bin` 目录访问被拒绝，请参阅[Codex Windows 沙箱临时恢复说明](docs/codex-windows-sandbox-recovery.md)。该问题已在 Codex 上游报告；恢复工具默认只读，需手动修复并保留回滚备份。


#### macOS 提示“应用已损坏，无法打开”？

新的 macOS 正式发布流程会验证 Developer ID 签名、Apple 公证和公证票据，覆盖应用、自动更新包及最终 DMG。首次打开仍可能出现“从互联网下载，是否打开”的正常确认。

如果仍提示损坏，请从[官方 Releases](https://github.com/jlcodes99/cockpit-tools/releases)重新下载已注明签名与公证的版本，核对 `SHA256SUMS.txt` 并重新安装。历史未签名包、本地开发包或被修改的应用仍可能被拦截；不要直接把安全警告视为误报，也不需要默认关闭 Gatekeeper 或移除隔离属性。问题持续时，请提供版本、芯片架构及完整提示。

---

## 开发与构建

### 前置要求

- Node.js v18+
- npm v9+
- Rust（Tauri 运行时）

### 安装依赖

```bash
npm install
```

### 开发模式

```bash
npm run tauri dev
```

### 构建产物

```bash
npm run tauri build
```

### 命令行

macOS 和 Windows 桌面包随附 `cockpit-cli`。打开 **设置 → 关于 → 命令行工具**，选择 **安装命令**，按需 **加入 PATH**，再打开一个新终端。设置页可复制验证命令。

从带有 CLI 附件的 [GitHub Release](https://github.com/jlcodes99/cockpit-tools/releases) 下载 `cockpit-cli_<版本>_linux_<架构>.tar.gz`。按机器选择 `x86_64` 或 `aarch64`，解压后运行 `./cockpit-cli list codex --json`。发布构建使用 Ubuntu 22.04（x86_64）和 Ubuntu 24.04（aarch64），运行需要系统提供 OpenSSL 3 运行库，无需桌面环境。

也可以从源码运行。脚本可用 `--json` 读取标准输出，失败时检查非零退出码和标准错误。

```bash
cargo run --locked --package cockpit-cli -- list codex --json
cargo run --locked --package cockpit-cli -- switch codex "你的账号ID" --json
cargo run --locked --package cockpit-cli -- switch cursor "你的账号ID" --json
```

#### 无桌面端查询额度

使用已保存的账号数据，无需启动桌面端。自定义数据目录时设置 `COCKPIT_TOOLS_DATA_DIR`。可指定 `codex`、`cursor`、`copilot` 或 `antigravity`，省略平台时查询以上四个平台。

```bash
cockpit-cli quota --json
cockpit-cli quota codex --refresh --json
```

默认读取缓存（`cached`）。`--refresh` 使用现有登录信息在线查询（`live`），不切换账号，查询结果仅用于本次输出。Codex API Key 不提供用量窗口。需要重新登录或设置了独立出口代理的 Codex 账号，以及已禁用或设置了独立出口代理的 Antigravity 账号会跳过在线查询。

脚本应逐个检查 `status`。刷新失败或跳过时，有缓存返回 `stale`，无缓存返回 `failed`。`unavailable` 表示没有可用数据或不支持。每个窗口的 `usedPercent` 是已用百分比，`updatedAt` 和 `resetAt` 为 Unix 秒，未知时间为 `null`。

#### 全平台账号自动化

启动与 CLI 协议版本匹配的 Cockpit Tools 桌面端后，在同一台机器、同一用户下运行以下命令。使用开发版或自定义数据目录时，CLI 也要使用对应的配置。桌面端的 Codex API 服务可以保持关闭。

```bash
cockpit-cli account platforms --json
cockpit-cli account list codex --json
cockpit-cli account quota codex "账号ID" --json
cockpit-cli account quota codex "账号ID" --refresh --json
cockpit-cli account switch cursor "账号ID" --json
cockpit-cli account list codebuddy_cn --json
cockpit-cli account list codebuddy_cn_cli --json
cockpit-cli account quota codebuddy_cn_cli "账号ID" --refresh --json
cockpit-cli account switch codebuddy_cn_cli "账号ID" --json
cockpit-cli api-service members --json
cockpit-cli api-service add "Codex账号ID" --json
cockpit-cli api-service remove "服务成员账号ID" --json
cockpit-cli pelican start "Codex账号ID1" "Codex账号ID2" --prompt "统一测试题" --model "gpt-6.3-astra" --effort low --json
cockpit-cli pelican providers --json
cockpit-cli pelican start "Codex账号ID" --mode fingerprint --model "gpt-6.3-astra" --fingerprint-tokenizer --json
cockpit-cli pelican start --mode fingerprint --provider-target "供应商ID:API密钥ID:模型ID" --fingerprint-image --json
cockpit-cli pelican active --json
cockpit-cli pelican get "批次ID" --json
cockpit-cli pelican history --json
cockpit-cli pelican cancel "批次ID" --json
cockpit-cli account tags "Codex账号ID" --add "正常" --remove "降智" --json
cockpit-cli account groups --json
cockpit-cli account group add "正常" "Codex账号ID" --json
cockpit-cli account group remove "正常" "Codex账号ID" --json
cockpit-cli account group move --from "降智" --to "正常" "Codex账号ID" --json
```

- `account platforms` 列出可用目标 ID。`account list` 返回账号 ID、显示信息、原始套餐和标签。额度与切号使用所选目标的精确账号 ID。
- `account quota` 读取已保存的额度。支持实时刷新的账号可加 `--refresh`。结果的 `quota.status` 为 `available`、`stale`、`failed` 或 `unavailable`，`quota.data` 随平台变化。上游未提供额度时保留未知状态。
- `account switch <目标> <账号 ID> --json` 复用目标客户端的切号流程。加 `--launch` 可明确要求启动或重启，例如 `cockpit-cli account switch codex <账号 ID> --launch --json`。省略时使用该平台原有行为。用 `cockpit-cli account codex-status --json` 查看默认 Codex 实例的绑定和运行状态。通过返回的 `effect`、`warnings` 或错误码核对结果。
- `cockpit-cli t3code instances --json` 列出 T3 Code 实例。`cockpit-cli t3code providers --json` 查看默认实例的提供方绑定、可选账号和缓存额度。`cockpit-cli t3code switch antigravity <账号 ID> --json` 修改默认 Antigravity 提供方账号。用 `--instance` 指定 T3 Code 实例，或用 `--provider` 指定提供方实例。已有并行提供方的账号可以排队设为默认。
- `codebuddy_cn` 和 `codebuddy_cn_cli` 的 `account list` 都列出所有已保存的国内站账号，每个账号附带缓存积分摘要。两个目标的 `account quota` 都返回同一格式的积分包明细，`platform` 为 `codebuddy_cn`，`--refresh` 可刷新数据。`quota.data` 包含剩余积分、24 小时内到期的积分和最近已知到期时间。时间戳以毫秒为单位。`unlimited: true` 表示额度不限，`expiryComplete: false` 表示到期数据不全。
- 两种查询的 `rateLimit` 来自 Cockpit 已有的模型探测结果和关联的本地 WorkBuddy 日志。每条记录包括模型（已知时）、预计恢复时间 `resetAtMs` 和确认恢复时间 `recoveredAtMs`。`reset_elapsed` 表示已到预计恢复时间，仍待确认。`not_observed` 表示没有近期记录，`unavailable` 表示暂时无法读取。查询不会发起模型探测。
- `account switch codebuddy_cn_cli` 需要本机已安装 CodeBuddy Code CLI，且运行支持该目标的新版 Cockpit 桌面端。命令使用列表中的账号 ID，在 Cockpit 配置的终端里启动国内站 CLI。账号选择只对这次启动生效。返回 `cli_launch_dispatched` 表示启动命令已交给终端。
- `api-service members` 列出全局 API 服务成员，包含成员账号 ID、来源账号 ID、接入方式和暂停状态。`add` 通过现有本地接入规则加入已保存的 Codex 账号，返回新增 ID 和跳过原因。`remove` 使用成员列表中的 `accountId`，返回实际移出的成员 ID，保留原账号。
- `pelican start <账号 ID>... --prompt <题面> --model <模型> --effort <推理档位> [--concurrency N] --json` 在桌面端发起一轮 Codex 账号测智并立即返回批次 ID；测试会消耗所选账号额度。`--mode fingerprint` 可改为模型指纹检测：支持 `--fingerprint-image` 图片题面、`--fingerprint-tokenizer` 差分分词器探测，以及通过可重复的 `--provider-target "供应商ID:API密钥ID:模型ID"` 选择已保存的模型供应商目标（可只测供应商，此时不需要账号 ID，`--model` 可省略）。指纹测试不发送 `--prompt`，`--effort` 可省略。`pelican providers --json` 列出可用于指纹测试的供应商、API 密钥和模型清单，不会返回密钥内容。`pelican active`、`pelican get <批次 ID>`、`pelican history` 查看进度与结果，`pelican cancel <批次 ID>` 停止测试。测智需要支持 `pelican_tests_v1` 的桌面端；指纹测试和供应商清单需要支持 `pelican_fingerprint_v1` 的桌面端。
- `account tags <账号 ID>... --add <标签> --remove <标签> --json` 修改一个或多个 Codex 账号的标签，至少提供一个 `--add` 或 `--remove`。标签会去除首尾空白并转为小写，最长 20 个字符，其他已有标签会保留。`account groups --json` 列出 Codex 分组和成员账号 ID；`account group add/remove/move` 通过分组 ID 或唯一分组名修改成员关系。增加和移除保留其他分组成员关系；移动只转移当前在来源分组中的所选账号，并保留无关分组。`move` 使用 `--from` 和 `--to`。这些操作需要支持 `codex_account_organization_v1` 的桌面端。
- 新命令在标准输出返回 JSON，`--json` 时使用单行格式。失败通过非零退出码和标准错误返回。旧的顶层 `list` 和 `switch` 仍可用于其原有平台的无桌面操作。

#### 本机 MCP 与技能

安装命令行工具后，可用 **复制接入提示词** 一起配置 MCP 和 Skill，也可分别复制各自的提示词。把提示词交给同一台电脑上的 AI 客户端执行。调用 MCP 的 `check_connection` 或运行 `cockpit-cli doctor --json`，可验证与当前数据配置下的 Cockpit 桌面端的连接。

在 macOS 或 Windows 的 **设置 → 关于 → 命令行工具** 安装或更新命令，然后复制 **Codex 配置** 或 **MCP JSON** 到客户端。也可以手动配置本机 MCP 客户端启动 `cockpit-cli mcp`，使用 CLI 的绝对路径。例如在 Codex 中：

```bash
codex mcp add cockpit-tools -- "/绝对路径/cockpit-cli" mcp
```

账号操作使用同机、同用户、同数据目录的 Cockpit 桌面端。工具沿用现有 CLI 的结果，可查询平台、账号、已保存的额度，按需请求实时刷新，切换账号，发起、查看及停止 Codex 账号测智，以及查询、添加和移出 Codex API 服务成员。`list_platforms` 可查看 CLI 自身支持的目标。切号可能启动或重启相应客户端，工具会返回执行结果和警告。

选择 **导出技能** 保存 `SKILL.md`，或运行 `cockpit-cli skill` 获取同一份 [cockpit-local 技能](skills/cockpit-local/SKILL.md)。将文件放进 AI 客户端使用的 `cockpit-local` 技能目录。技能可以使用已连接的 MCP，也可以通过 CLI 的 `--json` 参数调用同一组操作。

---

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=jlcodes99/cockpit-tools&type=Date)](https://star-history.com/#jlcodes99/cockpit-tools&Date)

---

## 💬 交流群

可以通过微信联系。

| 微信（个人） |
| :---: |
| <img src="docs/images/wechat_info.jpg" alt="微信联系二维码" width="200" /> |

---

## ☕ 赞助项目

如果不介意，请 [☕ 赞赏支持一下](docs/DONATE.md)

您的每一份支持都是对开源项目最大的鼓励！无论金额大小，都代表着您对这个项目的认可。

---

## 👥 核心贡献者

感谢以下开发者为 Cockpit Tools 的持续发展作出的重要贡献。

<table>
  <tr>
    <td align="center" width="16%"><a href="https://github.com/puzi12138"><img src="https://github.com/puzi12138.png?size=120" width="60" alt="" /><br /><sub>puzi12138</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/fx-an"><img src="https://github.com/fx-an.png?size=120" width="60" alt="" /><br /><sub>fx-an</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/Jonesxq"><img src="https://github.com/Jonesxq.png?size=120" width="60" alt="" /><br /><sub>Jonesxq</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/lcpdeb"><img src="https://github.com/lcpdeb.png?size=120" width="60" alt="" /><br /><sub>lcpdeb</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/xhrxgr"><img src="https://github.com/xhrxgr.png?size=120" width="60" alt="" /><br /><sub>xhrxgr</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/kin001"><img src="https://github.com/kin001.png?size=120" width="60" alt="" /><br /><sub>kin001</sub></a></td>
  </tr>
  <tr>
    <td align="center" width="16%"><a href="https://github.com/xdd666t"><img src="https://github.com/xdd666t.png?size=120" width="60" alt="" /><br /><sub>xdd666t</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/CLBF5201314"><img src="https://github.com/CLBF5201314.png?size=120" width="60" alt="" /><br /><sub>CLBF5201314</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/Ac-spider"><img src="https://github.com/Ac-spider.png?size=120" width="60" alt="" /><br /><sub>Ac-spider</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/mikessslx"><img src="https://github.com/mikessslx.png?size=120" width="60" alt="" /><br /><sub>mikessslx</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/whisperLiang"><img src="https://github.com/whisperLiang.png?size=120" width="60" alt="" /><br /><sub>whisperLiang</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/SkyblueeeLabs"><img src="https://github.com/SkyblueeeLabs.png?size=120" width="60" alt="" /><br /><sub>SkyblueeeLabs</sub></a></td>
  </tr>
</table>

[查看全部贡献者 →](https://github.com/jlcodes99/cockpit-tools/graphs/contributors)

---

## 致谢

- Antigravity 账号切号逻辑参考：[Antigravity-Manager](https://github.com/lbjlaq/Antigravity-Manager)
- Codex API 服务集成 CLIProxyAPI，Codex Live WebRTC/sideband、Responses WebSocket 状态安全、canonical token accounting v2、Multi-Agent V2 兼容、Grok CLI 账号与 OAuth、Grok `apply_patch` 协议兼容，以及账号池错误分类与状态恢复边界参考其开源实现：[router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI)（MIT）
- Codex、Claude CLI 与 Claude Desktop Gateway 第三方供应商预设、模型映射，以及从会话 JSONL 汇总真实用量的方向参考：[CC Switch](https://github.com/farion1231/cc-switch)
- Claude 可选登录 helper 运行时基于：[Electron](https://github.com/electron/electron)
- Codex 账号代理使用 [Mihomo](https://github.com/MetaCubeX/mihomo) 独立进程处理受支持的 Clash 节点与分组，节点参数、嵌套分组与内置阻断策略的配置语义、本地连接日志接口以及健康检查与故障转移设计参考其官方源码和文档；内核由用户主动下载或导入，宿主安装包不内置，不代表官方合作关系。

感谢以上项目作者的开源贡献！如果这些项目对你有帮助，也请给他们点个 ⭐ Star 支持一下！

---

## 许可证

本项目默认采用 [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans) 许可协议（署名-非商业性使用-相同方式共享）。

- 允许：个人学习、研究、非商业场景下的使用与修改（需保留署名并遵循同协议分享要求）。
- 不允许：任何未获授权的商业使用（含企业内部商业目的、对外商业服务、付费产品集成、二次分发售卖等）。
- 商业授权：如需商业使用，请联系作者获取单独书面商业授权与报价。

---

## 免责声明

本项目仅供个人学习和研究使用。使用本项目即表示您同意：

- 未获得作者书面商业授权前，不将本项目用于任何商业用途
- 承担使用本项目的所有风险和责任
- 遵守相关服务条款和法律法规

项目作者对因使用本项目而产生的任何直接或间接损失不承担责任。
