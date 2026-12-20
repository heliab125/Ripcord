# CLI, TUI Console, MCP, and Local ACP Guide

Ripcord `v0.4.1` gives you interchangeable ways to work: an interactive terminal console (`ripcord ui`), a desktop GUI (`ripcord-app`, Rust/egui), 20 scriptable CLI subcommands (all supporting `--json`), and native MCP (stdio and loopback HTTP) / local ACP integrations.

## 1. Terminal console (`ripcord ui`)

Run `ripcord ui` in any terminal (works locally and over SSH):

- **First-run wizard** (when no `ripcord.toml` exists yet):
  1. Choose interface language (auto-selects from your system locale across 7 languages, including Russian).
  2. Pick a model provider preset, select an auto-detected local ACP CLI tool, or skip for later.
  3. Choose execution mode (`Standard`, `Confirm all`, `Dry run`) and pacing.
- **Four console views** (switch with `1`–`4` or `Tab`, exit with `q`):
  - **`1 Live`**: Resident daemon status, `[s] Start daemon`, active route, execution defaults, local recording toggle (`v`), and most recent run.
  - **`2 Models`**: Manage named providers, assign the 5 roles (`Brain`, `Decide`, `Motor`, `Verify`, `Speech`), set credentials, and test reachability. When a shared provider omits a provider-level `model`, the detail pane displays `Model override`.
  - **`3 Activity`**: Recent 7-day execution history (`u` opens usage and estimated cost).
  - **`4 System`**: Persistent preferences (language, desktop HUD style/anchor/skin, execution mode, pacing, recording settings), memory browser (`g`), diagnostics (`h`), and session reset (`x`).

![Ripcord v0.4 terminal console Models view](../assets/ripcord-tui-models.png)

## 2. Full CLI reference

Every command accepts `--json` for scripting and agent callers, plus `--config <TOML>`, `--locale`, `--hud-style`, `--hud-anchor`, `--hud-scale`, `--skin`, and `--session <wayland|x11>`.

| Group | Commands | Purpose |
| --- | --- | --- |
| **Console & interactive** | `ripcord ui`<br>`ripcord run [--prompt TEXT] [--text-only] [--headless]` | Open the terminal console or start a direct voice/text session. |
| **Daemon, session & recording** | `ripcord daemon start\|stop\|status\|run\|logs`<br>`ripcord session status\|pause\|resume\|stop\|reset`<br>`ripcord record start\|status\|stop` | Manage the single-writer background service, inspect or control the live session, or toggle default-off local screen recording. |
| **Config & models** | `ripcord config show\|migrate`<br>`ripcord provider list\|add\|edit\|remove\|route\|test`<br>`ripcord credential list\|set\|remove` | Inspect/migrate `ripcord.toml`, wire named providers to roles, test reachability without leaking secrets, and store keys privately via stdin. |
| **Host integration & MCP** | `ripcord connect <claude-code\|codex\|opencode\|cursor> [--headless] [--observe-only] [--dry-run]`<br>`ripcord disconnect <host>`<br>`ripcord mcp [--headless] [--observe-only] [--print-config [HOST]]`<br>`ripcord mcp-http [--bind 127.0.0.1] [--port 47825\|0] [--token-file PATH] [--port-file PATH] [--headless] [--observe-only]` | Register/remove Ripcord cleanly in coding agent configs, print host snippets (`opencode`, `codex`, `claude-code`, `cursor`, `vovy`), or serve the desktop tools over stdio/loopback HTTP. `--observe-only` skips `runtime.lock`/desktop control and exposes only single-window capture of windows authorized by the user in `ripcord-app` (page **Captura de janela**). |
| **Local ACP uplinks** | `ripcord uplink list\|prompt\|cancel\|steer\|progress` | List auto-detected local ACP CLI agents, send jobs, steer active jobs, inspect cursor-based progress, or cancel running work. |
| **Memory & diagnostics** | `ripcord memory list\|add\|forget\|edit\|reload`<br>`ripcord self-check`<br>`ripcord doctor [--all-routes] [--auth]` | Manage private persistent memory, test local capture/HUD/input monitoring, and check environment health. |
| **Records & benchmarks** | `ripcord usage [--days N]`<br>`ripcord history [--days N]`<br>`ripcord bench --output <DIR> [--gui]`<br>`ripcord register [--overwrite]` | Summarize token usage and cost, list recorded runs, benchmark capture/models, or register KWin Wayland desktop authorization. |

> **Note**: Changing and persisting UI/pacing preferences (`locale`, `hud_style`, `hud_anchor`, `skin`, `execution_mode`, `pacing`) is currently done in `ripcord ui` (`4 System`) or by editing `ripcord.toml`. CLI flags apply per invocation.

### Common CLI examples

```sh
# Check host readiness in JSON
ripcord doctor --json

# Add an OpenAI-compatible provider (explicit --model required) and route brain to it
ripcord provider add local_vllm --kind openai-compat --endpoint http://127.0.0.1:8000/v1 --model my-model
ripcord provider route brain local_vllm

# Store a secret via stdin without placing it in shell argv
printf '%s\n' "$MY_API_KEY" | ripcord credential set work

# Register Ripcord inside Claude Code without touching other settings
ripcord connect claude-code

# Preview v0.3 -> v0.4 config migration before applying
ripcord config migrate
```

## 3. What local ACP uplinks are (`ripcord uplink`)

**ACP (Agent Client Protocol)** lets Ripcord talk to local command-line agents over stdin/stdout JSON-RPC without asking you to configure a separate API key.

During first-run setup, Ripcord checks `PATH` for five supported local CLIs:
- `codex-acp`
- `claude-agent-acp`
- `qwen` (invoked with `--acp`)
- `gemini` (invoked with `--acp`)
- `qodercli` (invoked with `--acp`)

If any are found, Ripcord lists them dynamically under setup step 2 (machines without them do not see those entries). Choosing one adds an `[uplinks.<name>]` entry so you can dispatch jobs via `ripcord uplink prompt` while permission requests route through Ripcord's native desktop approval card.

## 4. MCP desktop tools (`ripcord mcp`)

| Tool | Purpose |
| --- | --- |
| `desktop_observe` | Capture a HUD-excluded screenshot and display geometry (`monitor_id`, `max_size` optional). |
| `desktop_act` | Submit one pointer/key/wait action or semantic update (`envelope` fences stale coordinates; risky clicks wait at `Confirm`). |
| `overlay_annotate` | Draw click-through highlights (`circle`, `box`, `arrow`, `label`) or clear with an empty list. |
| `session_status` | Read current state (`Active`, `Paused`, `Reviewing`, etc.) and revision counters. |
| `session_resume` | Resume a paused or stopped session explicitly. |
| `session_stop` | Halt automation, release held inputs, and flush pending audio immediately. |

Pass `--headless` to keep desktop tools available without rendering the floating HUD pill. `ripcord connect` only edits Ripcord's own entry; for Codex it resolves `CODEX_HOME` (when set and non-empty) or `~/.codex/config.toml`, and `--dry-run` reports the path and outcome without writing.

### Loopback HTTP bridge (`ripcord mcp-http`)

For MCP clients that cannot launch stdio servers (for example Vovy custom connectors), `ripcord mcp-http` serves the same six tools over Streamable HTTP on loopback:

```sh
ripcord mcp-http --port 47825
# or: ripcord mcp --print-config vovy
```

- Binds only `127.0.0.1`/`::1` (default port `47825`, `0` picks an ephemeral port); `--port-file` writes `{pid, host, port, token_file}` JSON.
- Requires `Authorization: Bearer <token>` on every request. The token is 32 random bytes (64 hex chars) loaded from `--token-file` (default `~/.config/ripcord/mcp-http.token`), created owner-only when missing. Missing/wrong credentials return `401` JSON without `WWW-Authenticate`, so clients such as Vovy use key mode instead of OAuth discovery.
- `POST /mcp` handles `initialize`, `notifications/initialized` (`202`), `ping`, `tools/list` and `tools/call`; `Mcp-Session-Id` binds per-connection observation state, `DELETE /mcp` drops a session and `GET /mcp` returns `405` (SSE is not offered). `session_stop` bypasses the per-session lock so it can preempt a slow capture or action.
- `Host` must be the loopback authority and browser `Origin` headers are rejected; request bodies are capped at 16 MiB. Tokens, screenshots and JSON-RPC payloads are never logged by the transport; execution history remains in the daemon telemetry ledger.

### Observation-only MCP (`--observe-only`) and authorized single-window capture

When another Ripcord process holds `runtime.lock` (for example a standalone `mcp-http` bridge started without the resident daemon), a normal `ripcord mcp` stdio process exits with `Another acting Ripcord process already holds ...\runtime.lock` before MCP initialization. For read-only work use `ripcord mcp --observe-only` (stdio) or `ripcord mcp-http --observe-only` (loopback HTTP): these start without claiming `runtime.lock`, without creating a desktop/control backend or input hooks, and expose only `window_observe` and `window_list_authorized`.

Authorize a window in `ripcord-app` → **Captura de janela** (`--page windows`). `window_observe` captures one JPEG snapshot of one authorized window and returns an MCP `image` block plus text JSON with `title`, `width` and `height`; an unauthorized `window_id` is refused with `-32003`, and control tools are absent. The capture uses Windows `PrintWindow` on the selected HWND only (no full-screen capture, input, shell or continuous loop). The authorization store is `~/.config/ripcord/window-authorizations.json`. `connect codex --observe-only` writes `args = ["mcp","--observe-only"]` (add `--headless` if requested) and updates an existing managed Ripcord entry when switching modes (`updated`); restart Codex after changing the mode or rebuilding the binary, and authorize the window in the GUI using the real profile. See [wiki 05](wiki/05-Captura-Janela-MCP.md) for the local proof, the real-Codex diagnosis and the official Dot/ChatGPT path (Secure MCP Tunnel or public HTTPS; not localhost/static Bearer).

## 5. Desktop GUI (`ripcord-app`)

`ripcord-app` is the Rust/egui desktop console in `crates/ripcord-app` (separate binary, built with `cargo build -p ripcord -p ripcord-app`). It does not duplicate session or safety logic:

- **Runtime/daemon:** polls the resident daemon over the existing closed IPC (status, pause/resume/stop/reset, recording start/stop, settings patch). Starting/stopping the daemon uses the sibling `ripcord daemon start` CLI; there is no new IPC operation and no credential/config command over IPC.
- **Config/credentials (in-process):** provider and route edits use `save_model_edit`; control/UI/recording sections use `save_control_settings`/`save_ui_settings`/`save_recording_settings`; secrets are written directly with `EnvFileStore` from a masked field (never argv/logs/IPC). The raw TOML editor validates with `AppConfig::from_toml_str`, creates backups (`ripcord.toml.bak-…`) and writes atomically; legacy v0.3 can be previewed/migrated with backup.
- **Pages:** Visão geral, Provedores, Modelos & Rotas, Credenciais, Controle, Voz & HUD, Atividade, Memória, Integrações (Codex/Claude Code/OpenCode/Cursor + Vovy `mcp-http` bridge with URL/token copy and managed child process), Captura de janela (authorize/revoke windows), Diagnóstico (`ripcord doctor --json`) and Config. TOML.
- **CLI:** `ripcord-app [--config <ripcord.toml>] [--page overview|providers|models|credentials|control|voice|activity|memory|integrations|windows|doctor|toml]`. The sibling `ripcord` binary is located next to `ripcord-app` (or via `RIPCORD_BIN`/`PATH`) for daemon/doctor/connect/migrate and the `mcp-http` bridge.
- **Boundaries:** the local `Confirm` gate remains HUD-only; the GUI never approves risky actions. `ripcord-app` and `ripcord` remain separate binaries, so the CLI/MCP binary size and behavior are preserved.
