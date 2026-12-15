# Changelog

Todas as mudanças notáveis deste projeto serão documentadas neste arquivo.

O formato é baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/),
e este projeto adere ao [Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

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
