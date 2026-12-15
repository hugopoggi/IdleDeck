# IdleDeck

Workspace desktop leve em **Rust + Tauri v2** para rodar múltiplas contas de jogos de navegador (*idle games*, MMOs web e dashboards) simultaneamente no Windows, com sessões isoladas, monitoramento passivo de eventos e integração nativa com o sistema.

<!-- Adicione capturas de tela em docs/ e descomente abaixo:
![IdleDeck](docs/screenshot.png)
-->

## Principais Recursos

- **Sessões 100% isoladas por aba:** cada aba possui diretório de dados próprio no WebView2, permitindo múltiplas contas logadas no mesmo domínio sem conflito de cookies.
- **Execução contínua em segundo plano:** flags otimizadas do WebView2 para desativar *background timer throttling* e manter abas ocultas ou minimizadas rodando sem congelar.
- **Modo Dividir + Zoom independente:** visualize duas contas lado a lado com controle de zoom salvo por aba (`50%` a `150%`).
- **Monitoramento passivo & Mini-HUD:**
  - Leitura de seletores CSS numéricos exibidos ao vivo no título da aba;
  - Alertas por limite mínimo, palavras-chave na tela, desconexão ou tela congelada;
  - Auto-reload opcional em caso de desconexão, congelamento ou intervalo agendado em horas;
  - Ferramenta embutida de leitura de seletores (`leitura_tela.txt`) sem depender do DevTools.
- **Notificações locais e remotas:**
  - Gaveta lateral de histórico de alertas;
  - Sininho individual e destaque visual por aba;
  - Piscar na barra de tarefas + badge de notificação no ícone do Windows;
  - Integração nativa com **Discord Webhook** e **Telegram Bot**.
- **Integração nativa com Windows:**
  - Minimização para a bandeja do sistema (*System Tray*) com menu rápido;
  - Alternância para a 2ª Área de Trabalho Virtual via COM (`IVirtualDesktopManager`);
  - Modo Tela Preta, desligamento imediato do monitor (`WM_SYSCOMMAND`) e bloqueio de suspensão (`SetThreadExecutionState`).

## Arquitetura

```text
idledeck-tauri/
├── config.example.json       # Modelo de configuração
├── src/
│   ├── index.html            # Estrutura da interface
│   ├── styles.css            # Tema escuro e layout
│   └── app.js                # Lógica de UI e IPC com o Tauri
└── src-tauri/
    └── src/
        ├── lib.rs            # Estado global, comandos Tauri e layout dos WebViews
        ├── config.rs         # Estruturas, persistência e leitura do config.json
        ├── monitor.rs        # Scripts injetados de monitoramento e diagnóstico
        ├── tray.rs           # Bandeja do sistema e badge na barra de tarefas
        └── win_desktop.rs    # APIs Win32 (Virtual Desktop, energia e monitor)
```

## Requisitos

- **Windows 10 / 11 (64-bit)** com WebView2 Runtime
- **Node.js** 18+
- **Rust** (toolchain `stable`)

## Como Rodar

1. Copie o arquivo de exemplo de configuração:
   ```bash
   cp config.example.json config.json
   ```
2. Instale as dependências e inicie em modo de desenvolvimento:
   ```bash
   npm install
   npm run dev
   ```
3. Para gerar o executável portátil e os instaladores (`.exe` / `.msi`):
   ```bash
   npm run build
   ```
   Os arquivos gerados ficam em `src-tauri/target/release/`.

## Versionamento e Releases

Este projeto usa **Versionamento Semântico (`MAJOR.MINOR.PATCH`)** sincronizado entre `package.json`, `src-tauri/tauri.conf.json` e `src-tauri/Cargo.toml`, além do registro de mudanças em [CHANGELOG.md](CHANGELOG.md).

Para atualizar a versão:
```bash
npm run bump -- patch --tag   # ou minor / major / X.Y.Z
git push origin main --follow-tags
```

Ao enviar uma tag `v*` (ex.: `v1.0.1`), o workflow [.github/workflows/release.yml](.github/workflows/release.yml) compila o instalador do Windows via GitHub Actions e publica automaticamente uma nova **GitHub Release**.

## Licença

Distribuído sob a licença MIT. Veja [LICENSE](LICENSE) para mais detalhes.
