<h1 align="center"><img src="src-tauri/icons/128x128.png" alt="" width="52" align="absmiddle" /> Cockpit Tools</h1>

<p align="center"><strong>简体中文</strong> · <a href="README.en.md">English</a> · <a href="README.ko.md">한국어</a> · <a href="README.pt-br.md">Português</a></p>

<p align="center"><strong>集中管理 Codex、Claude、Antigravity 等 AI 编程工具的账号。</strong><br />对比额度和重置时间，按项目启动实例。</p>

<p align="center">
  <a href="https://github.com/jlcodes99/cockpit-tools"><img src="https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold" alt="GitHub stars" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue" alt="GitHub downloads" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat" alt="GitHub release" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/issues"><img src="https://img.shields.io/github/issues/jlcodes99/cockpit-tools" alt="GitHub issues" /></a>
</p>

<p align="center"><a href="https://github.com/jlcodes99/cockpit-tools/releases/latest"><strong>下载</strong></a> · <a href="#quick-start">快速开始</a> · <a href="docs/guide.md">使用指南</a> · <a href="CHANGELOG.zh-CN.md">更新日志</a></p>

<p align="center">
  <a href="docs/screenshots.md#workspace">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/workspace_dark.png" />
      <img src="docs/images/workspace.png" alt="查看当前账号的剩余额度、可切换的账号和即将重置的配额。" width="100%" />
    </picture>
  </a>
  <br /><sub>开发版工作台，使用示例数据。 &nbsp;<a href="docs/screenshots.md">截图与演示 →</a></sub>
</p>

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

<a name="quick-start"></a>

## 快速开始

| 桌面系统 | [下载最新版](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (推荐) · `_x64-setup.exe` · `x64-portable.zip` (便携版) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

<details>
<summary>macOS 也可以用 Homebrew 安装</summary>

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

</details>

1. 打开侧栏中的平台，选择「添加账号」，按提示授权或导入。
2. 在「工作台」查看当前账号和下次重置时间。要比较两个账号，在「账号库」选择对比。
3. 需要同时处理多个项目时，在支持「应用多开」的平台创建实例，分别配置工作目录和账号。

[查看安装说明](docs/guide.md#install) · [常见问题](docs/guide.md#troubleshooting)

在 **设置 → 外观 → 界面布局** 切换新版与[经典版](docs/screenshots.md#dashboard-overview)。两种布局共用账号和设置。

## 功能预览

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/account_library.png"><img src="docs/images/account_library.png" alt="账号库 · 配额对比" width="100%" /></a><br />
      <strong>账号库 · 配额对比</strong><br />
      <sub>并排查看两个账号的套餐、剩余额度和重置时间。</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/codex_instances.png"><img src="docs/images/codex_instances.png" alt="Codex 应用多开" width="100%" /></a><br />
      <strong>Codex 应用多开</strong><br />
      <sub>为不同项目绑定账号，查看运行状态，定位已打开的窗口。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/antigravity_usage.png"><img src="docs/images/antigravity_usage.png" alt="Antigravity 会话用量" width="100%" /></a><br />
      <strong>Antigravity 会话用量</strong><br />
      <sub>按日查看 Token 趋势，区分输入、输出、思考和缓存用量。</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/codex_api_service.png"><img src="docs/images/codex_api_service.png" alt="Codex API 服务" width="100%" /></a><br />
      <strong>Codex API 服务</strong><br />
      <sub>查看本地接入地址、可用账号数、请求成功率和兼容协议。</sub>
    </td>
  </tr>
</table>

[全部截图 →](docs/screenshots.md) · [动态演示 →](docs/screenshots.md#demos) · [配额预测](docs/screenshots.md#antigravity-forecast) · [代理管理](docs/screenshots.md#proxy-management) · [工具箱](docs/screenshots.md#toolbox) · [界面布局与主题](docs/screenshots.md#settings-page)

## 支持的平台

点击平台名称查看用法。授权、额度和多开能力因客户端及版本而异。

| 类别 | 平台与入口 |
| --- | --- |
| 编程助手 | [Codex](docs/guide.md#codex) · [Antigravity / Antigravity IDE / agy](docs/guide.md#antigravity) · [Claude Code / Claude Desktop](docs/guide.md#claude) · [GitHub Copilot](docs/guide.md#copilot) |
| 编辑器与终端 | [Devin (Windsurf)](docs/guide.md#devin) · [Grok Build (Cursor)](docs/guide.md#grok-build) · [Grok CLI](docs/guide.md#grok) · [CodeBuddy CLI](docs/guide.md#codebuddy-cli) · [Kiro](docs/guide.md#kiro) · [Zed](docs/guide.md#zed) · [ZCode](docs/guide.md#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](docs/guide.md#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](docs/guide.md#workbuddy-code-cn) · [Qoder](docs/guide.md#qoder) · [Qoder CN](docs/guide.md#qoder-cn) |
| Trae 系列 | [Trae](docs/guide.md#trae) · [TraeWork](docs/guide.md#trae) · [Trae CN](docs/guide.md#trae) · [TraeWork CN](docs/guide.md#trae) |
| 桌面应用 | [Gemini Desktop](docs/guide.md#gemini) (仅 macOS) · [WorkBuddy](docs/guide.md#workbuddy) · [WorkBuddy AI](docs/guide.md#workbuddy-ai) (macOS 和 Windows) · [MiniMax Code](docs/guide.md#minimax) |
| 账号关联 | [T3 Code](docs/guide.md#t3code) · [Orca](docs/guide.md#orca) · [Codex API 服务](docs/guide.md#api) |

## 常用文档

[设置说明](docs/guide.md#settings) · [Codex API 服务](docs/guide.md#api) · [命令行、MCP 与技能](docs/guide.md#cli) · [开发与构建](docs/guide.md#development) · [数据与隐私](docs/guide.md#privacy)

账号和配置默认保存在本机。登录、刷新额度、唤醒和 API 请求会连接相应服务。使用远程环境前，请确认目标主机。分享截图或备份前请遮盖邮箱、密钥和令牌。

通过 Codex API 调用 ACP 代理时，若代理报告了正数的上下文占用，可读取 Responses 对象的 `metadata.cockpit_acp_context_used` 和可选的 `metadata.cockpit_acp_context_window`（流式请求见 `response.completed` 的 `response.metadata`）。两者为十进制字符串，单位为 token。缺失表示未知。即使没有单步 `usage` 也可显示占用，请勿将其计入本轮消耗。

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

<p align="center">
  <a href="https://github.com/puzi12138" title="puzi12138"><img src="https://github.com/puzi12138.png?size=120" alt="puzi12138" width="44" height="44" /></a>
  <a href="https://github.com/fx-an" title="fx-an"><img src="https://github.com/fx-an.png?size=120" alt="fx-an" width="44" height="44" /></a>
  <a href="https://github.com/Jonesxq" title="Jonesxq"><img src="https://github.com/Jonesxq.png?size=120" alt="Jonesxq" width="44" height="44" /></a>
  <a href="https://github.com/lcpdeb" title="lcpdeb"><img src="https://github.com/lcpdeb.png?size=120" alt="lcpdeb" width="44" height="44" /></a>
  <a href="https://github.com/xhrxgr" title="xhrxgr"><img src="https://github.com/xhrxgr.png?size=120" alt="xhrxgr" width="44" height="44" /></a>
  <a href="https://github.com/kin001" title="kin001"><img src="https://github.com/kin001.png?size=120" alt="kin001" width="44" height="44" /></a>
  <a href="https://github.com/xdd666t" title="xdd666t"><img src="https://github.com/xdd666t.png?size=120" alt="xdd666t" width="44" height="44" /></a>
  <a href="https://github.com/CLBF5201314" title="CLBF5201314"><img src="https://github.com/CLBF5201314.png?size=120" alt="CLBF5201314" width="44" height="44" /></a>
  <a href="https://github.com/Ac-spider" title="Ac-spider"><img src="https://github.com/Ac-spider.png?size=120" alt="Ac-spider" width="44" height="44" /></a>
  <a href="https://github.com/mikessslx" title="mikessslx"><img src="https://github.com/mikessslx.png?size=120" alt="mikessslx" width="44" height="44" /></a>
  <a href="https://github.com/whisperLiang" title="whisperLiang"><img src="https://github.com/whisperLiang.png?size=120" alt="whisperLiang" width="44" height="44" /></a>
  <a href="https://github.com/SkyblueeeLabs" title="SkyblueeeLabs"><img src="https://github.com/SkyblueeeLabs.png?size=120" alt="SkyblueeeLabs" width="44" height="44" /></a>
</p>

<p align="center"><sub><a href="https://github.com/puzi12138">puzi12138</a> · <a href="https://github.com/fx-an">fx-an</a> · <a href="https://github.com/Jonesxq">Jonesxq</a> · <a href="https://github.com/lcpdeb">lcpdeb</a> · <a href="https://github.com/xhrxgr">xhrxgr</a> · <a href="https://github.com/kin001">kin001</a> · <a href="https://github.com/xdd666t">xdd666t</a> · <a href="https://github.com/CLBF5201314">CLBF5201314</a> · <a href="https://github.com/Ac-spider">Ac-spider</a> · <a href="https://github.com/mikessslx">mikessslx</a> · <a href="https://github.com/whisperLiang">whisperLiang</a> · <a href="https://github.com/SkyblueeeLabs">SkyblueeeLabs</a></sub></p>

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
