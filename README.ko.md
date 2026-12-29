<h1 align="center"><img src="src-tauri/icons/128x128.png" alt="" width="52" align="absmiddle" /> Cockpit Tools</h1>

<p align="center"><a href="README.md">简体中文</a> · <a href="README.en.md">English</a> · <strong>한국어</strong> · <a href="README.pt-br.md">Português</a></p>

<p align="center"><strong>Codex, Claude, Antigravity 등 여러 AI 코딩 도구의 계정을 한곳에서 관리하세요.</strong><br />남은 할당량과 초기화 시간을 비교하고 프로젝트별로 인스턴스를 실행하세요.</p>

<p align="center">
  <a href="https://github.com/jlcodes99/cockpit-tools"><img src="https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold" alt="GitHub stars" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue" alt="GitHub downloads" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat" alt="GitHub release" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/issues"><img src="https://img.shields.io/github/issues/jlcodes99/cockpit-tools" alt="GitHub issues" /></a>
</p>

<p align="center"><a href="https://github.com/jlcodes99/cockpit-tools/releases/latest"><strong>다운로드</strong></a> · <a href="#quick-start">시작하기</a> · <a href="docs/guide.ko.md">가이드</a> · <a href="CHANGELOG.md">변경 기록</a></p>

<p align="center">
  <a href="docs/screenshots.ko.md#workspace">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/workspace_dark.png" />
      <img src="docs/images/en/workspace.png" alt="현재 계정의 잔여 할당량, 전환할 수 있는 계정, 다음 초기화 시간을 확인하세요." width="100%" />
    </picture>
  </a>
  <br /><sub>개발 버전의 작업 공간과 예시 데이터입니다. &nbsp;<a href="docs/screenshots.ko.md">화면 및 데모 →</a></sub>
</p>

## 스폰서

<table>
  <tr>
    <td width="120" align="center">
      <a href="https://apikey.fun/register?aff=COCKPIT">
        <img src="src/assets/icons/apikey-fun.png" alt="APIKEY.FUN" width="72" />
      </a>
    </td>
    <td>
      <a href="https://apikey.fun/register?aff=COCKPIT"><strong>APIKEY.FUN</strong></a>은(는) 기업과 개인 개발자를 위해 안정적이고 효율적이며 저렴한 AI 모델 API 연동을 제공하는 전문 기업급 서비스입니다. Claude, OpenAI, Gemini 등 주요 인기 모델을 지원하며, 가격은 공식 가격의 7%까지 저렴합니다. 이 프로젝트의 <a href="https://apikey.fun/register?aff=COCKPIT"><strong>전용 링크</strong></a>로 가입하면 <strong>충전 시 5% 할인</strong>을 상시 받을 수 있습니다.
    </td>
  </tr>
  <tr>
    <td width="120" align="center">
      <a href="https://roxybrowser.cn?code=0326VTDA">
        <img src="src/assets/icons/roxybrowser.jpg" alt="RoxyBrowser" width="96" />
      </a>
    </td>
    <td>
      <a href="https://roxybrowser.cn?code=0326VTDA"><strong>RoxyBrowser</strong></a>는 다중 계정 운영과 AI 자동화 시나리오를 위한 지문 브라우저로, 독립적인 브라우저 지문 환경, Cookie / 저장소 격리, Roxy 네이티브 주거용 IP, 팀 협업, API / MCP 자동화를 지원합니다. AI 계정 매트릭스 관리, 계정 연관 위험 감소, 장기 사용 안정성 향상에 적합합니다. Cockpit <a href="https://roxybrowser.cn?code=0326VTDA"><strong>초대 링크</strong></a>로 가입 또는 구매하면 팬 할인 10%를 받을 수 있습니다.
    </td>
  </tr>
</table>

<a name="quick-start"></a>

## 시작하기

| 운영체제 | [최신 버전 다운로드](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (권장) · `_x64-setup.exe` · `x64-portable.zip` (휴대용) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

<details>
<summary>macOS에서 Homebrew로 설치</summary>

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

</details>

1. 사이드바에서 플랫폼을 선택하고 **계정 추가**를 눌러 로그인하거나 계정을 가져오세요.
2. **작업 공간**에서 현재 계정과 다음 초기화 시간을 확인하세요. **계정**에서 두 계정을 비교할 수 있습니다.
3. 프로젝트를 동시에 진행하려면 다중 실행을 지원하는 플랫폼에서 **다중 인스턴스**를 열어 작업 폴더와 계정을 지정하세요.

[설치 방법 보기](docs/guide.ko.md#install) · [문제 해결](docs/guide.ko.md#troubleshooting)

**설정 → 모양 → 화면 구성**에서 새 버전과 [클래식 버전](docs/screenshots.ko.md#dashboard-overview)을 전환하세요. 계정과 설정은 두 버전에서 공유됩니다.

## 주요 기능

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/account_library.png"><img src="docs/images/en/account_library.png" alt="계정별 할당량 비교" width="100%" /></a><br />
      <strong>계정별 할당량 비교</strong><br />
      <sub>두 계정의 요금제, 남은 할당량, 초기화 시간을 나란히 비교하세요.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_instances.png"><img src="docs/images/en/codex_instances.png" alt="Codex 다중 인스턴스" width="100%" /></a><br />
      <strong>Codex 다중 인스턴스</strong><br />
      <sub>프로젝트별 계정을 지정하고 실행 상태를 확인하거나 해당 창으로 이동하세요.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/antigravity_usage.png"><img src="docs/images/en/antigravity_usage.png" alt="Antigravity 세션 사용량" width="100%" /></a><br />
      <strong>Antigravity 세션 사용량</strong><br />
      <sub>입력, 출력, 추론, 캐시별 토큰 사용량을 일 단위로 살펴보세요.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_api_service.png"><img src="docs/images/en/codex_api_service.png" alt="Codex API 서비스" width="100%" /></a><br />
      <strong>Codex API 서비스</strong><br />
      <sub>로컬 주소, 사용 가능한 계정 수, 요청 성공률과 지원 프로토콜을 확인하세요.</sub>
    </td>
  </tr>
</table>

[전체 화면 보기 →](docs/screenshots.ko.md) · [사용 예시 →](docs/screenshots.ko.md#demos) · [할당량 예측](docs/screenshots.ko.md#antigravity-forecast) · [프록시 관리](docs/screenshots.ko.md#proxy-management) · [도구](docs/screenshots.ko.md#toolbox) · [화면 구성 및 테마](docs/screenshots.ko.md#settings-page)

## 지원 플랫폼

플랫폼 이름을 선택하면 사용법을 볼 수 있습니다. 로그인, 할당량과 다중 실행 지원은 클라이언트 및 버전에 따라 다릅니다.

| 분류 | 플랫폼 및 도구 |
| --- | --- |
| 코딩 도우미 | [Codex](docs/guide.ko.md#codex) · [Antigravity / Antigravity IDE / agy](docs/guide.ko.md#antigravity) · [Claude Code / Claude Desktop](docs/guide.ko.md#claude) · [GitHub Copilot](docs/guide.ko.md#copilot) |
| 편집기 및 터미널 | [Devin (Windsurf)](docs/guide.ko.md#devin) · [Grok Build (Cursor)](docs/guide.ko.md#grok-build) · [Grok CLI](docs/guide.ko.md#grok) · [Kiro](docs/guide.ko.md#kiro) · [Zed](docs/guide.ko.md#zed) · [ZCode](docs/guide.ko.md#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](docs/guide.ko.md#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](docs/guide.ko.md#workbuddy-code-cn) · [Qoder](docs/guide.ko.md#qoder) · [Qoder CN](docs/guide.ko.md#qoder-cn) |
| Trae 제품군 | [Trae](docs/guide.ko.md#trae) · [TraeWork](docs/guide.ko.md#trae) · [Trae CN](docs/guide.ko.md#trae) · [TraeWork CN](docs/guide.ko.md#trae) |
| 데스크톱 앱 | [Gemini Desktop](docs/guide.ko.md#gemini) (macOS 전용) · [WorkBuddy](docs/guide.ko.md#workbuddy) · [WorkBuddy AI](docs/guide.ko.md#workbuddy-ai) (macOS 및 Windows) · [MiniMax Code](docs/guide.ko.md#minimax) |
| 계정 연결 | [T3 Code](docs/guide.ko.md#t3code) · [Orca](docs/guide.ko.md#orca) · [Codex API 서비스](docs/guide.ko.md#api) |

## 관련 문서

[설정 안내](docs/guide.ko.md#settings) · [Codex API 서비스](docs/guide.ko.md#api) · [CLI, MCP 및 스킬](docs/guide.ko.md#cli) · [개발 및 빌드](docs/guide.ko.md#development) · [데이터 및 개인정보 보호](docs/guide.ko.md#privacy)

계정과 설정은 기본적으로 이 기기에 저장됩니다. 로그인, 할당량 새로고침, 깨우기 및 API 요청은 해당 서비스에 접속합니다. 원격 환경에서는 대상 호스트를 확인하세요. 화면이나 백업을 공유하기 전에 이메일, 키, 토큰을 가리세요.

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=jlcodes99/cockpit-tools&type=Date)](https://star-history.com/#jlcodes99/cockpit-tools&Date)

---

## 커뮤니티

QQ 그룹에 참여하거나 위챗으로 연락할 수 있습니다.

| QQ 그룹 | 위챗(개인) |
| :---: | :---: |
| <img src="docs/images/qq_group_20260404_183718.png" width="200" /> | <img src="docs/images/wechat_info.jpg" width="200" /> |

---

## 후원

이 프로젝트가 도움이 되셨다면 후원으로 응원해 주시면 감사하겠습니다: [☕ 후원하기](docs/DONATE.en.md)

작은 후원 하나하나가 오픈소스 개발을 지탱합니다. 감사합니다!

---

## 👥 핵심 기여자

Cockpit Tools의 발전에 크게 기여해 주신 개발자 여러분께 감사드립니다.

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

[모든 기여자 보기 →](https://github.com/jlcodes99/cockpit-tools/graphs/contributors)

---

## 감사의 말

- Antigravity 계정 전환 로직 참고: [Antigravity-Manager](https://github.com/lbjlaq/Antigravity-Manager)
- Codex API 서비스는 CLIProxyAPI를 통합합니다. Codex Live WebRTC/sideband, Responses WebSocket 상태 안전성, canonical token accounting v2, Multi-Agent V2 호환, Grok CLI 계정 및 OAuth, Grok `apply_patch` 프로토콜 호환, 계정 풀 오류 분류 및 상태 복구 경계는 그 오픈소스 구현을 참고했습니다: [router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI) (MIT)
- Codex, Claude CLI, Claude Desktop Gateway의 서드파티 제공자 프리셋과 모델 매핑, 그리고 세션 JSONL에서 실제 사용량을 집계하는 방향 참고: [CC Switch](https://github.com/farion1231/cc-switch)
- Claude 선택적 로그인 helper 런타임은 다음을 기반으로 합니다: [Electron](https://github.com/electron/electron)
- Codex 계정 프록시는 지원되는 Clash 노드와 그룹을 별도 프로세스인 [Mihomo](https://github.com/MetaCubeX/mihomo)로 처리합니다. 노드 매개변수, 중첩 그룹과 내장 차단 정책의 설정 의미론, 로컬 연결 로그 인터페이스, 헬스 체크와 장애 전환 설계는 공식 소스와 문서를 참고했습니다. 커널은 사용자가 직접 다운로드하거나 가져오며 호스트 설치 패키지에 포함되지 않습니다. 이는 공식 제휴를 의미하지 않습니다.

위 프로젝트들의 작성자들의 오픈소스 기여에 감사드립니다! 이 프로젝트들이 도움이 되셨다면 ⭐ Star를 눌러 응원해 주세요!

---

## 라이선스

이 프로젝트는 [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/deed.ko) 라이선스를 따릅니다.

- 허용: 개인 학습·연구 및 비영리 목적의 사용과 수정 (출처 표기 및 동일 방식 공유 의무 포함).
- 불허: 서면 허가를 받지 않은 일체의 상업적 사용 (기업 내부 상업 목적, 유료 외부 서비스, 유료 제품 통합, 전매·유상 재배포 포함).
- 상업 라이선스: 상업적 사용이 필요하면 별도의 서면 상업 라이선스와 견적을 위해 작성자에게 문의하십시오.

---

## 면책 조항

이 프로젝트는 개인 학습 및 연구 목적으로만 제공됩니다. 이 프로젝트를 사용하면 다음에 동의하는 것으로 간주됩니다:

- 작성자의 사전 서면 상업 허가 없이 이 프로젝트를 어떠한 상업적 목적에도 사용하지 않는다
- 이 프로젝트 사용에 따른 모든 위험과 책임을 부담한다
- 관련 서비스 약관과 법률 및 규정을 준수한다

작성자는 이 프로젝트 사용으로 인해 발생한 어떠한 직접적·간접적 손해에도 책임을 지지 않습니다.
