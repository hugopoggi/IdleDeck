# Changelog

Todas as mudanças notáveis deste projeto serão documentadas neste arquivo.

O formato é baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/),
e este projeto adere ao [Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

## [1.6.0] - 2026-12-26

### Adicionado
- **Seletor Visual ("Apontar e Clicar")** para capturar seletores CSS diretamente na tela do jogo (disponível em **Configurações → Escolher na tela** e no menu de botão direito da aba **Escolher contador**), com destaque visual, preview ao vivo do valor numérico e salvamento automático no `config.json`.

## [1.5.0] - 2026-12-26

### Adicionado
- Cofre seguro de login por aba usando o **Cofre de Credenciais do Windows** (`CredWriteW` / `CredReadW` / `CredDeleteW`) — nenhuma senha é gravada no `config.json` nem enviada de volta para a UI.
- Preenchimento em 1 clique (botão 🔑 na barra ou menu de ações da aba) e atalho **`Ctrl+L`**, com trava estrita de domínio/porta/esquema (anti-phishing) e sem envio automático (anti-loop).

## [1.4.0] - 2026-12-26

### Adicionado
- Auto-Updater nativo assinado (`tauri-plugin-updater` com Ed25519) conectado às Releases do GitHub (`latest.json`).
- Checagem silenciosa de atualização na inicialização, botão compacto **Atualizar vX.Y.Z** na barra superior com progresso de download e botão **Verificar atualizações** em Configurações.

## [1.3.1] - 2026-12-26

### Corrigido
- Desabilitado o interceptador nativo de drag-and-drop do Tauri nas abas de jogo (`disable_drag_drop_handler`) e na janela principal (`dragDropEnabled: false`) para restaurar o arrastar e soltar HTML5 no Windows (ex.: arrastar Pokémon/itens dentro do jogo e reordenar abas).

## [1.3.0] - 2026-12-24

### Adicionado
- Preenchimento automático e salvamento nativo de senhas do WebView2 (`ICoreWebView2Settings4` com criptografia DPAPI por sessão isolada).
- Interceptação de links externos/popups (`on_new_window`) com barra superior contendo a URL capturada, botão **Copiar URL** e botão **Abrir no navegador** (restrito a `http://`/`https://`).
- Persistência automática de abas no `config.json` ao criar, fechar ou reabrir abas.

### Corrigido
- Trocado `GetKeyState` por `GetAsyncKeyState` no hook de atalhos nativos para detectar `Ctrl`/`Shift`/`Alt` corretamente quando o foco está dentro dos processos WebView2 das abas.

## [1.2.1] - 2026-12-15

### Corrigido
- Atalhos de teclado agora são capturados nativamente via `AcceleratorKeyPressed` do WebView2 tanto na barra superior quanto dentro de todas as abas de jogo (incluindo iframes e layouts US/ABNT2), evitando que o foco ou aceleradores padrão do navegador bloqueiem os comandos.

## [1.2.0] - 2026-12-15

### Adicionado
- Atalhos de teclado completos (`Ctrl+1..9`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Ctrl+R`, `Ctrl+M`, `Ctrl+\`, `Ctrl++`/`-`/`0`, `Ctrl+T`, `Ctrl+Shift+T`, `Ctrl+,`).
- Barra de ações rápidas por aba (botão direito), renomeação inline (duplo clique) e reordenação por arrastar e soltar (drag & drop).
- Seleção direta da 2ª aba no Modo Dividir via `Alt+Clique` ou menu de ações da aba.
- Botão e atalho (`Ctrl+Shift+T`) para reabrir abas fechadas recentemente.
- Modo Compacto (`36px` de cabeçalho) com persistência em `config.json`.
- Toasts de feedback na barra superior e campos de Discord Webhook / Telegram Token mascarados com alternância de visibilidade.
- Campo editável de intervalo de checagem (em segundos) e cards recolhíveis no painel de Configurações.

### Melhorado
- Cores dinâmicas de alerta no Mini-HUD numérico (`.tab-metric`) quando próximo ou abaixo do limite configurado.
- Gaveta de notificações interativa: clique no alerta para ir até a aba e contador de alertas não lidos no sininho.

## [1.1.0] - 2026-12-15

### Adicionado
- Esquema de versionamento sincronizado (`scripts/bump-version.mjs`) entre `package.json`, `src-tauri/tauri.conf.json` e `src-tauri/Cargo.toml`.
- Workflows do GitHub Actions para CI (`ci.yml`) e Release automático via tags `v*` (`release.yml`).
- Exibição da versão atual do aplicativo no cabeçalho do painel de Configurações.
- Testes unitários iniciais em `src-tauri/src/config.rs`.

### Melhorado
- Fallback automático para `app_config_dir()` ao salvar `config.json` e `leitura_tela.txt` quando instalado em pastas protegidas (ex.: `Program Files`).
- Preservação do `checkIntervalMs` customizado por aba ao salvar configurações pela interface.
- Padronização de formatação do código Rust com `cargo fmt`.

## [1.0.0] - 2026-12-14

### Adicionado
- Workspace multi-abas em Rust + Tauri v2 com sessões WebView2 isoladas por aba.
- Flags anti-hibernação no WebView2 para manter abas ativas em segundo plano.
- Modo Dividir (2 abas lado a lado) e zoom independente por aba (`50%` a `150%`).
- Monitoramento passivo de seletores CSS numéricos, palavras-chave, desconexão e congelamento de tela.
- Ferramenta de leitura de tela (`leitura_tela.txt`) e auto-reload configurável.
- Gaveta de notificações, som de alerta, badge/piscar na barra de tarefas, Discord Webhook e Telegram Bot.
- Integração nativa com Windows: System Tray, 2ª Área de Trabalho Virtual (`IVirtualDesktopManager`), Tela Preta, desligamento de monitor e bloqueio de suspensão.
