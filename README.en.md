<h1 align="center"><img src="src-tauri/icons/128x128.png" alt="" width="52" align="absmiddle" /> Cockpit Tools</h1>

<p align="center"><a href="README.md">简体中文</a> · <strong>English</strong> · <a href="README.ko.md">한국어</a> · <a href="README.pt-br.md">Português</a></p>

<p align="center"><strong>Manage accounts for Codex, Claude, Antigravity and other AI coding tools in one desktop app.</strong><br />Compare quotas and reset times, then launch an instance for each project.</p>

<p align="center">
  <a href="https://github.com/jlcodes99/cockpit-tools"><img src="https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold" alt="GitHub stars" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue" alt="GitHub downloads" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat" alt="GitHub release" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/issues"><img src="https://img.shields.io/github/issues/jlcodes99/cockpit-tools" alt="GitHub issues" /></a>
</p>

<p align="center"><a href="https://github.com/jlcodes99/cockpit-tools/releases/latest"><strong>Download</strong></a> · <a href="#quick-start">Quick start</a> · <a href="docs/guide.en.md">Guide</a> · <a href="CHANGELOG.md">Changelog</a></p>

<p align="center">
  <a href="docs/screenshots.en.md#workspace">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/workspace_dark.png" />
      <img src="docs/images/en/workspace.png" alt="See remaining quota, accounts you can switch to and upcoming resets." width="100%" />
    </picture>
  </a>
  <br /><sub>Workspace preview with sample data. &nbsp;<a href="docs/screenshots.en.md">Screenshots & demos →</a></sub>
</p>

## Sponsors

<table>
  <tr>
    <td width="120" align="center">
      <a href="https://apikey.fan/register?aff=COCKPIT">
        <img src="src/assets/icons/apikey-fun.png" alt="APIKEY.FUN" width="72" />
      </a>
    </td>
    <td>
      <a href="https://apikey.fan/register?aff=COCKPIT"><strong>APIKEY.FUN</strong></a> is a professional enterprise-grade AI relay focused on stable, efficient, and low-cost AI model API access for companies and individual developers. It supports popular models such as Claude, OpenAI, and Gemini, with prices as low as 7% of official pricing. <a href="https://apikey.fan/register?aff=COCKPIT"><strong>Register through the Cockpit link</strong></a>.
    </td>
  </tr>
  <tr>
    <td width="120" align="center">
      <a href="https://roxybrowser.cn?code=0326VTDA">
        <img src="src/assets/icons/roxybrowser.jpg" alt="RoxyBrowser" width="96" />
      </a>
    </td>
    <td>
      <a href="https://roxybrowser.cn?code=0326VTDA"><strong>RoxyBrowser</strong></a> is an anti-detect browser for multi-account operations and AI automation, supporting isolated browser fingerprint environments, Cookie / storage isolation, Roxy native residential IPs, team collaboration, and API / MCP automation. It helps users manage AI account matrices, reduce account association risk, and improve long-term stability. Register or purchase through the Cockpit <a href="https://roxybrowser.cn?code=0326VTDA"><strong>invite link</strong></a> to get a 10% fan discount.
    </td>
  </tr>
</table>

<a name="quick-start"></a>

## Quick start

| Operating system | [Download](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (recommended) · `_x64-setup.exe` · `x64-portable.zip` (portable) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

<details>
<summary>Install with Homebrew on macOS</summary>

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

</details>

1. Choose a platform in the sidebar. Select **Add Account** to sign in or import an account.
2. Check the current account and its next reset in **Workspace**. Open **Accounts** to compare two accounts.
3. For parallel projects, open **Instances** on a supported platform and choose a working directory and account for each instance.

[Installation details](docs/guide.en.md#install) · [Troubleshooting](docs/guide.en.md#troubleshooting)

Switch between Modern and [Classic](docs/screenshots.en.md#dashboard-overview) in **Settings → Appearance → Interface layout**. Both layouts share your accounts and settings.

## Feature tour

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/account_library.png"><img src="docs/images/en/account_library.png" alt="Compare accounts" width="100%" /></a><br />
      <strong>Compare accounts</strong><br />
      <sub>Compare plans, remaining quota and reset times side by side.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_instances.png"><img src="docs/images/en/codex_instances.png" alt="Codex instances" width="100%" /></a><br />
      <strong>Codex instances</strong><br />
      <sub>Assign accounts to projects, check which instances are running and find their windows.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/antigravity_usage.png"><img src="docs/images/en/antigravity_usage.png" alt="Antigravity session usage" width="100%" /></a><br />
      <strong>Antigravity session usage</strong><br />
      <sub>Track daily token usage across input, output, reasoning and cache.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_api_service.png"><img src="docs/images/en/codex_api_service.png" alt="Codex API Service" width="100%" /></a><br />
      <strong>Codex API Service</strong><br />
      <sub>Find the local endpoint, available accounts, request success rate and supported protocols.</sub>
    </td>
  </tr>
</table>

[All screenshots →](docs/screenshots.en.md) · [Demos →](docs/screenshots.en.md#demos) · [Quota forecast](docs/screenshots.en.md#antigravity-forecast) · [Proxy management](docs/screenshots.en.md#proxy-management) · [Tools](docs/screenshots.en.md#toolbox) · [Layout and themes](docs/screenshots.en.md#settings-page)

## Supported platforms

Choose a platform for instructions. Sign-in, quotas and multi-instance support vary by client and version.

| Category | Platforms and tools |
| --- | --- |
| Coding assistants | [Codex](docs/guide.en.md#codex) · [Antigravity / Antigravity IDE / agy](docs/guide.en.md#antigravity) · [Claude Code / Claude Desktop](docs/guide.en.md#claude) · [GitHub Copilot](docs/guide.en.md#copilot) |
| Editors and terminals | [Devin (Windsurf)](docs/guide.en.md#devin) · [Grok Build (Cursor)](docs/guide.en.md#grok-build) · [Grok CLI](docs/guide.en.md#grok) · [CodeBuddy CLI](docs/guide.en.md#codebuddy-cli) · [Kiro](docs/guide.en.md#kiro) · [Zed](docs/guide.en.md#zed) · [ZCode](docs/guide.en.md#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](docs/guide.en.md#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](docs/guide.en.md#workbuddy-code-cn) · [Qoder](docs/guide.en.md#qoder) · [Qoder CN](docs/guide.en.md#qoder-cn) |
| Trae family | [Trae](docs/guide.en.md#trae) · [TraeWork](docs/guide.en.md#trae) · [Trae CN](docs/guide.en.md#trae) · [TraeWork CN](docs/guide.en.md#trae) |
| Desktop apps | [Gemini Desktop](docs/guide.en.md#gemini) (macOS only) · [WorkBuddy](docs/guide.en.md#workbuddy) · [WorkBuddy AI](docs/guide.en.md#workbuddy-ai) (macOS and Windows) · [MiniMax Code](docs/guide.en.md#minimax) |
| Linked accounts | [T3 Code](docs/guide.en.md#t3code) · [Orca](docs/guide.en.md#orca) · [Codex API Service](docs/guide.en.md#api) |

## Documentation

[Settings](docs/guide.en.md#settings) · [Codex API Service](docs/guide.en.md#api) · [CLI, MCP and skills](docs/guide.en.md#cli) · [Development and build](docs/guide.en.md#development) · [Data and privacy](docs/guide.en.md#privacy)

Accounts and settings are stored locally by default. Sign-in, quota refreshes, wakeups and API calls contact the relevant service. Check the host when using remote environments. Redact emails, keys and tokens before sharing screenshots or backups.

For ACP agents reporting positive context occupancy through the Codex API, read `metadata.cockpit_acp_context_used` and optionally `metadata.cockpit_acp_context_window` on the Responses object (for streams, see `response.metadata` in `response.completed`). Both are decimal strings in tokens. Missing values mean unknown. These gauges can appear without per-inference `usage` and must be excluded from billing.

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=jlcodes99/cockpit-tools&type=Date)](https://star-history.com/#jlcodes99/cockpit-tools&Date)

---

## Sponsor

If you find this project useful, consider supporting it here: [☕ Donate](docs/DONATE.en.md)

Every bit of support helps sustain open-source development. Thank you!

---

## 👥 Core Contributors

Thank you to the developers who have helped shape Cockpit Tools.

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

[View all contributors →](https://github.com/jlcodes99/cockpit-tools/graphs/contributors)

---

## Acknowledgments

- Antigravity account switching logic references: [Antigravity-Manager](https://github.com/lbjlaq/Antigravity-Manager)
- The Codex API service integrates CLIProxyAPI. Codex Live WebRTC/sideband support, Responses WebSocket state safety, canonical token accounting v2, Multi-Agent V2 compatibility, Grok CLI accounts and OAuth, Grok `apply_patch` protocol compatibility, and account-pool error classification and recovery boundaries reference its open-source implementation: [router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI) (MIT)
- Third-party provider presets and model mapping for Codex, Claude CLI, and Claude Desktop Gateway, along with the approach to aggregating actual usage from session JSONL files, reference: [CC Switch](https://github.com/farion1231/cc-switch)
- The optional Claude sign-in helper runtime is based on: [Electron](https://github.com/electron/electron)
- Codex account proxies use [Mihomo](https://github.com/MetaCubeX/mihomo) as a separate process for supported Clash nodes and groups. Configuration semantics for node options, nested groups, and built-in blocking policies, local connection-log APIs, health checks, and failover design reference its official source and documentation. Users explicitly download or import the engine; the host installer does not bundle it. This does not imply an official partnership.

Thanks to the authors of these projects for their open-source contributions! If these projects have helped you, please give them a ⭐ Star to show your support!
---

## License

This project is licensed under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).

- Allowed: personal learning, research, and non-commercial use/modification (with attribution and share-alike obligations).
- Not allowed: any commercial use without authorization (including internal commercial operations, external paid services, paid product integration, or resale/redistribution for profit).
- Commercial license: contact the author for a separate written commercial license and pricing.

---

## Disclaimer

This project is for personal learning and research purposes only. By using this project, you agree to:

- Not use this project for any commercial purposes without prior written authorization from the author
- Bear all risks and responsibilities of using this project
- Comply with relevant terms of service and laws and regulations

The project author is not responsible for any direct or indirect losses arising from the use of this project.
