<h1 align="center"><img src="src-tauri/icons/128x128.png" alt="" width="52" align="absmiddle" /> Cockpit Tools</h1>

<p align="center"><a href="README.md">简体中文</a> · <a href="README.en.md">English</a> · <a href="README.ko.md">한국어</a> · <strong>Português</strong></p>

<p align="center"><strong>Gerencie contas do Codex, Claude, Antigravity e de outras ferramentas de programação com IA em um só aplicativo.</strong><br />Compare cotas, veja quando elas são renovadas e abra instâncias separadas por projeto.</p>

<p align="center">
  <a href="https://github.com/jlcodes99/cockpit-tools"><img src="https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold" alt="GitHub stars" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue" alt="GitHub downloads" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/releases"><img src="https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat" alt="GitHub release" /></a>
  <a href="https://github.com/jlcodes99/cockpit-tools/issues"><img src="https://img.shields.io/github/issues/jlcodes99/cockpit-tools" alt="GitHub issues" /></a>
</p>

<p align="center"><a href="https://github.com/jlcodes99/cockpit-tools/releases/latest"><strong>Baixar</strong></a> · <a href="#quick-start">Início</a> · <a href="docs/guide.pt-br.md">Guia</a> · <a href="CHANGELOG.md">Versões</a></p>

<p align="center">
  <a href="docs/screenshots.pt-br.md#workspace">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/workspace_dark.png" />
      <img src="docs/images/en/workspace.png" alt="Confira a cota restante da conta atual, as outras contas disponíveis e as próximas renovações." width="100%" />
    </picture>
  </a>
  <br /><sub>Área de trabalho com dados de exemplo. &nbsp;<a href="docs/screenshots.pt-br.md">Capturas de tela e demonstrações →</a></sub>
</p>

<a name="quick-start"></a>

## Primeiros passos

| Sistema | [Baixar a versão mais recente](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (recomendado) · `_x64-setup.exe` · `x64-portable.zip` (portátil) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

<details>
<summary>Instalar com o Homebrew no macOS</summary>

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

</details>

1. Selecione uma plataforma na barra lateral. Use **Adicionar conta** para entrar ou importar uma conta.
2. Veja a conta em uso e a próxima renovação na **Área de trabalho**. Abra **Contas** para comparar duas contas.
3. Para trabalhar em projetos simultâneos, abra **Instâncias** em uma plataforma compatível e escolha a pasta e a conta de cada instância.

[Instruções de instalação](docs/guide.pt-br.md#install) · [Solução de problemas](docs/guide.pt-br.md#troubleshooting)

Alterne entre os layouts moderno e [clássico](docs/screenshots.pt-br.md#dashboard-overview) em **Configurações → Aparência → Layout da interface**. Ambos compartilham contas e configurações.

## Conheça os recursos

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/account_library.png"><img src="docs/images/en/account_library.png" alt="Comparar contas" width="100%" /></a><br />
      <strong>Comparar contas</strong><br />
      <sub>Compare planos, cotas restantes e horários de renovação lado a lado.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_instances.png"><img src="docs/images/en/codex_instances.png" alt="Instâncias do Codex" width="100%" /></a><br />
      <strong>Instâncias do Codex</strong><br />
      <sub>Vincule contas a projetos, acompanhe as instâncias em execução e encontre suas janelas.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/en/antigravity_usage.png"><img src="docs/images/en/antigravity_usage.png" alt="Consumo do Antigravity" width="100%" /></a><br />
      <strong>Consumo do Antigravity</strong><br />
      <sub>Veja o consumo diário de tokens de entrada, saída, raciocínio e cache.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/en/codex_api_service.png"><img src="docs/images/en/codex_api_service.png" alt="Serviço de API do Codex" width="100%" /></a><br />
      <strong>Serviço de API do Codex</strong><br />
      <sub>Consulte o endereço local, as contas disponíveis, a taxa de sucesso e os protocolos aceitos.</sub>
    </td>
  </tr>
</table>

[Todas as capturas →](docs/screenshots.pt-br.md) · [Demonstrações →](docs/screenshots.pt-br.md#demos) · [Previsão de cotas](docs/screenshots.pt-br.md#antigravity-forecast) · [Gerenciamento de proxies](docs/screenshots.pt-br.md#proxy-management) · [Ferramentas](docs/screenshots.pt-br.md#toolbox) · [Layout e temas](docs/screenshots.pt-br.md#settings-page)

## Plataformas compatíveis

Selecione uma plataforma para ver as instruções. Login, cotas e múltiplas instâncias variam conforme o cliente e a versão.

| Categoria | Plataformas e ferramentas |
| --- | --- |
| Assistentes de programação | [Codex](docs/guide.pt-br.md#codex) · [Antigravity / Antigravity IDE / agy](docs/guide.pt-br.md#antigravity) · [Claude Code / Claude Desktop](docs/guide.pt-br.md#claude) · [GitHub Copilot](docs/guide.pt-br.md#copilot) |
| Editores e terminais | [Devin (Windsurf)](docs/guide.pt-br.md#devin) · [Grok Build (Cursor)](docs/guide.pt-br.md#grok-build) · [Grok CLI](docs/guide.pt-br.md#grok) · [Kiro](docs/guide.pt-br.md#kiro) · [Zed](docs/guide.pt-br.md#zed) · [ZCode](docs/guide.pt-br.md#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](docs/guide.pt-br.md#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](docs/guide.pt-br.md#workbuddy-code-cn) · [Qoder](docs/guide.pt-br.md#qoder) · [Qoder CN](docs/guide.pt-br.md#qoder-cn) |
| Família Trae | [Trae](docs/guide.pt-br.md#trae) · [TraeWork](docs/guide.pt-br.md#trae) · [Trae CN](docs/guide.pt-br.md#trae) · [TraeWork CN](docs/guide.pt-br.md#trae) |
| Aplicativos | [Gemini Desktop](docs/guide.pt-br.md#gemini) (somente macOS) · [WorkBuddy](docs/guide.pt-br.md#workbuddy) · [WorkBuddy AI](docs/guide.pt-br.md#workbuddy-ai) (macOS e Windows) · [MiniMax Code](docs/guide.pt-br.md#minimax) |
| Contas vinculadas | [T3 Code](docs/guide.pt-br.md#t3code) · [Orca](docs/guide.pt-br.md#orca) · [Serviço de API do Codex](docs/guide.pt-br.md#api) |

## Documentação

[Configurações](docs/guide.pt-br.md#settings) · [Serviço de API do Codex](docs/guide.pt-br.md#api) · [CLI, MCP e habilidades](docs/guide.pt-br.md#cli) · [Desenvolvimento e compilação](docs/guide.pt-br.md#development) · [Dados e privacidade](docs/guide.pt-br.md#privacy)

As contas e configurações ficam no dispositivo por padrão. Login, atualização de cotas, ativações e chamadas de API acessam os respectivos serviços. Verifique o servidor ao usar um ambiente remoto. Oculte e-mails, chaves e tokens antes de compartilhar imagens ou cópias de segurança.

## Histórico do Star

[![Gráfico do Histórico do Star](https://api.star-history.com/svg?repos=jlcodes99/cockpit-tools&type=Date)](https://star-history.com/#jlcodes99/cockpit-tools&Date)

---

## Patrocínio

Se você achar este projeto útil, considere apoiá-lo aqui: [☕ Doar](docs/DONATE.pt-br.md)

Toda contribuição ajuda a manter o desenvolvimento de código aberto. Obrigado!

---

## 👥 Principais colaboradores

Agradecemos a quem contribuiu de forma significativa para a evolução do Cockpit Tools.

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

[Ver todos os colaboradores →](https://github.com/jlcodes99/cockpit-tools/graphs/contributors)

---

## Agradecimentos

- Lógica de troca de contas do Antigravity IDE baseada em: [Antigravity-Manager](https://github.com/lbjlaq/Antigravity-Manager)
- Implementação do serviço Codex API desenvolvida com referência a: [router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI)

Agradecemos ao autor do projeto por suas contribuições de código aberto! Se esses projetos lhe foram úteis, por favor, dê a eles uma ⭐ estrela para demonstrar seu apoio!

---

## Licença

Este projeto está licenciado sob a licença [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).

- Permitido: uso pessoal para fins de aprendizagem, pesquisa e uso/modificação não comercial (com atribuição e compartilhamento pela mesma licença).
- Não permitido: qualquer uso comercial sem autorização (incluindo operações comerciais internas, serviços pagos externos, integração com produtos pagos ou revenda/redistribuição com fins lucrativos).
- Licença comercial: entre em contato com o autor para obter uma licença comercial por escrito e os respectivos preços.

---

## Aviso Legal

Este projeto destina-se exclusivamente a fins de aprendizagem e pesquisa pessoal. Ao utilizar este projeto, você concorda em:

- Não utilizar este projeto para fins comerciais sem autorização prévia por escrito do autor.
- Assumir todos os riscos e responsabilidades decorrentes do uso deste projeto.
- Cumprir os termos de serviço, leis e regulamentos aplicáveis.

O autor do projeto não se responsabiliza por quaisquer perdas diretas ou indiretas resultantes do uso deste projeto.
