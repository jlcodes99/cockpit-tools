<a name="top"></a>

# Cockpit Tools · Guia de uso

[简体中文](guide.md) · [English](guide.en.md) · [한국어](guide.ko.md) · **Português**

[← Página inicial](../README.pt-br.md) · [Capturas de tela e demonstrações](screenshots.pt-br.md) · [Baixar a versão mais recente](https://github.com/jlcodes99/cockpit-tools/releases/latest)

[Primeiros passos](#start) · [Instalação](#install) · [Contas e plataformas](#platforms) · [Serviço de API do Codex](#api) · [Ferramentas](#tools) · [Configurações](#settings) · [Dados e privacidade](#privacy) · [Solução de problemas](#troubleshooting) · [CLI, MCP e habilidades](#cli) · [Desenvolvimento e compilação](#development)

<a name="start"></a>

## Primeiros passos

1. Selecione uma plataforma na barra lateral. Use **Adicionar conta** para entrar ou importar uma conta.
2. Veja a conta em uso e a próxima renovação na **Área de trabalho**. Abra **Contas** para comparar duas contas.
3. Para trabalhar em projetos simultâneos, abra **Instâncias** em uma plataforma compatível e escolha a pasta e a conta de cada instância.

Alterne entre os layouts moderno e clássico em **Configurações → Aparência → Layout da interface**. Ambos compartilham contas e configurações.

[Área de trabalho ↗](screenshots.pt-br.md#workspace) · [Comparar contas ↗](screenshots.pt-br.md#account-library) · [Painel clássico ↗](screenshots.pt-br.md#dashboard-overview)

<a name="install"></a>

## Instalação

[GitHub Releases](https://github.com/jlcodes99/cockpit-tools/releases)

| Sistema | [Baixar a versão mais recente](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (recomendado) · `_x64-setup.exe` · `x64-portable.zip` (portátil) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

Para usar a versão portátil no Windows, extraia o ZIP e execute `Cockpit Tools.exe`. É preciso ter o Microsoft Edge WebView2 Runtime. As contas e as configurações permanecem na pasta do usuário do Windows. Para atualizar, feche o aplicativo e extraia o novo ZIP em outra pasta.

### Instalar com o Homebrew no macOS

> É necessário o Homebrew.

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

O fluxo de publicação para macOS exige assinatura Developer ID e notarização da Apple; a instalação normal não precisa de `--no-quarantine`. Versões antigas sem assinatura não passam a ser assinadas retroativamente.

Se o Homebrew disser que o aplicativo já existe (por exemplo, `já existe um aplicativo em '/Applications/Cockpit Tools.app'`), remova o aplicativo antigo e instale-o novamente:

```bash
rm -rf "/Applications/Cockpit Tools.app"
brew install --cask cockpit-tools
```

Ou force a sobrescrita do aplicativo existente:

```bash
brew install --cask --force cockpit-tools
```

<a name="platforms"></a>

## Contas e plataformas

Os nomes seguem a versão de desenvolvimento. Os nomes anteriores aparecem entre parênteses. Grok Build e Grok CLI têm entradas separadas.

| Categoria | Plataformas e ferramentas |
| --- | --- |
| Assistentes de programação | [Codex](#codex) · [Antigravity / Antigravity IDE / agy](#antigravity) · [Claude Code / Claude Desktop](#claude) · [GitHub Copilot](#copilot) |
| Editores e terminais | [Devin (Windsurf)](#devin) · [Grok Build (Cursor)](#grok-build) · [Grok CLI](#grok) · [Kiro](#kiro) · [Zed](#zed) · [ZCode](#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](#workbuddy-code-cn) · [Qoder](#qoder) · [Qoder CN](#qoder-cn) |
| Família Trae | [Trae](#trae) · [TraeWork](#trae) · [Trae CN](#trae) · [TraeWork CN](#trae) |
| Aplicativos | [Gemini Desktop](#gemini) (somente macOS) · [WorkBuddy](#workbuddy) · [WorkBuddy AI](#workbuddy-ai) (macOS e Windows) · [MiniMax Code](#minimax) |
| Contas vinculadas | [T3 Code](#t3code) · [Orca](#orca) · [Serviço de API do Codex](#api) |

<a name="codex"></a>

### Codex

- **Contas fixadas e fontes de imagens.** Selecione **Fixar** no menu de opções da conta para exibi-la no topo da lista. A ordem de roteamento da API permanece igual. Ao escolher contas para gerar imagens, filtre por etiqueta. Clique na etiqueta de uma conta para marcar ou desmarcar os resultados correspondentes em todas as páginas do filtro.
- **Exibição de Cotas**: Exibição clara do status das cotas de cinco horas e da semana
- **Reconhecimento de Plano**: Identifica automaticamente os tipos de plano da conta (Basic, Plus, Team, etc.)

[Contas do Codex ↗](screenshots.pt-br.md#codex-list)

<a name="codex-instances"></a>

#### Múltiplas instâncias do Codex

O Codex também suporta o uso de múltiplas instâncias em paralelo. Por exemplo, abra duas instâncias do Codex, vincule contas diferentes e execute projetos diferentes de forma independente.

- **Contas Isoladas**: Cada instância vincula uma conta diferente e é executada de forma independente.
- **Projetos Paralelos**: Execute várias tarefas/projetos simultaneamente.
- **Isolamento de Argumentos**: Diretório de instância e argumentos de inicialização personalizados.

[Instâncias do Codex ↗](screenshots.pt-br.md#codex-instances)

<a name="api"></a>

### Serviço de API do Codex

Abra o serviço de API na barra lateral e adicione contas ao grupo. Na visão geral, confira a URL base e o escopo de acesso. Gerencie as chaves dos clientes e consulte as solicitações nas estatísticas e nos registros. O serviço local usa o mecanismo Rust integrado.

Para gerar efeitos sonoros, sons ambientes ou música, use o [Sound no ChatGPT ou no Codex](https://help.openai.com/en/articles/20001764-generating-sound-in-chatgpt-and-codex) quando disponível. A OpenAI ainda não oferece o Sound pela API. O endpoint `/v1/audio/speech` converte texto em fala nos provedores compatíveis. Trocar a chave de API não ativa o Sound.

[Serviço de API do Codex ↗](screenshots.pt-br.md#codex-api-service)

<a name="antigravity"></a>

### Antigravity / Antigravity IDE / agy

- **Troca com Um Clique**: Altere instantaneamente a conta ativa no momento sem login/logout manual
- **Múltiplos Métodos de Importação**: OAuth, Token de Atualização (Refresh Token), Sincronização de Plugin
- **Tarefas de Ativação** Escolha contas, modelos e horários. Acompanhe o estado das tarefas e as execuções recentes.

A troca automática se aplica somente aos hosts Linux x64 selecionados e conectados no Antigravity. Ao acessar o Windows pelo VS Code Remote-SSH, entre na extensão Antigravity na janela remota. Execute `agy --app_data_dir=antigravity login --status` nesse terminal para verificar o perfil e confirme a conta exibida na extensão. Não compartilhe arquivos de credenciais ou códigos de acesso. Consulte as [instruções do Google para login via SSH](https://antigravity.google/docs/install/?tab=cli).

[Contas do Antigravity ↗](screenshots.pt-br.md#antigravity-list) · [Tarefas de ativação ↗](screenshots.pt-br.md#wakeup-detail)

O consumo das sessões agrupa os registros locais de tokens por modelo, conversa e espaço de trabalho. A previsão de cotas usa o histórico e as renovações conhecidas. Dias sem dados suficientes ficam como desconhecidos. As ativações agendadas enviam solicitações aos modelos e podem consumir cota ou exigir verificação.

[Consumo do Antigravity ↗](screenshots.pt-br.md#antigravity-usage) · [Previsão de cotas ↗](screenshots.pt-br.md#antigravity-forecast)

#### Múltiplas instâncias do Antigravity

Gerencie o aplicativo e a IDE separadamente e configure a pasta e os parâmetros de cada projeto. Versões antigas da IDE com login próprio em SQLite permitem contas distintas por instância. Desde a IDE 2.6, o login é compartilhado e as pastas separam apenas os projetos e as configurações locais. Na CLI oficial `agy` 1.5.22 ou posterior, você pode usar um login separado por conta.

[Instâncias do Antigravity ↗](screenshots.pt-br.md#antigravity-instances)

[↑ Voltar ao índice](#top)

<a name="claude"></a>

### Claude Code / Claude Desktop

Na página do Claude, escolha Claude Code ou Claude Desktop para gerenciar contas e provedores de modelos. As contas do aplicativo também mostram o estado da assinatura.

<a name="gemini"></a>

### Gemini Desktop

No macOS, adicione contas ao Gemini Desktop, consulte cotas e créditos de IA, alterne contas e abra o aplicativo. Importe e exporte as notas das contas em JSON.

<a name="workbuddy"></a>

### WorkBuddy

WorkBuddy e WorkBuddy AI têm listas de contas distintas. Selecione o cliente que você usa. WorkBuddy Code CN aparece como CodeBuddy CN nas versões anteriores.

<a name="workbuddy-ai"></a>

### WorkBuddy AI

No macOS e no Windows, entre pelo navegador, importe contas do aplicativo ou de JSON, confira o saldo de créditos e alterne contas no aplicativo.

<a name="minimax"></a>

### MiniMax Code

Na página do MiniMax Code, gerencie contas, confira as cotas e faça o check-in.

<a name="t3code"></a>

### T3 Code

Adicione ou remova contas dos provedores conectados, defina a conta padrão e confira a assinatura e o saldo de cota. Depois de iniciar o T3 Code, a cota da conta atual pode aparecer na caixa de mensagem.

<a name="orca"></a>

### Orca

Conecte contas de provedores ou o serviço local de API do Codex à instância padrão. Configure a área de trabalho e os parâmetros de execução, sincronize proxies, importe perfis locais do Orca Codex e Claude Code e confira o consumo de tokens.

<a name="copilot"></a>

### GitHub Copilot

- **Importação de Contas**: Importação de OAuth, Token/JSON
- **Visualização de Cotas**: Sugestões embutidas / Uso de mensagens de chat e tempo de redefinição
- **Reconhecimento de Planos**: Detecção automática dos planos Gratuito / Individual / Pro / Business / Enterprise
- **Operações em Lote**: Tags e ações em massa

#### GitHub Copilot Multi-Instâncias

Gerencie instâncias do VS Code Copilot com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: Cada instância usa seu próprio diretório de dados do usuário
- **Ciclo de Vida Rápido**: Iniciar/parar/forçar parada de instâncias
- **Controle de Janelas**: Abrir janelas de instâncias e fechar todas as instâncias

<a name="devin"></a>

### Devin (Windsurf)

- **Importação de Contas**: Importação via OAuth, Token/JSON e importação local
- **Visualização de Cotas**: Exibe o Plano, os créditos de prompts do usuário, os créditos de prompts de complementos e informações do ciclo
- **Operações em Lote**: Tags e ações em massa
- **Injeção de Troca de Conta**: Suporta a injeção e inicialização do Devin após a troca de conta

#### Devin Multi-Instâncias

Gerencie instâncias do Devin com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: Cada instância utiliza seu próprio diretório de dados do usuário
- **Ciclo de Vida Rápido**: Inicie/pare/force a parada de instâncias
- **Controle de Janelas**: Abra janelas de instâncias e feche todas as instâncias

<a name="kiro"></a>

### Kiro

- **Importação de Contas**: Importação via OAuth, Token/JSON e importação local
- **Visualização de Cotas**: Exibe o Plano, os créditos de solicitação do usuário, os créditos de solicitação de complementos e informações do ciclo
- **Operações em Lote**: Tags e ações em massa
- **Injeção de Troca de Conta**: Suporta a injeção e inicialização do Kiro após a troca de conta

#### Kiro Multi-Instância

Gerencie instâncias do Kiro com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: Cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: Inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: Abra janelas de instâncias e feche todas as instâncias.

<a name="grok-build"></a>

### Grok Build (Cursor)

- **Importação de Contas**: Importação via OAuth, Token/JSON e importação local
- **Visualização de Cotas**: Exibe o uso total, uso automático + Composer, uso da API, uso sob demanda e informações de ciclo
- **Operações em Lote**: Tags e ações em massa
- **Injeção de Troca de Conta**: Suporta a injeção e inicialização do Grok Build após a troca de conta

#### Grok Build Multi-Instância

Gerencie instâncias do Grok Build com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: Cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: Inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: Abra janelas de instâncias e feche todas as instâncias.

<a name="grok"></a>

### Grok CLI

Entre pelo navegador com OAuth da xAI ou configure uma chave de API. Consulte o plano e a cota, importe `~/.grok/auth.json` e gerencie instâncias em pastas separadas.

Se usar o Cursor, entre na versão unificada do Grok CLI e importe a conta local. O Cockpit distingue a sessão do Cursor de um login antigo da xAI no mesmo arquivo. Use a CLI oficial para renovar a sessão do Cursor e consultar a cota. O serviço de API do Codex requer login da xAI.

O Cockpit criptografa os dados da conta que armazena. O arquivo `auth.json` da CLI oficial e o JSON completo exportado pela página de contas **contêm credenciais em texto simples**. Você pode importar o JSON novamente. Guarde os arquivos em local seguro e evite anexá-los a relatos de problemas.

<a name="codebuddy"></a>

### CodeBuddy

- **Importação de Contas**: Importação via OAuth e Token/JSON
- **Visualização de Cotas**: Consulta de cotas, detalhes do ciclo e exibição de créditos extras
- **Operações em Lote**: Tags e ações em massa
- **Injeção de Troca de Conta**: Suporta a injeção e inicialização do CodeBuddy após a troca de conta

#### CodeBuddy Multi-Instância

Gerencie instâncias do CodeBuddy com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: Cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: Inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: Abra janelas de instâncias e feche todas as instâncias.

<a name="workbuddy-code-cn"></a>

### WorkBuddy Code CN (CodeBuddy CN)

- **Importação de Conta**: suporta importação de OAuth, Token/JSON e cliente local
- **Visualização de Cota**: exibe o plano e o status de uso, com um atalho para abrir informações detalhadas de cota na página oficial
- **Operações em Lote**: suporta tags e ações em massa
- **Injeção de Troca de Conta**: suporta a gravação do estado de autenticação local de volta e a inicialização do WorkBuddy Code CN após a troca de conta

#### WorkBuddy Code CN Multi-Instância

Gerencie instâncias do WorkBuddy Code CN com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: abra janelas de instâncias e feche todas as instâncias.

<a name="qoder"></a>

### Qoder

- **Importação de Contas**: suporta importação local e importação JSON
- **Visualização de Cotas**: mostra o uso de créditos, créditos restantes e valores brutos do plano
- **Operações em Lote**: suporta tags, filtros, exportação e exclusão/atualização em lote
- **Injeção de Troca de Conta**: suporta a injeção e inicialização do Qoder após a troca de conta

#### Qoder Multi-Instância

Gerencie instâncias do Qoder com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: abra janelas de instâncias e feche todas as instâncias.

<a name="qoder-cn"></a>

### Qoder CN

Qoder e Qoder CN têm listas de contas separadas. Adicione a conta na página correspondente.

<a name="trae"></a>

### Trae / TraeWork / Trae CN / TraeWork CN

- **Importação de Contas**: suporta importação local e importação JSON
- **Visualização de Cotas**: mostra os valores brutos do plano, USD gasto/orçamento total e tempo de reinicialização
- **Operações em Lote**: suporta tags, filtros, exportação e exclusão/atualização em lote
- **Injeção de Troca de Conta**: suporta a gravação do estado de autenticação local e a inicialização do Trae após a troca de conta

#### Trae Multi-Instância

Gerencie instâncias do Trae com perfis isolados e controles de ciclo de vida.

- **Perfis Isolados**: cada instância utiliza seu próprio diretório de dados do usuário.
- **Ciclo de Vida Rápido**: inicie, pare e force a parada de instâncias.
- **Controle de Janelas**: abra janelas de instâncias e feche todas as instâncias.

<a name="zed"></a>

### Zed

- **Importação de Conta**: Suporta login OAuth oficial, importação JSON e importação do estado atual de login local.
- **Visualização de Uso**: Exibe o status da assinatura, permite editar previsões, gastos com tokens, limite de gastos e o fim do período de faturamento.
- **Operações em Lote**: Suporta tags, filtros, exportação e exclusão/atualização em lote.
- **Injeção de Switch**: Aplica a conta selecionada de volta ao cliente Zed oficial usando as regras de persistência local reais do cliente e reinicia o cliente quando necessário.

<a name="zcode"></a>

### ZCode

Feche o ZCode para entrar com Z.ai ou BigModel. Importe o login local, confira a assinatura e as cotas por modelo e vincule contas a instâncias com diretórios separados.

[↑ Voltar ao índice](#top)

<a name="tools"></a>

## Ferramentas

Encontre as ferramentas por tarefa ou plataforma. No gerenciamento de proxies, expanda as assinaturas, atribua nós ou defina um proxy padrão. Após instalar o mecanismo de proxy, verifique a conexão de cada nó.

[Ferramentas ↗](screenshots.pt-br.md#toolbox) · [Gerenciamento de proxies ↗](screenshots.pt-br.md#proxy-management)

<a name="settings"></a>

## Configurações

- **Configurações Personalizadas**: Troca de tema, configurações de idioma, intervalo de atualização automática
- **Controles da Plataforma**: Configurações centralizadas de caminho de inicialização e alerta de cota do WorkBuddy Code CN/Qoder/Trae/Zed

[Layout e temas ↗](screenshots.pt-br.md#settings-page)

<details>
<summary>Idiomas da interface</summary>

🇺🇸 English · 🇨🇳 简体中文 · 繁體中文 · 🇯🇵 日本語 · 🇩🇪 Deutsch · 🇪🇸 Español · 🇫🇷 Français · 🇮🇹 Italiano · 🇰🇷 한국어 · 🇧🇷 Português · 🇷🇺 Русский · 🇹🇷 Türkçe · 🇵🇱 Polski · 🇨🇿 Čeština · 🇸🇦 العربية · 🇻🇳 Tiếng Việt · 🇮🇩 Bahasa Indonesia

</details>

### Configurações gerais e aparência

- **Idioma e tema** Escolha o idioma da interface. Acompanhe o tema do sistema ou use o modo escuro à noite.
- **Fechar a janela** Minimize para a bandeja para manter o aplicativo em execução ou escolha perguntar sempre.
- **Dados e caminhos** Mantenha a pasta padrão das contas e configurações. Consulte o local para fazer backup ou investigar problemas. Deixe os caminhos em branco para detectar os aplicativos automaticamente. Informe o executável em instalações personalizadas ou se a detecção falhar.
- **Integração com OpenCode** Ative a reinicialização automática para sincronizar o login do OpenCode ao trocar de conta no Codex.

### Atualização automática das cotas

Defina intervalos por plataforma para Antigravity, Codex, GitHub Copilot, Devin, Kiro, Grok Build, Grok CLI, CodeBuddy, WorkBuddy Code CN, Qoder, a família Trae e Zed. O Cockpit também renova os tokens OAuth da xAI para contas do Grok CLI.

Comece com **5 a 10 minutos**. Para trocas frequentes, experimente **2 minutos**. Intervalos menores geram mais solicitações. Algumas tarefas de ativação após a renovação da cota exigem um intervalo mínimo indicado na interface.

### Serviços de rede

Os plugins locais se conectam a `127.0.0.1` por WebSocket. Desative o serviço se não usar plugins. A porta preferencial é `19528` por padrão. Depois de alterá-la, salve e reinicie o aplicativo. Se ela estiver ocupada, confira a porta em uso no campo somente leitura.

### Configurações sugeridas

1. **Uso diário** Atualize a cada 10 minutos, mantenha os caminhos padrão e desligue o WebSocket se não usar plugins.
2. **Trocas frequentes** Atualize a cada 2 a 5 minutos e ative a integração com plugins ou OpenCode conforme necessário.
3. **Computador compartilhado** Desative serviços ociosos, mantenha a pasta de dados privada e remova periodicamente as contas sem uso.

<a name="privacy"></a>

## Dados e privacidade

Os relatórios da web ficam restritos ao dispositivo por padrão. É possível permitir acesso pela rede local nas configurações de rede. O serviço de API tem escopo de acesso e chaves próprios. Em um ambiente SSH, as operações de conta usam o servidor selecionado.

- **Esta é uma ferramenta para desktop local**: ela não requer uma conta de nuvem separada para este projeto e não depende do armazenamento em nuvem hospedado pelo projeto.
- **Os dados são armazenados principalmente em sua máquina**:
  - `~/.cockpit_tools`: contas de todas as plataformas, configurações compartilhadas, registros, cópias de segurança e configurações de instâncias; o ambiente de desenvolvimento usa `~/.cockpit_tools_dev`, e `COCKPIT_TOOLS_DATA_DIR` permite definir um diretório personalizado
  - Instalações existentes recebem automaticamente, em segundo plano, uma entrada com o novo nome por meio de um link simbólico no Unix ou uma junção de diretórios no Windows para `~/.antigravity_cockpit` / `~/.antigravity_cockpit_dev`. Não é necessária migração manual. O diretório físico antigo e os caminhos das instâncias existentes são preservados, e ambas as entradas acessam os mesmos dados. A sessão atual mantém o caminho original; as próximas inicializações usam a nova entrada. Se a criação do link falhar, o diretório antigo continua em uso. Se os dois nomes corresponderem a diretórios independentes, o antigo permanece em uso, sem mesclar ou sobrescrever dados automaticamente
  - As instâncias gerenciadas ficam, por padrão, em `instances/<plataforma>` no diretório compartilhado. No Windows, algumas plataformas usam `%APPDATA%\.cockpit_tools\instances\<plataforma>`, com a mesma compatibilidade automática para diretórios antigos. Diretórios personalizados permanecem inalterados
  - `~/.codex`: Arquivo `auth.json` de login atual do Codex
  - Dados do aplicativo no sistema em `com.jlcodes.cockpit-tools`: estado do WebView do aplicativo e dados relacionados; os diretórios históricos `com.antigravity.cockpit-tools` são usados apenas para importar dados antigos
- **O WebSocket é somente local por padrão**: vincula-se a `127.0.0.1`, porta padrão `19528`; você pode desativá-lo ou alterar a porta em Configurações.
- **Quando ocorre acesso à rede**: login OAuth, atualização de token, obtenção de cota, verificações de atualização e outras solicitações oficiais da API.
- **Solicitações de permissão de privacidade do macOS**: após iniciar o Codex/agente a partir do Cockpit Tools, se um comando do shell executado pelo agente acessar pastas protegidas, como Área de Trabalho, Documentos, Downloads ou Fotos, o macOS poderá exibir a solicitação como "O Cockpit Tools gostaria de acessar...". Isso ocorre porque esses comandos são processos filhos iniciados pelo Cockpit Tools, portanto, o macOS atribui a solicitação ao aplicativo host; isso não significa, por si só, que o processo principal do Cockpit Tools esteja ativamente verificando essas pastas. Conceda acesso somente se você confiar na tarefa atual do agente e nos comandos que ela executará. Em caso de dúvida, negue a solicitação ou execute o projeto a partir de um diretório de trabalho normal primeiro.
- **Dicas práticas de segurança**:
  1. Se você não precisa da integração de plugins, desative o WebSocket.
  2. Não compartilhe seu diretório de usuários completo diretamente; oculte os arquivos de token antes de fazer backup/compartilhar.
  3. Em computadores compartilhados/públicos, remova as contas e feche o aplicativo após o uso.

[↑ Voltar ao índice](#top)

<a name="troubleshooting"></a>

## Solução de problemas

### O macOS exibe a mensagem "O app está danificado e não pode ser aberto"?

O novo fluxo de publicação para macOS verifica a assinatura Developer ID, a notarização da Apple e os comprovantes anexados ao aplicativo, ao pacote de atualização e à imagem DMG final. Na primeira abertura, ainda pode aparecer a confirmação normal de que o aplicativo foi baixado da Internet.

Se o aviso persistir, baixe uma versão explicitamente identificada como assinada e notarizada nas [versões oficiais](https://github.com/jlcodes99/cockpit-tools/releases), confira o arquivo `SHA256SUMS.txt` e reinstale. Pacotes antigos sem assinatura, compilações locais de desenvolvimento e aplicativos modificados ainda podem ser bloqueados. Não presuma que um aviso de segurança seja um falso positivo; a instalação normal não exige desativar o Gatekeeper nem remover atributos de quarentena. Ao relatar um problema persistente, informe a versão, a arquitetura do processador e a mensagem completa.

<a name="cli"></a>

## CLI, MCP e habilidades

No macOS e no Windows, instale a ferramenta de linha de comando em Configurações → Sobre e abra um novo terminal. O comando abaixo consulta a cota em cache. Acrescente `--refresh` para consultar o serviço usando a sessão salva.

```bash
cockpit-cli quota --json
cockpit-cli quota codex --refresh --json
```

[CLI, MCP e habilidades (English)](guide.en.md#cli)

<a name="development"></a>

## Desenvolvimento e compilação

### Pré-requisitos

- Node.js `^20.19.0 || >=22.12.0`
- npm v9+
- Rust (Tauri runtime)

### Instalar Dependências

```bash
npm install
```

### Modo Desenvolvimento

```bash
npm run tauri:dev
```

### Compilação

```bash
npm run tauri build
```

[↑ Voltar ao índice](#top) · [Página inicial](../README.pt-br.md) · [Capturas de tela e demonstrações](screenshots.pt-br.md)
