# CodeBuddy CN：微信开发者工具授权登录

CodeBuddy CN 的第二个授权入口：用微信扫码走**微信开发者工具渠道**，换到该微信的匿名账号 token 后，账号直接写进 CodeBuddy CN 账号池。

它不是独立平台。账号入池后与网页 OAuth 添加的 CodeBuddy CN 账号完全同构，复用 CN 的切号、桌面版 / CLI 启动、VS Code 注入和配额刷新链路，也不再单独占一个平台入口、账号页、托盘或配额视图。

> 内部名称：这条渠道在代码、命令和 locale key 里叫 `wxide`（WeChat DevTools 的缩写）。首次接触时按「微信开发者工具授权登录」理解即可，它不是另一个平台。

## 入口与账号流向

- CodeBuddy CN 账号页 →「添加账号」→ OAuth 页签 → 底部第二个授权按钮。
- 扫码确认后，后端完成整条签发链路，把结果映射成 CodeBuddy CN 账号 payload 并 upsert 进 CN 账号池，不需要再手动导入。
- 入池后立即刷新一次 token / 配额，之后由 CN 的常规刷新、配额监控和切号逻辑接管。

匿名账号没有邮箱和手机号：`nickname` 形如 `gh_…`，`preferred_username` 形如 `wxide-…`。这些只是字段格式，排查问题时不要记录或外传具体值。

## 登录链路（纯 HTTP，不需要运行微信开发者工具）

2026-11-30 实测整条链路可在 Cockpit 内纯 HTTP 复刻，开发者工具客户端不参与：

```
1. GET  open.weixin.qq.com/connect/qrconnect
        ?appid=wxde40e023744664cb            ← 微信开发者工具开放平台 appid
        &redirect_uri=https://mp.weixin.qq.com/debug/cgi-bin/webdebugger/qrcode
        &response_type=code&state=login&scope=snsapi_login
   → 登录页 HTML 内提取 uuid；二维码图片 = https://open.weixin.qq.com/connect/qrcode/<uuid>
2. 用户微信扫码确认 → 轮询 lp.open.weixin.qq.com/connect/l/qrconnect?uuid=<uuid>
   → window.wx_errcode：408=等待，405=成功（带 window.wx_code），402=取消，403=过期
3. GET  mp.weixin.qq.com/debug/cgi-bin/webdebugger/qrcode?code=<wx_code>&state=login
   → 响应头 debugger-newticket（开发者票据，约 2 小时有效）
4. GET  servicewechat.com/wxa-dev-logic/getsandbox?tab=miniprogram&newticket=<ticket>&os=win&clientversion=…
   → 小程序测试号 appid（默认路径，不要求有正式小程序）
   取不到再回退 GET servicewechat.com/wxa-dev-logic/getweappmember
        ?newticket=<ticket>&os=win&clientversion=…
   → appinfo_list 中第一个非空 appid（该微信名下的小程序 / 小游戏）
5. GET  servicewechat.com/wxa-dev-qbase/gitgentmpcode
        ?codetype=6&appid=<appid>&pluginid=undefined&projectid=&os=win&clientversion=…&newticket=<ticket>
   → tmpcode（base_resp.ret 必须为 0）
6. POST copilot.tencent.com/v2/auth/token/wxide?tmpCode=<tmpcode>
        X-Domain: copilot.tencent.com，空 JSON body
   → 匿名号 accessToken / refreshToken（azp=apisix）
7. 从 accessToken（JWT）解出身份：sub=uid、nickname、preferred_username、exp
   → codebuddy_payload_from_wxide 映射成 CodeBuddy CN payload
   → codebuddy_cn_account::upsert_account 写入 CN 账号池
```

登录态只存在进程内存里：轮询间隔 1.5 秒、总超时 10 分钟；`complete` 无论成功失败都会清理 pending 状态，避免残留二维码。

## 关键坑位（实测）

- **`pluginid` 必须是字面量字符串 `"undefined"`**：宿主消息框架把空 payload 展开成 `undefined` 再拼进 URL。传空字符串会被兑换端拒绝（`12101 VerifyTmpCodeV2 error`），这是全链最容易踩的坑。
- **`newticket` 必须放 query**：放 header 会报 `41001 access_token missing`。票据拿到后要**立刻**换 tmpCode，长时间闲置会失效并返回 `40001`；开发者票据本身的 2 小时有效期不代表可以慢慢用。
- **兑换端点必须 `POST`**：`GET /v2/auth/token/wxide` 返回 404。请求同时带 `X-Domain: copilot.tencent.com`（与插件 `enterpriseHeaders()` 的形态一致）。
- **票据获取路径**：`webdebugger/qrcode` 不受自动化协议 `Tool.getTicket` 的「允许获取工具登录票据」白名单限制（后者被当前 Nightly 版本对所有 appid 拒绝），这是能纯 HTTP 复刻的关键。
- **二维码刷新**：重新请求 `qrconnect` 页面拿新 uuid 即可，旧码同时失效。long-poll 域名 `long.open.weixin.qq.com` 会被客户端替换为 `lp.open.weixin.qq.com`。
- **`getweappmember` / `getsandbox` / `gitgentmpcode` 都只认 query 里的 `newticket`**；`os=win&clientversion=<数字版本>` 由宿主自动附加，缺失一般不影响签发。

## appid 说明

- 默认优先用小程序测试号（`wx…的小程序测试号`），不需要正式上线的小程序；测试号取不到时才回退到该微信名下的正式小程序 / 小游戏 appid。
- 同一微信名下换 6 个不同的小程序 appid 逐个走 `gitgentmpcode → auth/token/wxide`，换出的匿名账号完全一致（同一 `sub`、`preferred_username`、`nickname`，`distinct_subs=1`）；换第二个微信则得到完全不同的匿名账号。
- 结论：appid 只是「证明你属于该微信开发者身份」的载体，匿名账号按微信身份唯一，与 appid 类型、数量无关。不同微信 = 不同匿名账号。

## 与网页渠道的区别

同一微信在**网页登录页**（`codebuddy.cn/login`）扫码，得到的是该微信绑定的**实名 / 手机号账号**；开发者工具渠道注册的是**匿名账号**。两者共享 `copilot.tencent.com` 网关（token 对 `/v2/plugin/accounts`、`/v2/billing/*` 等接口互通），但是两个独立的账户实体，互不影响，也不会互相合并。

`copilot.tencent.com/login?platform=wxide` 只服务开发者工具客户端的 tmpCode 链路，没有完成绑定的页面逻辑，不要拿它做网页 OAuth。

## 代码结构

| 层 | 文件 | 说明 |
|---|---|---|
| 登录链路 | `src-tauri/src/modules/wxide_oauth.rs` | 二维码 / 轮询 / 票据 / tmpCode / 兑换的完整实现，登录态保存在进程内存 |
| core 孪生 | `crates/cockpit-core/src/modules/wxide_oauth.rs` | 同一套纯逻辑与可执行单测所在 |
| 载荷模型 | `src-tauri/src/models/wxide.rs` | `WxideOAuthStartResponse` / `WxideOAuthCompletePayload`，仅承载 OAuth 结果 |
| CN 命令 | `src-tauri/src/commands/codebuddy_cn.rs` | `codebuddy_cn_wxide_login_start` / `_complete` / `_cancel`；`complete` 里 `codebuddy_payload_from_wxide` → `upsert_account` → 登录后刷新 |
| 前端入口 | `src/pages/CodebuddyCnAccountsPage.tsx` | CN 弹窗的 `secondaryOauth` 配置 |
| 前端服务 | `src/services/codebuddyCnService.ts` | `startCodebuddyCnWxideOAuthLogin` / `complete…` / `cancel…` 三个 invoke 包装 |
| 共用弹窗 | `src/components/codebuddy-suite/CodebuddySuiteAccountsSharedView.tsx` | 渲染 OAuth 主按钮之外的第二个授权按钮 |

现在没有独立的 `wxide` 账号模块、命令或页面；`wxide` 只作为 CodeBuddy CN 的一个 OAuth 来源保留。

账号入池后的 token 刷新走 CN 现有路径（`codebuddy_cn_oauth::refresh_payload_for_account`，`X-Auth-Refresh-Source: ide-main`），配额也由 CN 的配额链路统一查询，不依赖开发者工具登录态。