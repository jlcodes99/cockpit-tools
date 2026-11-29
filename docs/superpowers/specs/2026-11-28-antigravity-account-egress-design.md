# Antigravity 账号级出口代理设计（对齐 Codex，含认证代理）

日期：2026-11-28
状态：已实现（PR1–PR4，含审计修复；「客户端默认」与直连测速仍为 P2），待实机验收
关联：PR #3360（`feat(antigravity): select shared proxy nodes per account`，已合并）；`docs/codex-account-proxy-design.md`

## 结论

当前问题不是"少一个 URL 输入框"，而是三个断点：

1. **出口模型缺一档**：Antigravity 只有「跟随全局代理」和「绑定 Codex 共享资源节点」两种出口，没有「独立地址」这一档。旧的手填 URL 在 095448ee 中被整体替换，`update_antigravity_account_egress_proxy`（`src-tauri/src/commands/account.rs:762`）和 `antigravity.proxy.invalidUrl`（`src/locales/zh-CN.json:10128`）已成为无 UI 调用的死代码。
2. **传输通道不可靠**：账号出口只写进程环境变量 `http_proxy/https_proxy/all_proxy`（`src-tauri/src/modules/process_launch_candidates.rs:1949`）和 macOS `open --env`（同文件 `:1962`），没有任何 `--proxy-server` 注入。Antigravity 桌面端是 Electron/VS Code 系：Windows/macOS 下 Chromium 不把这些环境变量当作代理配置；而 Chromium 的 `--proxy-server` 不支持 userinfo（仓库内已有同结论注释：`process_launch_candidates.rs:2136`）。因此带用户名密码的地址在桌面端大概率不生效，而读取环境变量的 CLI 工具链却能连上，表现为"平台相关、时好时坏"。
3. **账号级只覆盖启动瞬间**：额度、Token 刷新、唤醒等宿主侧请求都不经过账号出口（`src-tauri/src/modules/quota.rs:724` 的 client 没有 proxy；`src-tauri/src/modules/oauth.rs:179` 使用默认 client）。同时 `Account.egress_proxy_url`（`crates/cockpit-core/src/models/account.rs:37`）会原样经 IPC 返回，并被 `toPersistedAccountSnapshot`（`src/stores/useAccountStore.ts:114`）写入 localStorage，凭据没有任何脱敏。

推荐采用 **ExitSpec + 稳定回环入口** 方案：把出口从"URL 字符串"升级为可判别的出口描述（资源节点 / 直连地址 / 跟随全局 / 强制直连），由 `__antigravity_proxy__:<accountId>` 的固定回环入口统一承载；客户端只拿到不含凭据的 `http://127.0.0.1:<port>`，由入口对上游做 HTTP Basic 或 SOCKS5 用户名密码认证终结。这样桌面、CLI、IDE、宿主侧请求共用一条链路，认证代理也能工作，并复用 Codex 已验证的入口、引擎、端口预约与热切换事务。

## 现状对照

| 能力 | Codex | Antigravity 现状 | 证据 |
| --- | --- | --- | --- |
| 出口模式 | 跟随统一出口 / 独立 / 客户端默认 / 强制直连 | 跟随全局 / 独立（仅资源节点） | `AntigravityProxyAccountDialog.tsx:118-148` |
| 直连地址（含账密） | 资源手动导入支持 `host:port:user:pass` 等；直连 URL 经 `normalize_direct_proxy` | 无 UI；旧字段仅做前缀校验 | `codex_proxy_manual_import.rs:97`；`commands/account.rs:771` |
| 桌面传输 | 稳定回环入口 + Electron `--proxy-server` + env | 仅 env / `open --env` | `process_codex_launch_proxy.rs:11`；`process_launch_candidates.rs:1949` |
| 上游认证终结 | 入口做 Basic / SOCKS5 认证 | 资源节点由 Mihomo 承担；直连 URL 无入口，凭据直达客户端 | `codex_proxy_desktop_router.rs:776` |
| 宿主侧请求 | `client_builder` 接入额度/Token/API 服务 | 全部走默认 client（仅受进程 env 影响） | `codex_proxy_runtime.rs:441`；`quota.rs:724` |
| IPC / 缓存脱敏 | `serialize_summary` 只出摘要 | 原始 URL 下发前端并进 localStorage | `codex_account_proxy.rs:7`；`useAccountStore.ts:114` |
| 绑定事务 | 候选先启动 → 持久化 → 发布；失败保留旧值 | 资源节点已对齐；直连无事务 | `antigravity_proxy.rs:257` |

可复用的既有能力（不需要重写）：

- 平台隔离的路由身份与投影：`antigravity_proxy::route_id / route_target / load_route`（`antigravity_proxy.rs:82-95, 361-383`）。
- 出口解析分流：`codex_proxy_runtime::load_stored` 已识别 `__antigravity_proxy__:` 前缀（`codex_proxy_runtime.rs:528-544`）。
- 稳定入口：同一端口兼容 SOCKS5 与 HTTP CONNECT、按连接解析绑定、上游 HTTP Basic 与 SOCKS5 认证、端口持久化（`codex_proxy_desktop_router.rs:308, 353, 727, 776`）。
- 绑定事务：`prepare_client_binding` / `publish_client_binding`（`codex_proxy_runtime.rs:740, 750`），直连值不需要内核（`codex_proxy_engine_preflight.rs:118-123`）。
- 直连 URL 严格解析：`normalize_direct_proxy`（`codex_account_proxy.rs:118-138`）。

## 目标与非目标

### 目标

1. Antigravity 账号具备与 Codex 对等的出口模式：跟随全局 / 独立（资源节点或直连地址）/ 强制直连；「客户端默认」作为可选第二阶段。
2. 直连地址支持 `http`、`https`、`socks5`、`socks5h`，支持用户名密码，支持 IPv6 与百分号编码的特殊字符。
3. 凭据只存在于加密存储与内存；IPC、日志、错误、导出、localStorage、命令行参数一律不出现。
4. 桌面（IDE / legacy / 受管实例）、CLI、宿主侧请求（额度、Token 刷新）共用同一出口解析结果。
5. 失败明确：绑定失效、引擎缺失、入口安装失败时拒绝新连接，不静默直连、不任意换节点。
6. 换节点/换直连地址可热切换：新连接使用新出口，已有连接持有旧租约直至结束。

### 非目标

- 不复制 Codex 的连接日志、流量图、国家守卫、API 服务、直连白名单等专属能力。
- 不改 Google OAuth 授权窗口的出口（WebView / 外部浏览器不受本设计控制），本期只保证 Token 刷新与额度请求。
- 不承诺 UDP/QUIC 经入口转发（入口仅承接 TCP，与 Codex 一致）。
- 不改 Codex 的绑定与统一出口，不做跨平台凭据迁移。
- 不内置 Mihomo；直连地址不依赖内核，资源节点仍要求内核就绪。
- 不新建 Antigravity 专属「统一出口」层：Antigravity 没有 Codex 的 sidecar / API 服务链路，未绑定时沿用设置 → 网络的全局代理，语义已足够；若后续需要平台级统一出口，可在本模型上追加一个平台级 `Exit`，不改变现有账号级语义。

## 方案取舍

### A. 只恢复旧 URL 输入框（排除）

改动最小，但传输仍是 env-only，桌面端依旧不生效；凭据还会继续进入 IPC 与 localStorage。会把"支持了"变成更隐蔽的错误承诺。

### B. 把带账密的 URL 直接塞进 `--proxy-server`（排除）

Chromium 明确不支持 userinfo，且会在进程参数中暴露密码。仓库现有代码已主动回避该做法（`process_launch_candidates.rs:2136-2142`）。

### C. ExitSpec + 稳定回环入口（采用）

客户端只接触无凭据的本机入口，入口按连接解析上游并完成认证；桌面通过 `--proxy-server` + env 双注入，CLI 只用 env；宿主侧请求复用同一入口。与 Codex 的成熟链路一致，新增成本集中在数据模型、命令与 UI。

## 详细设计

### 1. 数据模型（store v2）

`antigravity-proxy-routes.json` 由单一 `snapshot + reference` 升级为可判别出口：

```rust
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    snapshot: Option<String>,   // 资源节点快照
    reference: Option<Reference>,
    direct: Option<String>,     // 直连地址（可含 userinfo），与 snapshot 互斥
    disabled: bool,             // 强制直连墓碑；与上面两者互斥
    error: Option<String>,      // 绑定失效
    revision: u64,
}
```

约束：

1. `version` 升到 2；读取时同时接受 v1 的 `{snapshot, reference}`，任何写入都落 v2。三个出口字段（`snapshot` / `direct` / `disabled`）在读取与写入时都校验互斥，避免出现双重出口。
2. `direct` 只存在于加密 store；`View` 只返回摘要，不返回 URL。
3. 与 v1 相同的完整性校验：目标数 ≤ 1024、文件 ≤ 8 MiB、资源出口的 `snapshot` 与 `reference` 必须同源同项。
4. 直连出口同样要有 `revision`，防止并发保存覆盖。
5. `error` 语义保持不变：存在错误即失效，`launch` 与宿主侧请求都必须失败，不得回退旧 URL 或直连。

### 2. 出口摘要（IPC）

`antigravity_proxy::View` 返回账号级代理状态（`accountId`、`binding`、`error`、`legacyBound`、`legacy`、`disabled`、`direct`），其中 `binding` 与 `legacy` 均为脱敏 JSON 摘要，包含：

```rust
// direct_summary / binding::summary 输出字段（不包含 URL 或凭据）
{
  "protocol": "HTTP" | "HTTPS" | "SOCKS5" | "SOCKS5H" | ...,
  "server": Option<String>,
  "port": Option<u16>,
  "hasAuth": bool,              // 仅 direct / legacy：是否存在用户名
  "name": Option<String>,       // 资源节点显示名
  "sourceName": Option<String>,
  "sourceId": Option<String>,
  "itemId": Option<String>,
  "groupId": Option<String>,
  "selectedName": Option<String>,
  "selections": BTreeMap<String, String>,
}
```

`protocol/server/port/hasAuth` 由 `normalize_direct_proxy` 解析结果生成；布局沿用前端已有的 `CodexAccount['egress_proxy']`，只补充可选 `hasAuth`（`src/types/codex.ts` 与 `AntigravityProxyExitSummary`）。`proxySummary`（`src/utils/codexProxyPresentation.ts:5`）已支持 `protocol · host:port` 形态，无需重写。

### 3. 模式与解析优先级

| 模式 | 持久化 | 客户端启动 | 宿主侧请求 |
| --- | --- | --- | --- |
| 跟随全局 | 无记录（或 `exit=None`） | 现有全局代理 env / Electron 参数 | 默认 client（受进程 env 影响） |
| 独立 · 资源节点 | `Exit::Resource` | 稳定入口 + env + `--proxy-server` | 稳定入口 |
| 独立 · 直连地址 | `Exit::Direct` | 稳定入口 + env + `--proxy-server` | 稳定入口 |
| 强制直连 | `exit=None, revision>0` 墓碑 | 清空代理 env、`no_proxy=*`、`--no-proxy-server` | `builder.no_proxy()` |
| 客户端默认（P2） | `client_defaults=true` | 不注入 | 不注入 |

解析顺序固定为「账号记录 > 全局代理 > 客户端默认」，与 Codex 的 `resolve_checked` 一致；墓碑必须能阻断旧 `Account.egress_proxy_url` 复活（v1 已有该测试语义）。

### 4. 绑定事务

写入口复用同一 `route_lock`；其中 `bind`、`bind_direct` 与 `set_mode(_, true)`（开启强制直连）受 `try_begin_antigravity_switch` 门禁保护，避免与无重启切号并发竞争：

```text
antigravity_proxy_bind(accountId, sourceId, itemId, selections, groupId)   // 资源节点，保留
antigravity_proxy_bind_direct(accountId, url, keepPassword)                // 直连地址，支持账密与同主机凭据沿用
antigravity_proxy_set_mode(accountId, disabled)                            // true=强制直连，false=跟随全局
antigravity_proxy_clear(accountId)                                         // 等价 set_mode(accountId, false)
```

提交顺序（与现有 `bind` 一致，不引入第二种事务）：

1. 校验账号存在且属于 Antigravity 索引；`normalize_direct_proxy` 校验直连地址。
2. `prepare_client_binding(route_id, Some(value))`：资源节点启动候选引擎；直连地址直接返回，不要求内核。
3. `ensure_account_entry(route_id)`：入口监听失败则不写存储，保留旧绑定。
4. 加密 store 原子写入（`revision` 自增）。
5. `publish_client_binding`：替换引擎租约，旧连接自然排空。

### 5. 直连地址的校验规则

复用 `normalize_direct_proxy`，并在账号级补三条：

1. 必须显式端口（1–65535）。不接受 `http://host` 被默认成 80，避免误把网站当代理。
2. 允许无 userinfo；有密码但用户名为空 → 拒绝。
3. 用户名/密码中的 `:`、`@`、`/`、`%` 必须百分号编码；前端用 `encodeURIComponent`，后端解码后再用于认证（入口已有 `urlencoding::decode`，`codex_proxy_desktop_router.rs:776-787`）。

拒绝：非四种 scheme、`path` 不是空或 `/`、带 query/fragment、含控制字符、超长（> 8192）、端口为 0。

### 6. 本地入口与认证终结

- 入口沿用 `codex_proxy_desktop_router`：仅监听 `127.0.0.1`，同端口兼容 SOCKS5 与 HTTP CONNECT，按连接读取当前绑定。
- `Direct` 的上游由 `connect_via_proxy` 处理：`http` 预置 `Proxy-Authorization: Basic`，`https` 先与代理做 TLS 再 CONNECT，`socks5/socks5h` 走用户名密码协商。客户端始终只看到无凭据入口。
- 入口无本地认证（与 Codex 一致），仅回环可达；不构成本机多用户隔离，需在文档中明示。
- 入口启动失败、引擎退出、绑定失效：新连接返回固定错误，不直连。

### 7. 启动注入（三路统一）

定义与 Codex 对齐的启动枚举：

```rust
pub enum AntigravityLaunchProxy {
    Follow,          // 全局代理（现有）
    Direct,          // 强制直连
    Entry(u16),      // 账号入口
    ClientDefaults,  // P2：不注入
}
```

注入矩阵：

| 通道 | Follow | Entry | Direct |
| --- | --- | --- | --- |
| Windows/Linux 进程 env | 全局 pairs | `http_proxy/https_proxy/all_proxy = http://127.0.0.1:<port>` + `no_proxy` 含回环 | 六个代理变量置空、`no_proxy=*` |
| macOS `open --env` | 同上 | 同上 | 同上 |
| Electron 参数 | 现有全局参数 | 清旧参数后追加 `--proxy-server=http://127.0.0.1:<port>` 与 `--proxy-bypass-list` | 清旧参数后追加 `--no-proxy-server` |
| CLI env | 全局 | 入口 URL | 置空 |

要点：

1. `--proxy-server` 只允许无 userinfo 的回环地址，符合 Chromium 限制。
2. Entry 模式同时注入 env，覆盖 IDE 拉起的 Go/Node 子进程（语言服务器、git）。
3. Direct 必须显式清空，而不是"不注入"；否则会继承宿主环境或系统代理，造成"选了直连却走了代理"。
4. 所有路径继续使用现有安全参数构造；日志仅记录"已注入/已清空"，不记录 URL。

### 8. 宿主侧请求

新增与 Codex 同形的构建器：

```rust
pub(crate) async fn client_builder(
    account_id: &str,
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, String>
```

行为：

- 跟随全局：原样返回，保留 reqwest 默认（受进程 env 影响）。
- 强制直连：`builder.no_proxy()`。
- 资源/直连：`ensure(route_id)` 拿到入口 URL 后 `builder.no_proxy().proxy(Proxy::all(entry))`。
- 绑定失效或入口不可用：返回错误，调用方保留原有错误展示，不降级直连。

接入点（按价值排序）：

1. `modules/account.rs` 的额度刷新：把 `account.id` 传入 `quota::fetch_quota_for_token`，用该 client 发起 `loadCodeAssist`、`fetchAvailableModels`、配额摘要请求。
2. Token 刷新：`oauth::refresh_access_token_with_client` 已支持自定义 client（`oauth.rs:184`），在账号刷新路径传入。
3. 唤醒 / 预热门（`modules/wakeup.rs`）：P2，先确认账号维度可用再接入。

首次导入账号时尚无账号级绑定，继续使用全局路径，属预期行为。

### 9. IPC、存储与缓存脱敏

1. `Account.egress_proxy_url` 在 `src-tauri` 与 `crates/cockpit-core` 均改为不参与普通序列化（`#[serde(default, skip_serializing)]`），由 `modules::account::storage_value` 在加密账号文件写入路径中保留原值（参考 `codex_account_proxy::storage_value` 的做法）；是否仍存在旧版外发前状态由 `antigravity_proxy::View.legacy_bound` 与脱敏后的 `View.legacy` 暴露。
2. `toPersistedAccountSnapshot` 显式剥离代理字段；读取旧缓存时清除并尽力回写（Codex 已有同样处理，可平移）。
3. 导出、日志、错误码、命令行、端口注册文件均不得含 URL 或密码；新增测试覆盖。
4. store 继续使用 `secure-account-storage.key` 与私密原子替换；不接受把直连 URL 写进账号 JSON 明文字段。

### 10. UI

Antigravity 账号代理弹窗从两模式扩展为：

```text
○ 跟随全局代理        使用设置 → 网络中的全局代理
● 独立代理
    来源  [资源节点] [直连地址]
    资源节点：来源 / 策略组 / 节点（现有选择器）
    直连地址：协议 [HTTP v] 主机 [        ] 端口 [    ]
              用户名 [        ] 密码 [••••••]  （有认证时显示锁标识）
○ 不使用代理          跳过所有代理，新连接直连
```

交互约束：

1. 直连表单保存后只回显"协议 · 主机:端口 + 已保存凭据"，密码永不回填；同主机下留空表示沿用已保存凭据，更换主机不沿用旧凭据，并提供显式"清除"操作以清空同主机已保存凭据。
2. 密码框使用 `type=password`，提供显隐切换；不写入浏览器存储。
3. 保存前置校验（协议、主机、端口）与后端错误码一致；防止重复提交；失败保留草稿与原绑定。
4. 绑定失效显示固定文案与"重新选择"入口，不自动改选其它出口。
5. 旧 URL 账号显示"旧版地址（仅 CLI 生效）"并提供一次性"迁移为直连条目"按钮；迁移成功后清除账号字段。
6. 测速：资源节点沿用现有探针；直连地址复用临时检测（`probeProxyCatalog` 不适用时新增 `antigravity_proxy_probe_direct`，仅回环入口探测出口 IP）。P2。

### 11. 错误码

新增固定短码，前端映射本地化文案，不透出原始输入：

| 码 | 含义 |
| --- | --- |
| `ANTIGRAVITY_PROXY_DIRECT_INVALID` | 地址格式/端口/编码非法 |
| `ANTIGRAVITY_PROXY_DIRECT_AUTH_INVALID` | 有密码无用户名，或凭据编码非法 |
| `ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE` | 入口安装/端口预约失败 |
| `ANTIGRAVITY_PROXY_STALE` | 绑定失效（沿用现有） |

## 迁移与兼容

1. **v1 → v2**：读取兼容，首次写入升级；已绑定资源节点的用户无感。实现采用互斥字段而非 tag 枚举，语义与上文一致，避免迁移既有快照 JSON。
2. **旧 URL 账号**：保持现有行为（env-only，仅 CLI 可靠），UI 标注"旧版"；用户保存直连条目后写入加密 store，并清空账号字段。
3. **端口记录**：沿用 `codex-proxy-desktop-ports.json`，键为平台路由身份，与 Codex 账号不冲突；宿主重启后优先复用，失败明确报错。
4. **删除语义**：删除共享资源时，Antigravity 的 `Exit::Resource` 标记失效并阻断新连接；直连条目不受影响。
5. **账号删除**：同步删除 store 记录并释放入口（现有 `account_deleted` 已覆盖）。

## 实施计划

### PR1：数据模型与命令（Rust）

- `src-tauri/src/modules/antigravity_proxy.rs`：`Setting` v2、v1 读取兼容、`bind_direct`、`set_mode`、`launch_proxy`、`client_builder`、`View`。
- `src-tauri/src/commands/antigravity_proxy.rs`：`antigravity_proxy_bind_direct`、`antigravity_proxy_set_mode`。
- `src-tauri/src/lib.rs`：命令注册。
- `src-tauri/src/modules/antigravity_proxy_tests.rs`：迁移、校验矩阵、事务失败保留、并发、失效 fail-closed、脱敏。
- `src-tauri/src/models/account.rs` 与 `crates/cockpit-core/src/models/account.rs`：`egress_proxy_url` 停止下发（`skip_serializing`），加密存储保留。
- 删除无 UI 调用的 `update_antigravity_account_egress_proxy`，旧 URL 通过弹窗迁移流程转入加密 store。

### PR2：启动传输层

- `process_launch_candidates.rs`：`AntigravityLaunchProxy`、`apply_antigravity_proxy_env_to_command(cmd, &proxy)`、`append_antigravity_electron_proxy_args`、Direct 清空逻辑。
- `commands/account_cli_launch.rs`：CLI pairs 接受 `LaunchProxy`。
- 调用点改造：`account.rs`、`account_desktop_switch.rs`、`antigravity_ide_initialization.rs`、`antigravity_legacy_instance.rs`、`instance.rs`、`antigravity_shared_switch.rs`、`process_close_lifecycle.rs`。
- 测试：参数矩阵（Follow/Entry/Direct）、无 userinfo 泄漏、`--no-proxy-server` 清理旧参数。

### PR3：前端与文案

- `src/services/antigravityProxyService.ts`：新 API 与 `ExitSummary` 类型。
- `src/components/antigravity/AntigravityProxyAccountDialog.tsx`：三模式 + 直连表单 + 旧版迁移。
- `src/utils/codexProxyPresentation.ts`：沿用 `proxySummary` / `proxyFormUrl`，`src/types/codex.ts` 与 `AntigravityProxyExitSummary` 补充 `hasAuth`。
- 18 个 locale：新增文案，删除死键前先确认无引用。
- 测试：模式切换、草稿、密码不回填、校验、错误映射、迟到响应。

### PR4：宿主侧请求

- `modules/account.rs` 传 `account.id` 到额度路径；`quota.rs` 接收可选 client。
- Token 刷新接入 `refresh_access_token_with_client`。
- 测试：绑定/直连/失效/无绑定四种状态下 client 的代理选择；请求不带账号 Token 到探测目标。

## 测试矩阵

1. **解析**：`http://u:p@h:8080`、`socks5://u:p@h:1080`、IPv6、`p%40ss`、空密码、缺端口、`file://`、超长、控制字符、path/query 非法。
2. **存储**：v1 读取→v2 写入、加密与原子替换、目标数上限、摘要不含 URL/密码/主机之外的凭据信息。
3. **事务**：入口失败不写存储；候选引擎失败保留旧值；`bind_direct` 与 `clear`、账号删除、切号门禁并发。
4. **运行时**：直连不需要内核；资源节点需要内核；绑定失效、入口丢失、引擎退出时新连接失败；热切换后旧连接不断。
5. **启动**：Entry 注入 env + `--proxy-server`（无 userinfo）；Direct 清空且 `--no-proxy-server`；Follow 行为不变；CLI 与桌面分支一致。
6. **宿主侧**：四种状态下 client 的代理来源；错误不被吞成直连。
7. **隐私**：日志、IPC、localStorage、导出、命令行均无凭据；脱敏测试用 `TOPSECRET` 字样断言不存在。
8. **手工验收**：Windows/macOS 桌面 + CLI + IDE 各一条真实认证代理（HTTP Basic 与 SOCKS5 各一）；无内核环境验证直连可保存、可用。

## 风险与未决

1. **Antigravity IDE 的代理优先级**：VS Code 系可能以自身 `http.proxy` 设置为准，覆盖 `--proxy-server`。缓解：env + 参数双注入，并在 PR 中明确"IDE 自带代理设置"的优先级需实机确认；必要时提供"写入 IDE 代理设置"的显式选项，而不是静默修改。
2. **HTTP 407 / 非 Basic 认证**：入口只支持 Basic 与 SOCKS5 用户名密码，NTLM/Negotiate 类代理需明确拒绝。
3. **OAuth 登录窗口**：登录流程不走账号出口，若登录域名被墙仍需全局代理；需在 UI 说明，避免用户误判。
4. **共享端口注册表**：与 Codex 共用文件，写入锁为进程内互斥 + 原子替换；跨版本并发需回归测试。
5. **退出即断**：Cockpit 退出后入口停止，运行中的客户端会失去代理；与 Codex 行为一致，需在文案中提示"保持 Cockpit 运行"。
