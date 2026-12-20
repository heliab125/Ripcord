<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/ripcord-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/ripcord-logo-light.png">
  <img alt="Ripcord" src="assets/ripcord-logo-light.png" width="300">
</picture>

# Ripcord

**Pull the cord on desktop automation. Native Rust open-source desktop control for Linux, macOS, and Windows.**
**Any model. One ~10-14 MB binary. Instant physical takeover and local confirmation.**

> **Ripcord** is an independent, rebranded fork of [DeskDive](https://github.com/lymvista/DeskDive) by [lymvista](https://github.com/lymvista), maintained by [heliab125](https://github.com/heliab125). Original design, protocol work and credits belong to the DeskDive authors; see [NOTICE](NOTICE). Licensed under MIT OR Apache-2.0.

<sub>Upgrading from v0.3? Read the <a href="https://github.com/lymvista/DeskDive/discussions">v0.4.0 upgrade and architecture guide in the upstream Discussions</a>.</sub>

<p>
  English |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="docs/i18n/README.ja.md">日本語</a> |
  <a href="docs/i18n/README.ko.md">한국어</a> |
  <a href="docs/i18n/README.es.md">Español</a> |
  <a href="docs/i18n/README.pt-BR.md">Português</a> |
  <a href="docs/i18n/README.ru.md">Русский</a>
</p>

<p>
  <a href="https://github.com/heliab125/Ripcord/releases/tag/v0.4.1-ripcord.1"><img alt="Release v0.4.1-ripcord.1" src="https://img.shields.io/badge/release-v0.4.1-ripcord.1-D94E28?style=flat-square"></a>
  <a href="LICENSE-MIT"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-111214?style=flat-square"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20|%20macOS%20|%20Windows-555555?style=flat-square">
  <a href="skills/ripcord/SKILL.md"><img alt="Works with Claude Code, Codex, OpenCode, Cursor" src="https://img.shields.io/badge/works%20with-Claude%20Code%20|%20Codex%20|%20OpenCode%20|%20Cursor-111214?style=flat-square"></a>
</p>

<img alt="Ripcord driving Google Chrome and Excalidraw with click-through HUD exclusion, destructive review gate, and instant stop" src="assets/ripcord-demo.gif" width="880">

<sub>Captura de demonstração herdada da base upstream DeskDive v0.4.1 (mesmo motor): X11 ao vivo com Google Chrome + Excalidraw, HUD excluído dos quadros, trava `Confirm action?`, `10.74 ms` Stop e `15.89 ms` Cancel. Novas capturas do Ripcord serão adicionadas depois.</sub>

</div>

Ripcord gives any AI model (or existing coding agent) low-latency screen observation, pointer/keyboard control, and click-through overlays with no Electron shell and no CUDA requirement. Physical mouse or keyboard input pauses execution immediately, and risky actions wait for a local `Confirm` click that external MCP clients cannot approve or bypass.

---

## Install

### Set up with your coding agent

Paste this into Claude Code, Codex, OpenCode, or Cursor (or add the skill directly with `npx skills add heliab125/Ripcord`):

```text
Read https://raw.githubusercontent.com/heliab125/Ripcord/main/skills/ripcord/SKILL.md and set up Ripcord for me. Install the binary, run `ripcord doctor --json`, and register it with `ripcord connect <claude-code|codex|opencode|cursor>` without changing existing providers or environment variables.
```

### Install directly

```sh
# Linux or macOS (Linux release archives include Wayland support)
curl -fsSL https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.sh | sh

# From source (Rust 1.89+; add --features wayland on Linux)
cargo install --locked --git https://github.com/heliab125/Ripcord
```

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.ps1 | iex
```

Official prebuilt binaries and `SHA256SUMS` are published only on [GitHub Releases](https://github.com/heliab125/Ripcord/releases) and indexed at [heliab125.github.io/Ripcord](https://heliab125.github.io/Ripcord/). Third-party download websites and community packages are unaffiliated and may point to older releases; verify downloads against the release `SHA256SUMS` before running them.

<details>
<summary>Direct v0.4.1-ripcord.1 release downloads and first-run platform notes</summary>

| Platform | Archive (`SHA256SUMS` alongside) | Target triple |
| --- | --- | --- |
| Windows x64 | [`ripcord-x86_64-pc-windows-gnu.zip`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/ripcord-x86_64-pc-windows-gnu.zip) | `x86_64-pc-windows-gnu` |
| macOS Apple Silicon | `ripcord-aarch64-apple-darwin.tar.gz` | `aarch64-apple-darwin` |
| macOS Intel | `ripcord-x86_64-apple-darwin.tar.gz` | `x86_64-apple-darwin` |
| Linux x86_64 | `ripcord-x86_64-unknown-linux-gnu.tar.gz` | `x86_64-unknown-linux-gnu` |
| Linux ARM64 | `ripcord-aarch64-unknown-linux-gnu.tar.gz` | `aarch64-unknown-linux-gnu` |

> **Fork note:** release `v0.4.1-ripcord.1` publishes a self-contained Windows x64 binary (GNU build); on Linux/macOS use `scripts/install.sh` or `cargo install --locked --git https://github.com/heliab125/Ripcord` (builds from source) until CI publishes those assets.


- **Windows**: Binaries are not Authenticode-signed yet. Verify against [`SHA256SUMS`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/SHA256SUMS) and click **More info -> Run anyway** if SmartScreen prompts.
- **macOS**: Clear quarantine (`xattr -d com.apple.quarantine "$(command -v ripcord)"`) after checking `SHA256SUMS`, then grant Screen Recording and Accessibility. See [docs/macos.md](docs/macos.md).
- **Linux X11 / Wayland**: Release archives include `--features wayland` and target `GLIBC 2.39` (Ubuntu 24.04). KDE Plasma users should run `ripcord register` once. See [docs/wayland.md](docs/wayland.md).

</details>

---

## Usage

| Mode | Start command | Description |
| --- | --- | --- |
| **Standalone** | `ripcord ui`<br>`ripcord run --text-only` | 3-step first-run wizard, 7 UI languages (incl. Russian), 4-view terminal console (`Live`, `Models`, `Activity`, `System`), optional local screen recording, voice or text sessions. |
| **Desktop GUI** | `ripcord-app`<br><sub>`cargo build -p ripcord -p ripcord-app`</sub> | Rust/egui console (separate `crates/ripcord-app` crate): daemon/session status with global STOP, providers, models & routes, credentials vault, control/voice/HUD, activity, memory, **window-capture authorizations**, integrations (Codex/Claude/OpenCode/Cursor + Vovy HTTP bridge), diagnostics and validated TOML editor. Keeps the `ripcord-app` binary beside `ripcord` (or set `RIPCORD_BIN`). See [wiki 03](docs/wiki/03-App-Interface-Rust.md). |
| **Coding agent MCP** | `ripcord connect claude-code`<br><sub>Also: `codex`, `opencode`, `cursor`</sub> | Registers `ripcord mcp` without changing existing providers (6 tools: `desktop_observe`, `desktop_act`, `overlay_annotate`, `session_status`, `session_resume`, `session_stop`). Supports `--headless`/`--observe-only`/`--dry-run`, respects `CODEX_HOME`, and `mcp --print-config [codex\|vovy\|…]` prints host snippets. `--observe-only` runs without claiming `runtime.lock` and exposes only `window_observe`/`window_list_authorized` for a single window authorized in the GUI (see [wiki 05](docs/wiki/05-Captura-Janela-MCP.md)). |
| **MCP HTTP bridge** | `ripcord mcp-http --port 47825`<br><sub>`ripcord mcp --print-config vovy`</sub> | Loopback Streamable HTTP + Bearer token (`401` without OAuth metadata so Vovy asks for a key) serving the same 6 tools with per-session state and preemptive `session_stop`; `--observe-only` serves the read-only window tools without `runtime.lock`. |
| **CLI &amp; local ACP** | `ripcord doctor --json`<br>`ripcord uplink list` | 20 commands with `--json` (`provider`, `credential`, `daemon`, `session`, `record`, `memory`, `usage`, `history`) plus local ACP uplinks for `qwen`, `gemini`, `claude-agent-acp`, `codex-acp`, and `qodercli`. |

Full walkthroughs and examples live in [docs/cli-and-tui.md](docs/cli-and-tui.md) and [docs/configuration.md](docs/configuration.md). To inspect your machine without API keys, run `ripcord doctor --json` or `ripcord self-check`.

**Wiki (roadmap & integrations):** [Skydive deep-dive, improvement map, Rust UI blueprint, Vovy/ChatGPT-Codex integration and authorized single-window MCP capture](docs/wiki/Home.md).

---

## Architecture

![Ripcord v0.4 four-layer architecture](assets/ripcord-how-it-works.png)

Ripcord is split into four layers: entry points (`ui`, `cli`, `mcp`, `uplink`, native HUD/tray), a single-writer resident daemon with local safety gating, a 5-role inference router (`Speech`, `Brain`, `Decide`, `Motor`, `Verify`, where only `Brain` is required and default motor/verify run with zero CUDA), and four unified desktop backends (`X11`, `Wayland`, `macOS`, `Windows`). See [docs/architecture.md](docs/architecture.md) and the [v0.4.0 architecture note](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/).

---

## Safety and data boundary

- **Physical takeover**: Moving your mouse past deadband or pressing any key pauses automation immediately and releases held inputs.
- **Instant stop**: Double `Escape` or clicking HUD `Stop` halts the session right away.
- **Local `Confirm` gate**: Risky actions pause until you click `Confirm` on the local desktop overlay. MCP callers and synthetic events cannot approve it. When a Wayland pointer backend cannot verify physical input origin, confirmation cards return `Unavailable`.
- **HUD exclusion**: Ripcord omits its own floating overlay from screenshot frames.

| Mode | Data leaving the machine | Destination |
| --- | --- | --- |
| `doctor` / `self-check` / `bench` | None (TCP check only for configured endpoints) | Local machine |
| Local `Ollama` + Whisper + `direct` / `os` | None | `127.0.0.1` / your LAN |
| Turn-based API (`DeepSeek`, OpenAI-compat, Anthropic) | HUD-excluded screenshots + prompt text | Configured endpoint |
| Live voice + screen (`Gemini 4 Live`, `Qwen Omni`) | Microphone audio + periodic frames | Configured realtime API |

---

## Ripcord vs OpenAI Skydive

![Ripcord v0.4 compared with OpenAI Skydive](assets/ripcord-benchmarks.png)

| Dimension | Ripcord | OpenAI Skydive |
| --- | --- | --- |
| **License** | `MIT OR Apache-2.0` | Proprietary |
| **Models** | Any model across 5 swappable roles | OpenAI models only |
| **Platforms** | Linux (X11 &amp; Wayland), macOS, Windows | macOS &amp; Windows ChatGPT app (no Linux) |
| **Distribution &amp; cost** | Single ~10–14 MB binary; $0 local or BYO keys | ChatGPT Pro (`$100–$500/mo`) or Business Premium (`$125/mo`); Plus / Business Standard 1 hr/wk promo until Jan 2, 2027 |
| **Interfaces** | TUI (7 languages), 19-command CLI (`--json`), MCP, local ACP | Consumer desktop UI |

*Comparison details as of December 20, 2026.*

---

## Verified across 4 desktop environments

| Environment | Binary size | Measured highlights | Support scope |
| --- | --- | --- | --- |
| **Linux X11** | `13.8 MiB` | `5.74 ms` 1080p capture, `10.74 ms` Stop ack, `24.83 ms` Dexter pointer | Full capture, input, HUD, and confirmation; GPU workers optional |
| **Linux Wayland** | `13.8 MiB` | KWin `ScreenShot2` `21.24 ms`, Sway live scale `1.0 <-> 1.5` | Built into Linux releases; confirmation stays fail-closed where physical origin is unavailable (`--session x11` uses XWayland) |
| **macOS Apple Silicon** | `10.2 MiB` | `5.57–10.63 ms p50` takeover release across 5 cases (Apple M4) | Clear quarantine and grant Screen Recording + Accessibility |
| **Windows 10/11** | `11.4 MiB` | Layered HUD (`100%`/`150%` DPI), tray recovery, `~872 ms` daemon start from TUI | Simultaneous mixed-DPI multi-monitor scoped for `v0.4.x` |

Complete methodology, Decider benchmarks, and platform notes live in [docs/benchmarks.md](docs/benchmarks.md).

---

## Documentation and community

- **Guides**: [Architecture](docs/architecture.md) · [Configuration (`v1` &amp; `v0.3` migration)](docs/configuration.md) · [CLI, TUI &amp; ACP](docs/cli-and-tui.md) · [Benchmarks &amp; notes](docs/benchmarks.md) · [macOS](docs/macos.md) · [Wayland &amp; X11](docs/wayland.md)
- **Web &amp; AI index**: [Website](https://heliab125.github.io/Ripcord/) · [v0.4.0 Architecture Note (7 languages)](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/) · [`llms.txt`](https://heliab125.github.io/Ripcord/llms.txt) · [`SKILL.md`](skills/ripcord/SKILL.md)
- **Community &amp; governance**: [Discussions](https://github.com/heliab125/Ripcord/discussions) · [CONTRIBUTING.md](CONTRIBUTING.md) · [GOVERNANCE.md](GOVERNANCE.md) · [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) · [SECURITY.md](SECURITY.md) · [Code signing policy](SECURITY.md#code-signing-policy) · [NOTICE](NOTICE) · [`MIT`](LICENSE-MIT) OR [`Apache-2.0`](LICENSE-APACHE)
