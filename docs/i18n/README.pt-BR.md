<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/ripcord-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="../../assets/ripcord-logo-light.png">
  <img alt="Ripcord" src="../../assets/ripcord-logo-light.png" width="300">
</picture>

# Ripcord

**Puxe o cordão da automação desktop. Controle de desktop open source em Rust nativo para Linux, macOS e Windows.**
**Qualquer modelo. Um único binário de ~10-14 MB. Pausa física imediata e confirmação local.**

> **Ripcord** é um fork independente e rebatizado do [DeskDive](https://github.com/lymvista/DeskDive) de [lymvista](https://github.com/lymvista), mantido por [heliab125](https://github.com/heliab125). O design original, o trabalho de protocolo e os créditos pertencem aos autores do DeskDive; veja [NOTICE](../../NOTICE). Licenciado sob MIT OR Apache-2.0.

<sub>Atualizando da v0.3? Leia o <a href="https://github.com/lymvista/DeskDive/discussions">guia de atualização e arquitetura v0.4.0 em Discussions (upstream)</a>.</sub>

<p>
  <a href="../../README.md">English</a> |
  <a href="../../README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.ko.md">한국어</a> |
  <a href="README.es.md">Español</a> |
  Português |
  <a href="README.ru.md">Русский</a>
</p>

<p>
  <a href="https://github.com/heliab125/Ripcord/releases/tag/v0.4.1-ripcord.1"><img alt="Release v0.4.1-ripcord.1" src="https://img.shields.io/badge/release-v0.4.1-ripcord.1-D94E28?style=flat-square"></a>
  <a href="../../LICENSE-MIT"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-111214?style=flat-square"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20|%20macOS%20|%20Windows-555555?style=flat-square">
  <a href="../../skills/ripcord/SKILL.md"><img alt="Works with Claude Code, Codex, OpenCode, Cursor" src="https://img.shields.io/badge/works%20with-Claude%20Code%20|%20Codex%20|%20OpenCode%20|%20Cursor-111214?style=flat-square"></a>
</p>

<img alt="Ripcord operando Google Chrome e Excalidraw ao vivo" src="../../assets/ripcord-demo.gif" width="880">

<sub>Captura real em X11 (Google Chrome + Excalidraw): HUD excluído dos quadros, trava `Confirm action?` em ações arriscadas, `Stop` em `10.74 ms` e `Cancel` em `15.89 ms`.</sub>

</div>

O Ripcord entrega observação rápida de tela, controle de ponteiro/teclado e overlays transparentes para qualquer modelo de IA (ou seu coding agent atual), sem Electron nem exigência de CUDA. Mova o mouse ou aperte uma tecla para pausar imediatamente, e bloqueie cliques arriscados em um botão local `Confirm` que ferramentas externas não conseguem contornar.

---

## Instalação

### Instalar e conectar pelo seu coding agent

Cole no Claude Code, Codex, OpenCode ou Cursor (ou use `npx skills add heliab125/Ripcord`):

```text
Read https://raw.githubusercontent.com/heliab125/Ripcord/main/skills/ripcord/SKILL.md and set up Ripcord for me. Install the binary, run `ripcord doctor --json`, and register it with `ripcord connect <claude-code|codex|opencode|cursor>` without changing existing providers or environment variables.
```

### Instalação direta

```sh
# Linux ou macOS (builds Linux já incluem Wayland)
curl -fsSL https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.sh | sh

# Pelo código-fonte (Rust 1.89+; adicione --features wayland no Linux)
cargo install --locked --git https://github.com/heliab125/Ripcord
```

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.ps1 | iex
```

Os binários pré-compilados oficiais e o `SHA256SUMS` são publicados apenas no [GitHub Releases](https://github.com/heliab125/Ripcord/releases) e indexados em [heliab125.github.io/Ripcord](https://heliab125.github.io/Ripcord/). Sites de download de terceiros e pacotes mantidos pela comunidade não têm vínculo com o projeto e podem apontar para versões antigas; verifique os downloads contra o `SHA256SUMS` da release antes de executá-los.

<details>
<summary>Downloads diretos v0.4.1 e notas do primeiro uso</summary>

| Plataforma | Arquivo (`SHA256SUMS` ao lado) | Target triple |
| --- | --- | --- |
| Windows x64 | [`ripcord-x86_64-pc-windows-gnu.zip`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/ripcord-x86_64-pc-windows-gnu.zip) | `x86_64-pc-windows-gnu` |
| macOS Apple Silicon | `ripcord-aarch64-apple-darwin.tar.gz` | `aarch64-apple-darwin` |
| macOS Intel | `ripcord-x86_64-apple-darwin.tar.gz` | `x86_64-apple-darwin` |
| Linux x86_64 | `ripcord-x86_64-unknown-linux-gnu.tar.gz` | `x86_64-unknown-linux-gnu` |
| Linux ARM64 | `ripcord-aarch64-unknown-linux-gnu.tar.gz` | `aarch64-unknown-linux-gnu` |

> **Nota deste fork:** o release `v0.4.1-ripcord.1` publica o binário Windows x64 autocontido (build GNU); em Linux/macOS use `scripts/install.sh` ou `cargo install --locked --git https://github.com/heliab125/Ripcord` (compila do código-fonte).


- **Windows**: Ainda sem assinatura Authenticode; valide [`SHA256SUMS`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/SHA256SUMS) e clique em **Mais informações -> Executar assim mesmo** se o SmartScreen aparecer.
- **macOS**: Remova a quarentena (`xattr -d com.apple.quarantine "$(command -v ripcord)"`) e libere Gravação de Tela e Acessibilidade. Veja [docs/macos.md](../macos.md).
- **Linux X11 / Wayland**: Inclui `--features wayland` com base `GLIBC 2.39` (Ubuntu 24.04). No KDE Plasma execute `ripcord register` uma vez. Veja [docs/wayland.md](../wayland.md).

</details>

---

## Escolha como usar

| Cenário | Comando inicial | O que entrega |
| --- | --- | --- |
| **Assistente independente** | `ripcord ui`<br>`ripcord run --text-only` | Assistente inicial de 3 passos, 7 idiomas de interface (inclui russo), console de terminal em 4 telas (`Live`, `Models`, `Activity`, `System`), gravação local opcional e sessões por voz ou texto. |
| **Ferramentas para agentes (MCP)** | `ripcord connect claude-code`<br><sub>Também: `codex`, `opencode`, `cursor`</sub> | Registra `ripcord mcp` sem tocar em outros provedores (6 ferramentas: `desktop_observe`, `desktop_act`, `overlay_annotate`, `session_status`, `session_resume`, `session_stop`). |
| **CLI para scripts e ACP local** | `ripcord doctor --json`<br>`ripcord uplink list` | 19 comandos com `--json` (inclui `record`) e uplinks ACP locais para `qwen`, `gemini`, `claude-agent-acp`, `codex-acp` e `qodercli`. |

Veja [docs/cli-and-tui.md](../cli-and-tui.md) e [docs/configuration.md](../configuration.md).

---

## Arquitetura

![Arquitetura em quatro camadas do Ripcord v0.4](../../assets/ripcord-how-it-works.png)

Quatro camadas diretas: pontos de entrada (`ui`, `cli`, `mcp`, `uplink`, HUD nativo), daemon residente com trava de segurança local, roteador de inferência com 5 papéis (`Speech`, `Brain`, `Decide`, `Motor`, `Verify`, apenas `Brain` obrigatório) e 4 backends unificados (`X11`, `Wayland`, `macOS`, `Windows`). Detalhes em [docs/architecture.md](../architecture.md) e na [nota de arquitetura v0.4.0](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/pt-br/).

---

## Segurança e privacidade

- **Retomada física imediata**: Mover o mouse ou pressionar uma tecla pausa a automação na hora e solta entradas presas.
- **Parada instantânea**: Duplo `Escape` ou botão `Stop` no HUD.
- **Trava local `Confirm`**: Ações arriscadas aguardam clique físico local; MCP não consegue aprovar. Em backends Wayland sem verificação de origem física, os cards retornam `Unavailable`.
- **Exclusão do HUD**: O próprio overlay não aparece nas capturas.

---

## Ripcord vs OpenAI Skydive

![Ripcord v0.4 comparado ao OpenAI Skydive](../../assets/ripcord-benchmarks.png)

| Dimensão | Ripcord | OpenAI Skydive |
| --- | --- | --- |
| **Licença** | `MIT OR Apache-2.0` | Proprietária |
| **Modelos** | Qualquer modelo em 5 papéis trocáveis | Somente modelos OpenAI |
| **Plataformas** | Linux (X11 e Wayland), macOS, Windows | App do ChatGPT para macOS e Windows (sem Linux) |
| **Distribuição e custo** | Binário único ~10–14 MB; $0 local ou suas chaves | ChatGPT Pro (`$100–$500/mês`) ou Business Premium (`$125/mês`); promo de 1 h/sem no Plus e Business Standard até 2 de janeiro de 2027 |
| **Interfaces** | TUI (7 idiomas), CLI de 19 comandos (`--json`), MCP, ACP local | UI desktop de consumo |

*Comparação atualizada em 20 de dezembro de 2026.*

---

## Verificado em 4 ambientes de desktop

| Ambiente | Tamanho | Medição principal | Limite atual |
| --- | --- | --- | --- |
| **Linux X11** | `13.8 MiB` | `5.74 ms` captura 1080p, `10.74 ms` Stop, `24.83 ms` Dexter | Workers GPU opcionais (apenas CUDA) |
| **Linux Wayland** | `13.8 MiB` | KWin `ScreenShot2` `21.24 ms`, Sway escala `1.0 <-> 1.5` | Cards Confirm/ACP recusados sem prova de origem física |
| **macOS Apple Silicon** | `10.2 MiB` | `5.57–10.63 ms p50` liberação de controle no Apple M4 | Remover quarentena e liberar permissões do sistema |
| **Windows 10/11** | `11.4 MiB` | HUD em camadas, recuperação da bandeja, início TUI em `~872 ms` | Multim monitor com DPI misto simultâneo pendente |

Metodologia completa e limites conhecidos em [docs/benchmarks.md](../benchmarks.md).

---

## Documentação e comunidade

- **Guias**: [Arquitetura](../architecture.md) · [Configuração (`v1` e migração `v0.3`)](../configuration.md) · [CLI, TUI e ACP](../cli-and-tui.md) · [Benchmarks e limites](../benchmarks.md) · [macOS](../macos.md) · [Wayland e X11](../wayland.md)
- **Web e índice IA**: [Website](https://heliab125.github.io/Ripcord/) · [Nota v0.4.0 (7 idiomas)](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/pt-br/) · [`llms.txt`](https://heliab125.github.io/Ripcord/llms.txt) · [`SKILL.md`](../../skills/ripcord/SKILL.md)
- **Comunidade**: [Discussions](https://github.com/heliab125/Ripcord/discussions) · [CONTRIBUTING.md](../../CONTRIBUTING.md) · [GOVERNANCE.md](../../GOVERNANCE.md) · [CODE_OF_CONDUCT.md](../../CODE_OF_CONDUCT.md) · [SECURITY.md](../../SECURITY.md) · [Política de assinatura de código](../../SECURITY.md#code-signing-policy) · [NOTICE](../../NOTICE) · [`MIT`](../../LICENSE-MIT) OR [`Apache-2.0`](../../LICENSE-APACHE)
