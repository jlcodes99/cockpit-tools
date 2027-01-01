<a name="top"></a>

# Cockpit Tools · 사용 가이드

[简体中文](guide.md) · [English](guide.en.md) · **한국어** · [Português](guide.pt-br.md)

[← 프로젝트 홈](../README.ko.md) · [화면 및 데모](screenshots.ko.md) · [최신 버전 다운로드](https://github.com/jlcodes99/cockpit-tools/releases/latest)

[시작하기](#start) · [설치 안내](#install) · [계정 및 플랫폼](#platforms) · [Codex API 서비스](#api) · [도구](#tools) · [설정 안내](#settings) · [데이터 및 개인정보 보호](#privacy) · [문제 해결](#troubleshooting) · [CLI, MCP 및 스킬](#cli) · [개발 및 빌드](#development)

<a name="start"></a>

## 시작하기

1. 사이드바에서 플랫폼을 선택하고 **계정 추가**를 눌러 로그인하거나 계정을 가져오세요.
2. **작업 공간**에서 현재 계정과 다음 초기화 시간을 확인하세요. **계정**에서 두 계정을 비교할 수 있습니다.
3. 프로젝트를 동시에 진행하려면 다중 실행을 지원하는 플랫폼에서 **다중 인스턴스**를 열어 작업 폴더와 계정을 지정하세요.

**설정 → 모양 → 화면 구성**에서 새 버전과 클래식 버전을 전환하세요. 계정과 설정은 두 버전에서 공유됩니다.

[작업 공간 ↗](screenshots.ko.md#workspace) · [계정별 할당량 비교 ↗](screenshots.ko.md#account-library) · [클래식 대시보드 ↗](screenshots.ko.md#dashboard-overview)

<a name="install"></a>

## 설치 안내

[GitHub Releases](https://github.com/jlcodes99/cockpit-tools/releases)

| 운영체제 | [최신 버전 다운로드](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (권장) · `_x64-setup.exe` · `x64-portable.zip` (휴대용) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

Windows 휴대용 ZIP을 압축 해제한 뒤 포함된 `Cockpit Tools.exe`(또는 동명의 주 실행 파일)를 그대로 실행하십시오. Windows 10/11에 Microsoft Edge WebView2 Runtime이 필요합니다. 계정과 설정은 현재 Windows 사용자의 데이터 디렉터리에 저장되며 ZIP 폴더와 함께 이동하지 않습니다.

### macOS에서 Homebrew로 설치

> Homebrew가 설치되어 있어야 합니다.

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

macOS 정식 배포 절차에는 Apple Developer ID 서명과 공증이 포함됩니다. 일반 설치에는 `--no-quarantine` 옵션이 필요하지 않습니다.

Homebrew에서 이미 앱이 있다고 알린다면(예: `already an App at '/Applications/Cockpit Tools.app'`), 기존 앱을 삭제한 뒤 다시 설치하십시오:

```bash
rm -rf "/Applications/Cockpit Tools.app"
brew install --cask cockpit-tools
```

또는 기존 앱을 강제로 덮어써서 설치할 수 있습니다:

```bash
brew install --cask --force cockpit-tools
```

<a name="platforms"></a>

## 계정 및 플랫폼

개발 버전의 이름을 사용하며 이전 이름은 괄호에 표시했습니다. Grok Build와 Grok CLI는 서로 다른 항목입니다.

| 분류 | 플랫폼 및 도구 |
| --- | --- |
| 코딩 도우미 | [Codex](#codex) · [Antigravity / Antigravity IDE / agy](#antigravity) · [Claude Code / Claude Desktop](#claude) · [GitHub Copilot](#copilot) |
| 편집기 및 터미널 | [Devin (Windsurf)](#devin) · [Grok Build (Cursor)](#grok-build) · [Grok CLI](#grok) · [Kiro](#kiro) · [Zed](#zed) · [ZCode](#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](#workbuddy-code-cn) · [Qoder](#qoder) · [Qoder CN](#qoder-cn) |
| Trae 제품군 | [Trae](#trae) · [TraeWork](#trae) · [Trae CN](#trae) · [TraeWork CN](#trae) |
| 데스크톱 앱 | [Gemini Desktop](#gemini) (macOS 전용) · [WorkBuddy](#workbuddy) · [WorkBuddy AI](#workbuddy-ai) (macOS 및 Windows) · [MiniMax Code](#minimax) |
| 계정 연결 | [T3 Code](#t3code) · [Orca](#orca) · [Codex API 서비스](#api) |

<a name="codex"></a>

### Codex

- **계정 고정과 이미지 생성 계정**　계정의 더보기 메뉴에서 **고정**을 선택하면 목록 상단에 표시됩니다. API 요청 순서는 그대로 유지됩니다. 이미지 생성 계정을 태그로 필터링한 뒤 계정 옆의 태그를 누르면 다른 페이지를 포함한 필터 결과에서 해당 태그가 있는 계정을 한 번에 선택하거나 해제할 수 있습니다.
- **쿼터 표시**: 5시간 및 주간 쿼터 상태를 명확하게 표시
- **플랜 식별**: 계정 Plan 유형(Basic, Plus, Team 등)을 자동으로 인식

[Codex 계정 개요 ↗](screenshots.ko.md#codex-list)

<a name="codex-instances"></a>

#### Codex 다중 인스턴스

Codex 역시 다중 계정·다중 인스턴스 병렬 실행을 지원합니다. 예를 들어 Codex 두 개를 동시에 열어 각각 다른 계정에 연결하고, 서로 다른 프로젝트를 독립적으로 처리할 수 있습니다.

- **계정 격리**: 각 인스턴스가 서로 다른 계정에 연결되어 독립적으로 실행
- **프로젝트 병렬 처리**: 여러 작업/프로젝트를 동시에 수행
- **매개변수 격리**: 인스턴스 디렉터리와 시작 매개변수를 사용자 지정 가능

[Codex 다중 인스턴스 ↗](screenshots.ko.md#codex-instances)

<a name="api"></a>

### Codex API 서비스

사이드바에서 API 서비스를 열고 계정 풀에 계정을 추가하세요. 개요에서 기본 URL과 접근 범위를 확인하고 클라이언트 키를 관리합니다. 통계와 로그에서 요청을 확인할 수 있습니다. 로컬 API 서비스는 앱에 내장된 Rust 엔진에서 실행됩니다.

[Codex API 서비스 ↗](screenshots.ko.md#codex-api-service)

<details>
<summary>음성 프록싱</summary>

네이티브 Codex backend 실시간 라우트와 `/transcribe`를 지원하며, `/v1/audio/transcriptions`, `/v1/audio/translations`, `/v1/audio/speech` 및 `/v1` 없는 별칭도 지원합니다. OAuth 트랜스크리브는 ChatGPT backend를 사용합니다. 호환 엔드포인트는 `file`, `language`, JSON/텍스트 출력을 지원하며, `model`은 호환성용 필드이고 실제 모델은 backend가 선택합니다. 타임스탬프 자막, 스트리밍 트랜스크리브 등 그 밖의 오디오 작업에는 해당 API를 지원하는 API Key 제공자가 필요합니다. 네이티브 `/transcribe`는 multipart 필드를 그대로 유지하며, API Key 전달 방식은 요청에 모델이 없으면 `gpt-4o-mini-transcribe`를 기본값으로 사용합니다. 요청은 26 MiB와 2분으로 제한되며, 업로드된 오디오는 요청 스냅샷에서 제외됩니다. 로컬 게이트웨이로 실제 전송된 요청만 처리됩니다. 모델 제공자를 설정해도 공식 트랜스크리브 서비스를 계속 사용하는 클라이언트나 클라이언트 자체에서 제한한 마이크로를 여는 것은 허용되지 않습니다.

효과음, 환경음, 음악을 만들려면 [ChatGPT 또는 Codex의 Sound](https://help.openai.com/en/articles/20001764-generating-sound-in-chatgpt-and-codex)를 지원하는 환경에서 직접 사용하세요. OpenAI는 현재 API로 Sound를 제공하지 않습니다. 호환 공급업체의 `/v1/audio/speech`는 텍스트를 음성으로 변환하며, API 키를 바꿔도 Sound가 활성화되지 않습니다.

</details>

<a name="antigravity"></a>

### Antigravity / Antigravity IDE / agy

- **원클릭 계정 전환**: 수동 로그인/로그아웃 없이 현재 사용 중인 계정을 즉시 전환
- **다양한 가져오기 방식**: OAuth 인증, Refresh Token, 플러그인 동기화
- **깨우기 작업** 계정, 모델과 실행 시간을 선택하고 작업 상태와 최근 실행 결과를 확인하세요.

자동 전환은 Antigravity에서 선택한 연결 중인 Linux x64 호스트에만 적용됩니다. VS Code Remote-SSH로 Windows에 연결할 때는 원격 창의 Antigravity 확장 프로그램에서 로그인하세요. 해당 터미널에서 `agy --app_data_dir=antigravity login --status`를 실행해 프로필의 로그인 상태를 확인한 후 확장 프로그램에 표시된 계정을 확인하세요. 인증 파일이나 로그인 코드를 공유하지 마세요. [Google의 SSH 로그인 안내](https://antigravity.google/docs/install/?tab=cli)를 참고하세요.

[Antigravity 계정 개요 ↗](screenshots.ko.md#antigravity-list) · [깨우기 작업 ↗](screenshots.ko.md#wakeup-detail)

세션 사용량은 로컬 토큰 기록을 모델, 대화, 작업 공간별로 집계합니다. 할당량 예측은 이전 사용량과 알려진 초기화 시간을 사용하며, 정보가 부족한 날은 미확정으로 표시합니다. 예약된 깨우기는 모델에 요청을 보내므로 할당량이 차감되거나 인증이 필요할 수 있습니다.

[Antigravity 세션 사용량 ↗](screenshots.ko.md#antigravity-usage) · [할당량 예측 ↗](screenshots.ko.md#antigravity-forecast)

#### Antigravity 다중 인스턴스

데스크톱 앱과 IDE를 각각 관리하며 프로젝트별로 작업 디렉터리와 실행 옵션을 설정할 수 있습니다. 자체 SQLite 로그인 정보를 사용하는 구버전 IDE에서는 인스턴스마다 계정을 분리할 수 있습니다. IDE 2.6부터는 로그인을 공유하므로 별도 디렉터리는 프로젝트와 로컬 설정만 분리합니다. 공식 `agy` CLI 1.5.22 이상에서는 계정별 독립 로그인을 선택할 수 있습니다.

[Antigravity 다중 인스턴스 ↗](screenshots.ko.md#antigravity-instances)

[↑ 목차로 돌아가기](#top)

<a name="claude"></a>

### Claude Code / Claude Desktop

Claude 화면에서 Claude Code 또는 Claude Desktop을 선택하여 계정과 모델 제공업체를 관리하세요. 데스크톱 계정에서는 구독 상태도 확인할 수 있습니다.

<a name="gemini"></a>

### Gemini Desktop

macOS에서 Gemini 데스크톱 계정을 추가하고 할당량과 AI 크레딧을 확인하세요. 계정을 바꿔 앱을 실행할 수 있고 메모는 JSON으로 가져오거나 내보낼 수 있습니다.

<a name="workbuddy"></a>

### WorkBuddy

WorkBuddy와 WorkBuddy AI의 계정은 별도로 관리합니다. 사용하는 클라이언트에 맞는 항목을 선택하세요. WorkBuddy Code CN은 이전 버전의 CodeBuddy CN입니다.

<a name="workbuddy-ai"></a>

### WorkBuddy AI

macOS와 Windows에서 브라우저 로그인, 로컬 클라이언트 또는 JSON 가져오기, 잔여 크레딧 확인, 데스크톱 계정 전환을 지원합니다.

<a name="minimax"></a>

### MiniMax Code

MiniMax Code 화면에서 계정을 관리하고 할당량을 확인하거나 출석 체크를 할 수 있습니다.

<a name="t3code"></a>

### T3 Code

연결된 제공업체 계정을 추가하거나 제거하고 기본 계정을 선택하세요. 구독과 잔여 할당량을 확인할 수 있으며 T3 Code 실행 후에는 채팅 입력창에서도 현재 계정의 할당량을 볼 수 있습니다.

<a name="orca"></a>

### Orca

기본 인스턴스에 제공업체 계정이나 로컬 Codex API 서비스를 연결하세요. 작업 공간과 실행 옵션을 설정하고 프록시를 동기화할 수 있습니다. 로컬 Orca Codex 및 Claude Code 설정을 가져와 토큰 사용량도 확인하세요.

<a name="copilot"></a>

### GitHub Copilot

- **계정 가져오기**: OAuth 인증, Token/JSON 가져오기
- **쿼터 보기**: Inline Suggestions / Chat messages 사용량과 초기화 시점 표시
- **플랜 식별**: Free / Individual / Pro / Business / Enterprise 등 플랜 유형을 자동 인식
- **일괄 작업**: 태그와 일괄 작업 지원

#### GitHub Copilot 다중 인스턴스

VS Code 기반 Copilot 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="devin"></a>

### Devin (Windsurf)

- **계정 가져오기**: OAuth 인증, Token/JSON 가져오기, 로컬 가져오기
- **쿼터 보기**: Plan, User Prompt credits, Add-on prompt credits 및 주기 정보 표시
- **일괄 작업**: 태그와 일괄 작업 지원
- **전환 주입**: 계정 전환 후 Devin에 주입하고 실행하는 기능 지원

#### Devin 다중 인스턴스

Devin 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="kiro"></a>

### Kiro

- **계정 가져오기**: OAuth 인증, Token/JSON 가져오기, 로컬 가져오기
- **쿼터 보기**: Plan, User Prompt credits, Add-on prompt credits 및 주기 정보 표시
- **일괄 작업**: 태그와 일괄 작업 지원
- **전환 주입**: 계정 전환 후 Kiro에 주입하고 실행하는 기능 지원

#### Kiro 다중 인스턴스

Kiro 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="grok-build"></a>

### Grok Build (Cursor)

- **계정 가져오기**: OAuth 인증, Token/JSON 가져오기, 로컬 가져오기
- **쿼터 보기**: Total Usage, Auto + Composer, API Usage, On-Demand 및 주기 정보 표시
- **일괄 작업**: 태그와 일괄 작업 지원
- **전환 주입**: 계정 전환 후 Grok Build에 주입하고 실행하는 기능 지원

#### Grok Build 다중 인스턴스

Grok Build 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="grok"></a>

### Grok CLI

- **OAuth 인증**: xAI 공식 OIDC device flow를 지원하며, 브라우저에서 인증이 완료되면 계정을 저장합니다
- **API 키 및 서드파티 엔드포인트**: xAI 공식 API 키와 함께 OpenAI 호환 서드파티 `Base URL` 및 모델 ID를 지원합니다. 설정은 계정별 `config.toml`에 기록되며, 키는 해당 CLI 프로세스를 시작할 때만 환경 변수로 주입됩니다
- **Cursor 로그인**　통합 버전의 Grok CLI에서 로그인한 뒤 로컬 가져오기를 선택하세요. 같은 `auth.json`에 이전 xAI 로그인이 남아 있어도 Cursor 세션과 구분합니다. Cursor 세션 갱신과 사용량 확인은 공식 CLI에서 진행하세요. Codex API 서비스에는 xAI 로그인이 필요합니다.
- **가져오기 및 내보내기**　`~/.grok/auth.json`이나 직접 선택한 JSON 파일을 가져올 수 있습니다. 계정 페이지에서 내보낸 전체 JSON에는 **로그인 자격 증명이 포함되며** 다시 가져올 수 있습니다. 파일을 안전하게 보관하고 이슈에 첨부하지 마세요.
- **실제 계정 전환**: 선택한 계정을 Grok CLI 공식 registry 형식으로 기본 `~/.grok/auth.json`에 기록하며, 파일 내 다른 registry scope은 그대로 유지합니다
- **쿼터 및 플랜**: 공식 billing/user/subscriptions 엔드포인트를 조회해 주기, 사용량, 제품별 쿼터, 플랜 원시 값을 표시하고 Grok Code 접근 가능 여부를 기록합니다
- **토큰 유지 관리**: access token 자동 갱신, refresh token rotation, 쿼터 경보 지원

#### Grok CLI 다중 인스턴스

Grok CLI 기본 인스턴스는 보통 공식 `~/.grok` 디렉터리를 그대로 사용하며 `GROK_HOME`을 설정하지 않고 실행됩니다. 관리되는 인스턴스는 별도의 디렉터리를 사용합니다. 서드파티 엔드포인트를 포함한 API 키 계정은 공식 OAuth session이 자격 증명 우선순위를 차지하지 않도록 항상 계정 전용 `GROK_HOME`으로 실행됩니다.

- **계정 바인딩**: 기본 인스턴스는 현재 계정을 따라갈 수 있고, 관리되는 각 인스턴스는 서로 다른 계정을 바인딩할 수 있습니다
- **실행 격리**: 관리되는 인스턴스는 `auth.json`, `config.toml`, 작업 디렉터리, 시작 매개변수가 서로 분리됩니다
- **터미널 수명 주기**: 터미널 실행 명령어 생성 또는 실행, 인스턴스 종료, 전체 인스턴스 닫기 지원
- **디렉터리 보호**: 기본이 아닌 인스턴스는 기본 관리 루트 안에만 생성할 수 있으며, 삭제 시 휴지통으로 이동합니다. 기존 설정에 남아 있는 외부 경로는 등록 해제만 될 뿐 쓰기나 삭제 대상이 되지 않습니다

<a name="codebuddy"></a>

### CodeBuddy

- **계정 가져오기**: OAuth 인증 및 Token/JSON 가져오기
- **쿼터 보기**: 쿼터 조회, 주기 정보, 추가 크레딧 표시
- **일괄 작업**: 태그와 일괄 작업 지원
- **전환 주입**: 계정 전환 후 CodeBuddy에 주입하고 실행하는 기능 지원

#### CodeBuddy 다중 인스턴스

CodeBuddy 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="workbuddy-code-cn"></a>

### WorkBuddy Code CN (CodeBuddy CN)

- **계정 가져오기**: OAuth 인증, Token/JSON 가져오기, 로컬 클라이언트 가져오기 지원
- **쿼터 보기**: 플랜과 사용량 상태를 표시하고, 상세 쿼터 정보는 공식 웹페이지에서 바로 확인할 수 있습니다
- **일괄 작업**: 태그와 일괄 작업 지원
- **전환 주입**: 계정 전환 후 클라이언트의 로컬 인증 저장 규칙에 따라 기록하고 WorkBuddy Code CN을 실행하는 기능 지원

#### WorkBuddy Code CN 다중 인스턴스

WorkBuddy Code CN 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="qoder"></a>

### Qoder

- **계정 가져오기**: 로컬 가져오기 및 JSON 가져오기 지원
- **쿼터 보기**: Credits 사용량, 남은 크레딧, 플랜 원시 값 표시
- **일괄 작업**: 태그, 필터, 내보내기, 일괄 삭제/새로고침 지원
- **전환 주입**: 계정 전환 후 Qoder에 주입하고 실행하는 기능 지원

#### Qoder 다중 인스턴스

Qoder 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="qoder-cn"></a>

### Qoder CN

Qoder와 Qoder CN의 계정 목록은 분리되어 있습니다. 해당 플랫폼에서 계정을 추가하세요.

<a name="trae"></a>

### Trae / TraeWork / Trae CN / TraeWork CN

- **계정 가져오기**: 로컬 가져오기 및 JSON 가져오기 지원
- **쿼터 보기**: 플랜 원시 값, 달러 소비액/총 한도, 초기화 시점 표시
- **일괄 작업**: 태그, 필터, 내보내기, 일괄 삭제/새로고침 지원
- **Trae 스위트**: Trae, TraeWork, Trae CN, TraeWork CN 기본 클라이언트의 로컬 가져오기와 전환 주입을 지원하며, 기본적으로 Trae 그룹으로 묶입니다
- **전환 주입**: 각 클라이언트의 실제 디스크 기록 규칙에 따라 인증 상태를 기록하고 대상 클라이언트를 실행하는 기능 지원

#### Trae 다중 인스턴스

기존 Trae 클라이언트 인스턴스를 격리된 프로필과 수명 주기 제어와 함께 관리합니다.

- **프로필 격리**: 각 인스턴스가 자체 사용자 데이터 디렉터리를 사용
- **빠른 수명 주기 제어**: 인스턴스 시작/종료/강제 종료
- **창 제어**: 인스턴스 창 열기 및 전체 인스턴스 닫기

<a name="zed"></a>

### Zed

- **계정 가져오기**: 공식 OAuth 로그인, JSON 가져오기, 현재 로컬 로그인 상태 가져오기 지원
- **사용량 보기**: 구독 상태, Edit Predictions, Token Spend, Spend Limit, 청구 주기 종료일 표시
- **일괄 작업**: 태그, 필터, 내보내기, 일괄 삭제/새로고침 지원
- **전환 주입**: Zed 클라이언트의 실제 로컬 저장 규칙에 따라 선택한 계정을 적용하고, 필요하면 공식 클라이언트를 재시작합니다

<a name="zcode"></a>

### ZCode

- **공식 로그인**: ZCode를 종료한 상태에서 Cockpit 내장 인증 창을 통해 Z.ai 또는 BigModel OAuth를 완료합니다. 해당 창이 공식 `zcode://` 콜백을 직접 가로채 계정을 저장합니다
- **가져오기 및 내보내기**: `~/.zcode/v2/credentials.json`의 암호화된 로컬 자격 증명을 읽고, JSON 가져오기·내보내기 및 계정 백업을 지원합니다
- **쿼터 보기**: 구독 플랜과 모델별 쿼터를 조회하며 플랜 원시 값을 그대로 유지합니다
- **일괄 작업**: 태그, 검색, 플랜 필터, 내보내기, 일괄 삭제/새로고침
- **실제 계정 전환**: ZCode 공식 자격 증명 형식으로 선택한 계정을 암호화하여 기본 클라이언트 로그인 데이터에 기록합니다

#### ZCode 다중 인스턴스

ZCode 인스턴스를 Electron 사용자 데이터, 세션 데이터, ZCode 데이터 디렉터리가 각각 분리된 상태로 관리합니다.

- **계정 바인딩**: 각 인스턴스에 서로 다른 계정을 바인딩하거나 현재 계정을 따라갈 수 있습니다
- **독립 실행**: 인스턴스 자격 증명과 업무 데이터가 서로 격리됩니다
- **수명 주기 제어**: 관리되는 인스턴스의 시작, 종료, 포커스 이동, 전체 닫기 지원

[↑ 목차로 돌아가기](#top)

<a name="tools"></a>

## 도구

도구에서 작업이나 플랫폼별 기능을 찾을 수 있습니다. 프록시 관리에서 구독을 펼쳐 노드를 할당하거나 기본 프록시를 지정하세요. 프록시 엔진을 설치한 뒤 노드 연결을 따로 확인하세요.

[도구 ↗](screenshots.ko.md#toolbox) · [프록시 관리 ↗](screenshots.ko.md#proxy-management)

<a name="settings"></a>

## 설정 안내

- **개인화 설정**: 테마 전환, 언어 설정, 자동 새로고침 간격
- **플랫폼 관리**: Grok CLI / WorkBuddy Code CN / Qoder / Trae 스위트 / Zed / ZCode의 플랫폼 설정과 쿼터 경보를 중앙에서 관리

[화면 구성 및 테마 ↗](screenshots.ko.md#settings-page)

<details>
<summary>화면 언어</summary>

🇺🇸 English · 🇨🇳 简体中文 · 繁體中文 · 🇯🇵 日本語 · 🇩🇪 Deutsch · 🇪🇸 Español · 🇫🇷 Français · 🇮🇹 Italiano · 🇰🇷 한국어 · 🇧🇷 Português · 🇷🇺 Русский · 🇹🇷 Türkçe · 🇵🇱 Polski · 🇨🇿 Čeština · 🇸🇦 العربية · 🇻🇳 Tiếng Việt · 🇮🇩 Bahasa Indonesia

</details>

### 일반 설정 및 모양

- **언어 및 테마** 원하는 표시 언어를 선택하세요. 시스템 테마를 따르거나 야간에는 어두운 테마로 전환할 수 있습니다.
- **창 닫기** 백그라운드에서 계속 사용하려면 트레이로 최소화를 선택하세요. 매번 물어보도록 설정할 수도 있습니다.
- **데이터 디렉터리와 실행 경로** 계정과 설정은 기본 디렉터리에 두고 백업이나 문제 해결 시 위치를 확인하세요. 실행 경로는 비워 두면 자동 감지합니다. 별도 경로에 설치했거나 감지에 실패한 경우에만 실행 파일을 지정하세요.
- **OpenCode 연동** Codex 계정을 전환할 때 OpenCode 로그인도 동기화하려면 OpenCode 자동 재시작을 켜세요.

### 할당량 자동 새로고침

Antigravity, Codex, GitHub Copilot, Devin, Kiro, Grok Build, Grok CLI, CodeBuddy, WorkBuddy Code CN, Qoder, Trae 제품군 및 Zed 등의 새로고침 간격을 개별 설정할 수 있습니다. Grok CLI에서 xAI OAuth로 로그인한 계정은 토큰도 자동으로 갱신됩니다.

처음에는 **5~10분**을 권장합니다. 자주 전환할 때는 **2분**으로 줄일 수 있지만 요청 횟수가 늘어납니다. 할당량 초기화 시 깨우기 작업 중 일부는 최소 간격이 적용되며 화면에 안내됩니다.

### 네트워크 서비스

로컬 플러그인은 WebSocket으로 `127.0.0.1`에 연결합니다. 연동하지 않는다면 서비스를 꺼도 됩니다. 기본 포트는 `19528`입니다. 포트를 변경한 경우 저장 후 앱을 재시작하세요. 지정한 포트가 사용 중이면 읽기 전용 항목에서 실제 사용 중인 포트를 확인하세요.

### 권장 설정

1. **일상적인 사용** 기본 경로를 유지하고 10분마다 갱신합니다. 플러그인을 쓰지 않으면 WebSocket을 끕니다.
2. **잦은 계정 전환** 2~5분마다 갱신하고 필요한 경우 플러그인과 OpenCode 연동을 켭니다.
3. **공용 컴퓨터** 사용하지 않는 서비스를 끄고 데이터 디렉터리를 공유하지 마세요. 쓰지 않는 계정은 주기적으로 정리하세요.

<a name="privacy"></a>

## 데이터 및 개인정보 보호

웹 보고서는 기본적으로 이 기기에서만 열립니다. 네트워크 설정에서 LAN 접속을 허용할 수 있습니다. API 서비스는 별도의 접근 범위와 클라이언트 키를 사용합니다. SSH 원격 환경의 계정 작업은 선택한 호스트에서 실행됩니다.

- **로컬 데스크톱 도구입니다**: 이 프로젝트 전용 클라우드 계정을 별도로 만들 필요가 없으며, 프로젝트가 운영하는 클라우드에 계정 목록을 저장하지도 않습니다.
- **데이터는 주로 사용자의 컴퓨터에 저장됩니다**:
  - `~/.cockpit_tools`: 플랫폼별 계정, 공용 설정, 로그, 백업, 인스턴스 설정. 개발 환경은 `~/.cockpit_tools_dev`를 사용하며, `COCKPIT_TOOLS_DATA_DIR`로 사용자 지정 디렉터리를 지정할 수 있습니다
  - 기존 설치는 백그라운드에서 Unix 심볼릭 링크 또는 Windows 디렉터리 정션을 통해 `~/.antigravity_cockpit` / `~/.antigravity_cockpit_dev`에 새 이름의 호환 진입점을 자동 생성합니다. 수동 마이그레이션은 필요 없습니다. 기존 실제 디렉터리와 기존 인스턴스 경로는 그대로 유지되고, 두 진입점은 같은 데이터를 읽고 씁니다. 현재 세션은 기존 경로를 유지하며, 이후 실행부터 새 진입점을 사용합니다. 링크를 만들 수 없으면 기존 디렉터리를 계속 사용합니다. 새 이름과 기존 이름이 서로 다른 디렉터리를 가리키는 경우에도 기존 디렉터리를 유지하며, 자동으로 병합하거나 덮어쓰지 않습니다
  - 관리되는 인스턴스는 기본적으로 공용 디렉터리의 `instances/<플랫폼>`에 위치합니다. Windows에서는 일부 플랫폼이 `%APPDATA%\.cockpit_tools\instances\<플랫폼>`을 사용하며, 기존 디렉터리에도 동일한 자동 호환이 적용됩니다. 사용자 지정 디렉터리는 그대로 유지됩니다
  - `~/.codex`: Codex 공식 현재 로그인 `auth.json`
  - `~/.grok`: Grok CLI 공식 기본 인스턴스와 현재 로그인 `auth.json`
  - `~/.zcode/v2`: ZCode 공식 현재 로그인 암호화 자격 증명과 쿼터 캐시
  - 시스템 애플리케이션 데이터 디렉터리의 `com.jlcodes.cockpit-tools`: 호스트 애플리케이션의 WebView 상태 등. 과거의 `com.antigravity.cockpit-tools` 디렉터리는 기존 데이터 가져오기에만 사용됩니다
- **Grok CLI 자격 증명**　Cockpit은 자체 계정 상세 정보를 암호화해 저장합니다. 공식 CLI의 `auth.json`과 계정 페이지에서 내보낸 전체 JSON에는 평문 자격 증명이 포함되므로 진단 정보를 공유할 때 두 파일을 제외하세요.
- **WebSocket는 기본적으로 로컬 전용입니다**: `127.0.0.1`에 바인딩되며 기본 포트는 `19528`입니다. 설정에서 끄거나 포트를 변경할 수 있습니다
- **네트워크에 연결되는 시점**: OAuth 로그인, 토큰 갱신, 쿼터 조회, 업데이트 확인 등 공식 API 요청이 필요할 때입니다
- **macOS 개인정보 권한 알림**: Cockpit Tools에서 Codex/agent를 시작한 뒤, agent가 실행한 shell 명령이 바탕화면·문서·다운로드·사진 같은 보호된 폴더에 접근하면 macOS가 "Cockpit Tools가 …에 접근하려고 합니다"와 같은 형태로 권한 요청을 표시할 수 있습니다. 해당 명령이 Cockpit Tools가 시작한 하위 프로세스이기 때문에 macOS가 권한 요청의 주체를 호스트 애플리케이션으로 귀속시키기 때문입니다. 이는 Cockpit Tools 본체가 해당 폴더를 직접 스캔한다는 뜻은 아닙니다. 현재 agent 작업과 실행될 명령을 신뢰하는 경우에만 허용하시고, 판단이 서면 거절하거나 프로젝트가 있는 일반 작업 디렉터리에서 먼저 실행하십시오
- **실용적인 안전 조언**:
  1. 플러그인 연동이 필요 없다면 WebSocket를 끄십시오.
  2. 사용자 디렉터리 전체를 그대로 공유하지 마십시오. 백업·공유 전에 토큰 파일은 마스킹하십시오.
  3. 공용·공공 컴퓨터에서는 사용을 마친 뒤 계정을 삭제하고 앱을 종료하십시오.

[↑ 목차로 돌아가기](#top)

<a name="troubleshooting"></a>

## 문제 해결

### macOS에서 앱이 손상되었다는 경고가 나오면 어떻게 하나요?

처음 실행할 때 인터넷에서 다운로드한 앱이라는 확인 창이 나타날 수 있습니다. 손상 경고가 계속되면 [공식 릴리스](https://github.com/jlcodes99/cockpit-tools/releases)에서 서명과 공증이 명시된 버전을 다시 다운로드하고 `SHA256SUMS.txt`를 확인한 후 재설치하세요. 서명되지 않은 이전 버전이나 로컬 개발 빌드, 수정된 앱은 차단될 수 있습니다. 일반 설치 과정에서는 Gatekeeper를 끄거나 격리 속성을 삭제할 필요가 없습니다. 문제가 계속되면 버전과 프로세서 종류, 전체 오류 메시지를 알려 주세요.

<a name="cli"></a>

## CLI, MCP 및 스킬

macOS와 Windows에서 설정 → 정보의 명령줄 도구를 설치한 후 새 터미널을 여세요. 아래 명령은 캐시된 할당량을 조회합니다. `--refresh`를 추가하면 저장된 로그인으로 서비스에 접속합니다.

```bash
cockpit-cli quota --json
cockpit-cli quota codex --refresh --json
```

[CLI, MCP 및 스킬 (English)](guide.en.md#cli)

<a name="development"></a>

## 개발 및 빌드

### 사전 준비

- Node.js `^20.19.0 || >=22.12.0`
- npm v9+
- Rust (Tauri 런타임)

### 의존성 설치

```bash
npm install
```

### 개발 모드

```bash
npm run tauri:dev
```

### 빌드

```bash
npm run tauri build
```

[↑ 목차로 돌아가기](#top) · [프로젝트 홈](../README.ko.md) · [화면 및 데모](screenshots.ko.md)
