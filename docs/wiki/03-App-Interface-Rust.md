# 03 — Aplicativo de interface totalmente funcional em Rust

**Objetivo:** projetar um aplicativo desktop de interface completa para o Ripcord — configuração de provedores e modelos, credenciais, permissões, gatilhos de voz, HUD, execução, memória, integrações e diagnóstico — mantendo **100% do núcleo e da nova UI em Rust** e aproveitando os contratos existentes do Ripcord (`ripcord.toml`, daemon IPC, `config::persist`, CLI `--json`, MCP).

> **Status (20/12/2026):** F0–F3 implementados como MVP em `crates/ripcord-app/` (eframe/egui 0.33, binário `ripcord-app`): shell com sidebar/barra de status/STOP (Pausar/Retomar desabilitados com daemon offline), Visão geral, Provedores, Modelos & Rotas, Credenciais, Controle, Voz & HUD, Atividade, Memória, **Captura de janela** (autorizar/revogar janelas para o MCP `--observe-only`), Integrações (Codex/Claude/OpenCode/Cursor com opção `--observe-only` + ponte Vovy `mcp-http` com aviso de `runtime.lock` sem daemon), Diagnóstico (`ripcord doctor --json`) e editor TOML com validação/backup/migração. Também entraram `ripcord::models::discover_models` (descoberta normalizada de modelos), `persist::save_control_settings`, `persist::save_ui_settings` e o modo MCP de observação (`src/observe.rs`, `src/window_capture.rs`, `src/config/window_auth.rs` — ver página 05). **Fora deste MVP:** wizard de onboarding, hotkey global/PTT, Task Pill/Notice Pill, task store/journal, gráficos, diálogos nativos de arquivo (`rfd`), tradução da GUI para os 7 idiomas, single-instance e ferramentas MCP `ripcord_ui_open`/`ripcord_doctor`. O `ripcord-app` usa o binário `ripcord` irmão para daemon/doctor/connect/migração e para iniciar `mcp-http` (compile os dois: `cargo build -p ripcord -p ripcord-app`).

---

## 1. O que o Ripcord já tem hoje

| Camada | Hoje (v0.4.1) | Arquivos principais |
| --- | --- | --- |
| Núcleo/agente | 5 papéis (`speech`, `brain`, `decide`, `motor`, `verify`), captura/input nativos, overlay HUD, gravação, memória, watch, telemetria local | `src/models/`, `src/control/`, `src/desktop/`, `src/overlay/`, `src/recording/`, `src/telemetry/` |
| Daemon | Processo residente único (`DesktopClaim`), IPC local via named pipe `\\.\pipe\ripcord-ipc-<user>` (Windows) ou socket Unix, protocolo JSON versionado | `src/daemon/ipc.rs`, `src/daemon/server.rs`, `src/host/ipc.rs` |
| Entradas | CLI com 20 comandos (inclui `mcp-http`) e `--json`; TUI `ripcord ui` (ratatui) em 4 views (`Live`, `Models`, `Activity`, `System`); `ripcord mcp` (stdio, 6 ferramentas) e `ripcord mcp-http` (Streamable HTTP loopback + Bearer); `ripcord connect`; uplinks ACP locais | `src/cli/`, `src/tui/`, `src/mcp.rs`, `src/mcp_http.rs`, `src/connect/`, `src/daemon/acp.rs` |
| Configuração | `ripcord.toml` (`version = 1`), preservação de comentários em edições programáticas, credenciais em `~/.config/ripcord/env` (0600) ou variáveis de ambiente | `src/config/mod.rs`, `src/config/persist.rs`, `src/config/credentials.rs` |
| Overlay nativo | HUD em camadas (pill, companion, cards de `Confirm`), escalas HiDPI, tray | `src/overlay/win32.rs`, `src/overlay/render.rs`, `src/tray/` |
| i18n | 7 idiomas na TUI/CLI | `src/i18n/` |

**Lacuna principal:** não existe GUI desktop. A configuração fina de provedores/rotas/modelos hoje só é possível pela TUI (`4 System` / `2 Models`), pela CLI (`ripcord provider ...`, `ripcord credential ...`) ou editando `ripcord.toml` à mão. O `docs/cli-and-tui.md` registra explicitamente que preferências de UI/pacing só são persistidas via `ripcord ui` ou TOML.

---

## 2. Arquitetura recomendada (tudo em Rust)

### 2.1 Stack de UI

| Opção | Prós | Contras | Veredito |
| --- | --- | --- | --- |
| **`eframe`/`egui`** (`ripcord-app`) | 100% Rust, binário único, renderização imediata (ideal para HUD, gráficos de latência, listas), rápido de iterar, roda em Windows/Linux/macOS, acessível via teclado, sem runtime web | Visual menos "web"; acessibilidade nativa limitada (precisa cuidado) | **Recomendado** para o app de configuração/console desktop |
| `slint` / `iced` | 100% Rust, visual declarativo/Elm-like, bom para apps formais | Ecossistema menor; mais código para tabelas/gráficos dinâmicos | Alternativa se a equipe preferir UI declarativa |
| `Tauri` (backend Rust + WebView2) | UI web rica, reaproveita HTML/CSS, janela nativa | Adiciona WebView2/runtime web (mais peso e superfície), contradiz o espírito "sem Electron" do Ripcord, porém o backend continua Rust | Só se a UI precisar de HTML complexo; não é necessário para o MVP |

**Decisão sugerida:** novo crate no workspace `crates/ripcord-app` (ou binário `ripcord-app` dentro do mesmo `Cargo.toml` via `[[bin]]`), usando `eframe`/`egui` + `egui_extras` (tabelas) + `egui_plot` (gráficos de latência/uso). O binário **não** duplica regra de negócio: ele consome a biblioteca `ripcord` (já existe `src/lib.rs` expondo `config`, `daemon`, `models`, `i18n`, `tui`, etc.) e/ou o daemon via IPC.

### 2.2 Fluxo de dados

```mermaid
flowchart LR
  subgraph GUI["ripcord-app (Rust / egui)"]
    WIZ[Onboarding & Permissões]
    PROV[Provedores & Credenciais]
    MODEL[Catálogo de Modelos & Rotas]
    CTRL[Controle, Segurança & HUD]
    HIST[Atividade, Uso, Memória]
    DIAG[Diagnóstico & Integrações]
  end

  subgraph CORE["ripcord (Rust)"]
    LIB[config / models / persist / credentials]
    IPC[Daemon IPC client\nBE u32 + MessagePack]
    DAEMON[ripcord daemon\nDesktopClaim + Owner/Gate + host]
    MCP[ripcord mcp stdio]
    HTTP[ripcord mcp-http\nMCP HTTP loopback + Bearer]
  end

  GUI -->|status/sessão/settings/memória/uplinks/grav. via IPC| IPC
  GUI -->|provedores, rotas, credenciais, TOML, diff, migração\nem processo: config + persist + EnvFileStore| LIB
  IPC --> DAEMON
  DAEMON --> LIB
  DAEMON --> DESK[Desktop backend Win32/X11/macOS]
  MCP --> DAEMON
  HTTP --> DAEMON
  HTTP -->|MCP Streamable HTTP 127.0.0.1| VOVY[Vovy custom connector]
  HTTP -->|MCP Streamable HTTP 127.0.0.1| AGENT[ChatGPT/Codex/Cursor/Claude]
  MCP -->|stdio config.toml| CODEX[Codex/ChatGPT desktop]
```

### 2.3 Princípios de arquitetura

1. **UI fina, daemon como fonte de verdade da sessão:** o daemon continua sendo o único escritor de sessão/controle. A UI lê status e envia comandos de sessão pelo IPC; nunca segura input sintético nem estado de sessão em paralelo.
2. **Configuração e credenciais ficam locais, em processo:** o IPC do daemon é um conjunto **fechado** (`IpcRequest` em `src/daemon/ipc.rs`, quadro `u32` big-endian + MessagePack, pipe nomeado com DACL do dono) e deliberadamente **não** carrega aprovações, credenciais nem edição de provedores. O `ripcord-app` é um binário Rust que linka a biblioteca `ripcord` e usa diretamente `config::AppConfig::from_file/validate`, `config::persist::save_model_edit`, `config::EnvFileStore` e `cli::management::{dispatch_provider, dispatch_credentials}` — a mesma validação da CLI/TUI, sem novo canal de segredos.
3. **Edições atômicas preservando comentários:** toda escrita em `ripcord.toml` valida → grava temporário → `fsync` → rename; backup antes de migração. O provedor/rota alterado passa a valer na próxima sessão/turno (a UI mostra “aplica na próxima sessão”; se o daemon mantiver rota em cache, reiniciar o daemon ou chamar um comando explícito de recarga).
4. **Segredos nunca aparecem em argv, logs ou UI depois de salvos:** captura mascarada em campo `password`; gravação direta via `EnvFileStore::set` (arquivo `0600`/ACL do dono) ou `api_key_env`; zeroizar buffers (`zeroize`/`secrecy`); exibir apenas origem (`env`/`store`) e “configurada”.
5. **Tudo funciona offline primeiro:** o app abre e mostra o estado real mesmo sem rede; operações de rede (`provider test`, busca de modelos) rodam em tarefa assíncrona com timeout, cancelamento e erro claro.
6. **Acessibilidade e teclado:** navegação completa por Tab, atalhos, foco visível, contraste; o botão de **Stop** deve estar sempre a um clique/atalho em qualquer tela.
7. **Catálogo de configurações único:** modelar os campos/controles como um catálogo serializável (título, tipo, valor, escolhas, min/max, dica) consumido pela GUI, TUI e por `ripcord config`/MCP; uma única validação/persistência para todos.

---

## 3. Contratos Rust a reutilizar/criar (proposta)

**Não criar operações de credencial/configuração no IPC do daemon.** O mapa abaixo usa as APIs Rust existentes + pequenas funções novas na biblioteca:

| Ação da UI | API Rust usada | Observação |
| --- | --- | --- |
| Ler configuração efetiva | `ripcord::config::AppConfig::from_file` + `validate` | Em processo; nunca devolve segredos além de nomes de env/credencial |
| Adicionar/editar/remover provedor | `ripcord::cli::management::dispatch_provider` ou `save_model_edit` + `AppConfig::validate` | Mesma regra da CLI/TUI; bloquear remoção de provedor ainda referenciado sem confirmação |
| Definir rota de papel | `dispatch_provider(Route …)` / `RoleRoute` + `validate` | `brain` obrigatório em sessão standalone; aviso quando provedor genérico não tem modelo |
| Testar provedor | lógica de `provider test` (biblioteca `models`) em `tokio::spawn` | Timeout configurável; mensagem sanitizada; nunca loga chave |
| Buscar modelos | **novo** `ripcord::models::discover_models(provider)` | `GET /models` (OpenAI-compat/Ollama/vLLM/Anthropic/Gemini) ou `/api/tags` (Ollama); normaliza `id/display_name/capabilities/context/pricing`; fallback manual |
| Credenciais (listar/definir/remover) | `EnvFileStore::{list,set,remove}` + `dispatch_credentials` | `set` recebe segredo só do campo mascarado/stdio; arquivo privado; nunca IPC/argv |
| Status da sessão/daemon/rota ativa/gravação/watch | `IpcRequest::StatusCurrent` → `DaemonStatus` | Já existe; polling 1–2 s ou sob evento |
| Pausar/retomar/parar/resetar sessão | `IpcRequest::{Pause,Resume,Stop,ResetSession}` | Já existe |
| Alterar modo/pacing/HUD/locale/skin/mute em runtime | `IpcRequest::UpdateSettings(RuntimeSettingsPatch)` + persistir TOML | Já existe; aplicar ao vivo e persistir para o próximo start |
| Memória / uplinks / gravação | `IpcRequest::{Memory*,Uplink*,Record*}` | Já existem |
| Diagnóstico | `ripcord::doctor` (ou CLI `doctor --json`) | Renderizar checks e `fix` |
| Integrações | `ripcord::connect::{connect_with_options,disconnect,config_path}` + `toml_edit` | Só altera a própria entrada; `CODEX_HOME` já respeitado no núcleo; a GUI deve oferecer backup antes de editar e mostrar o diff/status |
| Abrir/focar UI via Vovy/agente | novo `ripcord_ui_open` no `mcp-http` → processo `ripcord-app --page <nome>` | Whitelist de páginas |

Para evitar validação duplicada, extrair funções puras de `src/cli/management.rs`/`src/config/persist.rs` (ex.: `apply_provider_edit`, `validate_routes`) e chamá-las na CLI, na TUI e no `ripcord-app`. O único acréscimo de protocolo recomendado no daemon é opcional e não secreto: um `ReloadConfig`/`ActiveRoute` se o daemon passar a cachear rotas; caso contrário, a rota nova vale na próxima sessão.

### 3.1 Catálogo de modelos (peça que falta hoje)

Hoje o Ripcord exige `model` explícito para provedores genéricos e não consulta `/models` (busca no código: só monta a URL de geração). Para a UI “escolher o modelo” de verdade:

1. **Presets curados por `kind`** (`deepseek-chat`, `gemini-live`, `gemini-http`, `qwen-omni-realtime`, `anthropic`, `openai-compat`, `openai-responses`, `ollama`, `openai-realtime`, `openai-decisions`, `openai-transcribe`, `openai-grounding`, `systemone`, `opencode`): nome sugerido + dica de endpoint + modelo padrão só quando o upstream o fixa (ex.: `deepseek-chat`), nunca inventar modelo para genéricos.
2. **Descoberta automática** (botão “Buscar modelos”):
   - OpenAI-compat / Ollama / vLLM / LM Studio: `GET {endpoint}/models` (Bearer se houver chave); Ollama nativo: `GET {endpoint}/api/tags`.
   - Anthropic: `GET /v1/models`; Gemini HTTP/Live: `GET /v1beta/models` (filtrar métodos suportados).
   - Resposta normalizada: `id`, `display_name`, `context_window?`, `modalities?`, `pricing?`, `deprecated?`.
3. **Fallback manual sempre disponível:** campo livre “ID do modelo”, validação de formato, aviso de que o custo/capacidade depende do endpoint.
4. **Cache local** com TTL e botão atualizar; nunca enviar a chave para outro host que não o endpoint configurado (bloquear redirecionamento cross-host).

---

## 4. Mapa de telas e componentes

### 4.1 Navegação principal (sidebar + barra de estado)

```
┌──────────────────────────────────────────────────────────────────────┐
│ Ripcord        [● daemon: rodando]   [sessão: Pausada]   [■ STOP]    │
├──────────────┬───────────────────────────────────────────────────────┤
│ Visão geral  │                                                       │
│ Provedores   │                 Conteúdo da tela                      │
│ Modelos      │                                                       │
│ Credenciais  │                                                       │
│ Controle     │                                                       │
│ Voz & HUD    │                                                       │
│ Atividade    │                                                       │
│ Memória      │                                                       │
│ Integrações  │                                                       │
│ Diagnóstico  │                                                       │
│ Config. TOML │                                                       │
└──────────────┴───────────────────────────────────────────────────────┘
```

**Barra de estado global (sempre visível):** estado do daemon (rodando/parado/erro), estado da sessão (`Active`, `Paused`, `Reviewing`, `Terminated`), rota ativa (`brain → provider/model`), botão **Stop** (chama `session_stop`), botão **Pausar/Retomar**, indicador de microfone/gravação, indicador de ponte MCP/bridge e versão. Atalho global de emergência documentado (ex.: mesmo `Esc Esc`/botão Stop do HUD).

### 4.2 Tela 1 — Visão geral / Live

- Cartões: Daemon (uptime, PID, endpoint IPC, iniciar/parar/reiniciar/logs), Sessão atual (estado, revisão, última ação, tempo), Rota ativa (5 papéis em resumo), Última execução (status/duração).
- Botões rápidos: iniciar daemon, abrir HUD, gravar tela (start/stop), rodar `doctor`, abrir configuração de brain.
- Avisos acionáveis: “brain não configurado”, “credencial ausente para X”, “permissão de captura/input negada”, “modelo não informado em provedor genérico”.

### 4.3 Tela 2 — Provedores

- Tabela: Nome, Kind (`openai-compat`, `anthropic`, `ollama`, `gemini-live`, …), Endpoint, Modelo (ou “por papel”), Credencial (`env: OPENAI_API_KEY` / `store: work` / “faltando”), Usado em (papéis), Status do último teste.
- Ações: **Adicionar provedor** (assistente em 3 passos), Editar, Duplicar, Renomear, Remover (com bloqueio se referenciado), Testar conexão.
- Formulário guiado por `kind` (campos condicionais):
  - `openai-compat` / `openai-responses` / `openai-realtime` / `openai-decisions` / `openai-transcribe`: endpoint, modelo (obrigatório), protocolo opcional, chave (env/armazenada), `thinking`/`reasoning_effort`, `vision_max_edge`/`vision_detail`, `timeout_secs`, cache (`prompt_cache_key`, `cache_prompt`, `id_slot`, `keep_alive`).
  - `anthropic`: modelo obrigatório, `thinking`, `reasoning_effort`, cache breakpoint.
  - `gemini-http` / `gemini-live`: modelo, região/workspace quando aplicável, modalidade.
  - `qwen-omni-realtime`: região (`beijing`/`singapore`), workspace ID, modelo.
  - `ollama`: endpoint (default `http://127.0.0.1:11434`), modelo (obrigatório; botão “Buscar modelos locais”), `thinking`/`reasoning_effort`.
  - `deepseek-chat`: endpoint default `https://api.deepseek.com`, modelo default do adapter.
  - `systemone`/`opencode`: endpoint/credencial conforme exemplo.
- Validação em tempo real: endpoint HTTP(S) bem formado (ou loopback para Ollama), modelo obrigatório nos genéricos, `api_key_env` e `credential_name` mutuamente exclusivos quando aplicável.
- “Testar” mostra latência, status HTTP e mensagem sanitizada (nunca a chave).

### 4.4 Tela 3 — Modelos & Roteamento

- Matriz dos 5 papéis:

| Papel | Obrigatório? | Opções nativas | Configuração |
| --- | --- | --- | --- |
| `brain` | Sim (sessão standalone) | `disabled` | Provedor + modelo (por papel ou do provedor) |
| `speech` | Não | `disabled`, `passthrough` | Provedor de STT/TTS ou live |
| `decide` | Não | `disabled`, `local` | `local` (OS/Dexter/VLX) ou provedor |
| `motor` | Não | `direct` | `direct` ou adapter de grounding |
| `verify` | Não | `disabled`, `os` | `os` (verificação local) ou provedor |

- Para cada papel: dropdown de provedor, dropdown de modelo (populado via descoberta `ripcord::models::discover_models` + presets + entrada manual), badge “modelo do provedor” vs “override por papel”.
- Aviso quando `brain` usa provedor sem modelo e sem override; botão “Testar rota” (usa a mesma checagem de `provider test` + `doctor`).
- Presets rápidos: “Tudo local (Ollama + OS)”, “DeepSeek barato”, “Live voice (Gemini/Qwen)”, “OpenAI-compatible personalizado”.
- Exportar/importar rotas em JSON (opcional).

### 4.5 Tela 4 — Credenciais

- Lista de nomes: origem (`variável de ambiente` detectada vs `armazenada`), “configurada?”; nunca exibe valor.
- Adicionar/atualizar: campo `password` mascarado + confirmação; grava em processo via `EnvFileStore::set` (arquivo 0600/ACL do dono; nunca pelo IPC do daemon, argv ou logs); botão “Salvar”.
- Remover; aviso de quais provedores dependem daquela credencial.
- Explicação clara: `api_key_env` lê do ambiente; `credential_name` lê do cofre local; a UI prefere o cofre local para quem não quer mexer em variáveis de ambiente.

### 4.6 Tela 5 — Controle, Segurança & Execução

- Modo de execução: `standard` / `confirm_all` / `dry_run` com descrição do efeito.
- Pacing/distância/`Calm 300 ms`, limites de orçamento (`max_session_micro_usd`), `model_timeout_secs`, `monitor_id`, ROI de verificação.
- Wake words / VAD (`wake_enabled`, `wake_words`, `early_asr_ms`, `min_silence_ms`, `min_speech_ms`).
- Toggles de privacidade e bloqueio de ações destrutivas; explicação de que `Confirm` é local e não pode ser aprovado por MCP/agente.
- “Restaurar padrões seguros” (com confirmação).

### 4.7 Tela 6 — Voz, HUD & Aparência

- Previews ao vivo do HUD (pill, companion, cards) nos estilos/âncoras/escala/skin disponíveis; seletor de monitor.
- Idioma da UI (7 locales; `i18n`), dispositivo de microfone (quando suportado), teste de captura de áudio.
- Preview de anotações (`overlay_annotate`: circle/box/arrow/label).

### 4.8 Tela 7 — Atividade, Histórico & Uso

- Últimos 7 dias: execuções (`ripcord history`), tokens/custo/latências (`ripcord usage`), filtros por provedor/modelo, gráficos simples (egui_plot).
- Logs do daemon ao vivo (`daemon logs`), exportar diagnóstico (zip com logs + `doctor --json` sanitizado).
- Botão “Replay”/inspeção de histórico quando o backend expuser `ReplayHistory`.

### 4.9 Tela 8 — Memória

- Lista de entradas (com escopo/perfil), adicionar, editar, esquecer, recarregar; busca; confirmação antes de apagar; aviso de que o arquivo é privado (0600).

### 4.10 Tela 9 — Integrações

- Cartões por host: Claude Code, Codex/ChatGPT Desktop, OpenCode, Cursor, ACP uplinks, **Ponte MCP HTTP (Vovy/outros)**.
- Mostra caminho do arquivo de configuração, se a entrada `ripcord` gerenciada existe, e botões “Conectar”/“Desconectar” (mesma lógica de `src/connect/mod.rs`, só altera a própria entrada).
- **ChatGPT/Codex Desktop:** exibe o bloco TOML `[mcp_servers.ripcord]` pronto para copiar/instalar via `ripcord connect codex` e um teste “Listar ferramentas MCP” (ver página 04).
- **Ponte Vovy:** campo porta loopback, status “rodando”, URL `http://127.0.0.1:<porta>/mcp`, botão copiar URL; instrução para adicionar em Vovy → Connectors → Add custom server (sem alterar o Vovy).
- **Config MCP para colar:** `ripcord mcp --print-config` já existente.

### 4.11 Tela 10 — Diagnóstico

- Renderização estruturada de `ripcord doctor --json`: checks (Physical input monitoring, Input injection, monitores, HUD scale, Capture exclusion, Screen recording), com ✅/❌ e texto de correção (`fix`).
- `self-check`, estado do daemon, portas/pipe, versão do Rust/binário, logs recentes, “Reabrir onboarding”.
- Botão “Exportar relatório” (sanitizado, sem segredos).

### 4.12 Tela 11 — Configuração avançada (TOML)

- Visualizador com syntax highlight do `ripcord.toml` efetivo + caminho + revisão.
- Editor com validação ao vivo (`AppConfig::from_toml_str`), botão “Validar”, “Salvar com backup”, “Ver diff”, “Migrar v0.3” (preview/apply com backup).
- Nunca salvar se houver campos desconhecidos ou segredos embutidos (bloquear/avisar, igual `config` atual).

### 4.13 Onboarding / primeira execução

Assistente em 5 passos (pode ser pulado e reaberto):
1. Idioma e boas-vindas.
2. Diagnóstico do sistema (`doctor`): explicar e pedir permissões (captura de tela, input, microfone, gravação).
3. Provedor: escolher preset (DeepSeek, OpenAI-compat, Anthropic, Gemini, Ollama local, ACP local) ou “configurar depois”; cadastrar credencial (mascarada).
4. Modelo e rota `brain`: buscar modelos do endpoint ou digitar ID; testar conexão; escolher modo de execução (`standard`/`confirm_all`/`dry_run`).
5. Resumo + “Abrir HUD” / “Conectar a um agente” (MCP/Codex/Vovy) + “Concluir”.

---

## 5. Estrutura de crates e módulos proposta

```
Ripcord/
├─ Cargo.toml                 # workspace members = [".", "crates/ripcord-app"]
├─ src/                       # biblioteca + binário ripcord (existente)
│  ├─ mcp.rs                  # tools/handlers MCP (existente) — extrair dispatch reutilizável
│  ├─ mcp_http.rs             # NOVO: transporte Streamable HTTP loopback + Bearer (subcomando `ripcord mcp-http`)
│  ├─ models/discover.rs      # NOVO: descoberta normalizada de modelos (/models, /api/tags, etc.)
│  └─ connect/mod.rs          # estender: `connect codex` respeitar CODEX_HOME, opção --headless, print-config
├─ crates/
│  └─ ripcord-app/            # NOVO binário GUI (Rust)
│     ├─ Cargo.toml           # eframe/egui, egui_extras, egui_plot, rfd, ripcord (path)
│     └─ src/
│        ├─ main.rs           # boot, args (--config, --page), single-instance
│        ├─ app.rs            # estado global, roteamento de telas, tema
│        ├─ ipc_client.rs     # cliente IPC (reusa ripcord::daemon::ipc: BE u32 + MessagePack)
│        ├─ config_store.rs   # AppConfig/persist/EnvFileStore em processo, revisão e backup
│        ├─ pages/            # overview, providers, models, credentials, control, voice_hud, activity, memory, integrations, doctor, raw_config, onboarding
│        ├─ widgets/          # status_bar, stop_button, provider_form, model_picker, secret_input, doctor_list
│        └─ i18n.rs           # reusa ripcord::i18n
├─ docs/wiki/                 # esta documentação
└─ tests/                     # testes existentes + novos testes de UI/contrato
```

**Por que `crates/ripcord-app` e não `src/bin/ripcord-app.rs`?** Mantém dependências de UI (`eframe`, `wgpu`/`glow`) fora do binário principal, preservando o tamanho ~10–14 MB e o tempo de build do `ripcord` CLI/MCP. O bridge HTTP **não** precisa de um crate separado: é um subcomando `ripcord mcp-http` no binário principal (`src/mcp_http.rs`), reaproveitando `mcp.rs`/`Host` e o mesmo IPC `IpcHost` do `ripcord mcp` (sem alterar o IPC fechado do daemon).

**Dependências Rust sugeridas (todas Rust puro):** `eframe` + `egui` + `egui_extras` + `egui_plot`; `rfd` (diálogos nativos de arquivo); `zeroize`/`secrecy`; `serde`/`serde_json`/`reqwest`/`tokio`/`toml_edit` (já existentes); `tracing` (já existente). Evitar Electron/Node/WebView no caminho principal.

**Implementação real (MVP, 20/12/2026):** `crates/ripcord-app/src/{main.rs, app.rs, pages.rs, backend.rs}` — `main.rs` lê `--config`/`--page`; `app.rs` concentra estado, shell, formulários, IPC/daemon via workers e diálogos de confirmação; `pages.rs` renderiza as 11 páginas; `backend.rs` resolve o `ripcord` irmão, executa CLI (daemon/doctor/connect/config migrate), faz backup e escrita atômica, roda IPC/descoberta/teste de provedor em threads e gerencia o processo filho da ponte `mcp-http`. Dependências novas: `eframe 0.33` (egui/glow) e `zeroize`; `tempfile` só em testes. `egui_extras`, `egui_plot` e `rfd` não foram necessários no MVP.

---

## 6. Segurança e privacidade da UI

- **IPC local:** manter verificação de dono do pipe (SID no Windows, 0700 no Unix) já existente em `src/daemon/ipc/windows.rs`/`unix.rs`; a UI não abre porta TCP para configurar o Ripcord (só o bridge opcional, em loopback e com token/escopo).
- **Segredos:** nunca logar, nunca incluir em `Debug`, nunca retornar em snapshots de configuração/diagnóstico; memória zeroizada; arquivo `env` 0600; backup não copia segredos além do necessário.
- **Confirmação explícita:** ações destrutivas (remover provedor usado, apagar memória, aplicar migração, parar sessão) pedem confirmação; `Confirm` de ações do agente continua sendo somente no HUD local (não na UI nem via MCP).
- **Modelos/endpoints:** validar URL e bloquear envio de credenciais para host diferente do endpoint configurado; avisar sobre HTTP sem TLS fora de loopback.
- **UI não executa shell:** abrir URLs apenas via `open` do sistema com allowlist `http(s)`; nunca montar comandos shell com texto digitado.
- **Atualização:** manter o mesmo canal de release/assinatura do Ripcord; não adicionar auto-update próprio sem verificação de hash/assinatura.

---

## 7. Fases de implementação (estimativas)

| Fase | Escopo | Entregável | Esforço |
| --- | --- | --- | --- |
| **F0 — Fundação (1–2 dias)** | Novo crate `ripcord-app` (eframe) + cliente IPC (status/sessão) + leitura de `AppConfig`; shell com sidebar/barra de status; tela Visão geral; i18n básico | `cargo run -p ripcord-app` mostra daemon/config atuais; botão Stop funciona | Pequeno |
| **F1 — Provedores/Modelos/Credenciais (3–5 dias)** | `ripcord::models::discover_models`; telas Provedores/Modelos/Credenciais ligadas a `dispatch_provider`/`save_model_edit`/`EnvFileStore`; onboarding passos 3–4; testes de validação/persistência | Usuário adiciona provedor, busca/escolhe modelo, testa, troca rota `brain` pela GUI sem editar TOML | Médio |
| **F2 — Segurança/Voz/HUD/Diagnóstico (2–4 dias)** | Telas Controle, Voz & HUD, Diagnóstico, Config TOML com validação/diff/backup; `UpdateSettings` em runtime | Paridade funcional com a TUI + preview de HUD e doctor visual | Médio |
| **F3 — Histórico/Memória/Integrações (2–3 dias)** | Telas Atividade/Uso/Memória/Integrações/**Captura de janela**; ponte `ripcord mcp-http` (já implementada no binário principal, com `connect codex --headless/--dry-run/--observe-only`, `CODEX_HOME` e `mcp --print-config`) + cartão Vovy (URL/token) + instalador `[mcp_servers.ripcord]` (Codex) + autorização de janela única para MCP | Ponte Vovy funcionando; agente ChatGPT/Codex consumindo `ripcord mcp`; captura de janela autorizada validada (página 05) | Médio |
| **F4 — Polimento (2–3 dias)** | Acessibilidade, atalhos, atalho global/PTT, empacotamento Windows (ícone/instalador opcional), testes E2E, documentação de usuário | Release `ripcord-app` + docs | Médio |

Critérios de aceite mínimos: (1) nenhuma operação exige editar TOML; (2) TOML gerado é idêntico ao da CLI/TUI para as mesmas operações; (3) segredos nunca aparecem em logs/JSON/respostas; (4) `cargo test --workspace` verde; (5) binário principal `ripcord` mantém tamanho/comportamento.

**Status do roadmap (20/12/2026):** F0, F1, F2 e o núcleo de F3 entregues em `crates/ripcord-app` (formulários validados, gravação via `save_model_edit`/`save_control_settings`/`save_ui_settings`/`save_recording_settings`, credenciais via `EnvFileStore`, testar provedor via `dispatch_provider`, descoberta via `discover_models`, integrações com backup + confirmação, bridge `mcp-http` filho, doctor e TOML com backup). Validação: `cargo test --locked --workspace` → **1093 passed, 0 failed, 6 ignored** (1085 no crate principal + 8 no crate GUI; inclui os testes de captura de janela/`--observe-only` e `tests/observe_suite.rs`) + smoke visual/interativo no Windows (Codex conectar/desconectar com backup, salvar credencial no cofre, iniciar/parar daemon via IPC, iniciar ponte e token, autorizar janela e capturar via MCP — página 05). F4 (i18n da GUI, a11y, atalho global/PTT, empacotamento/assinatura, Task Pill/Notice Pill e task store) permanece pendente.

---

## 8. Testes e validação

- **Testes unitários Rust:** validação de formulários ↔ `AppConfig`, preserve-comments em `save_model_edit`, conversão de erros de provider para mensagens da UI. No crate GUI (`crates/ripcord-app`): 8 testes cobrindo aliases de página, `ProviderForm`, `ControlForm`, `UiForm`, resumo de credenciais, timestamps, backup/escrita atômica e carga de config.
- **Testes de contrato:** funções de configuração/credenciais (roundtrip, comentários preservados, conflito de revisão, validação de modelo/rota); `save_control_settings`/`save_ui_settings`; descoberta de modelos (formas OpenAI/Ollama/Gemini + servidor local mock com Bearer); IPC existente sem regressão; `mcp-http` (401/403 → key mode, 200 autenticado, tools/list, tools/call); `observe_suite` (STDIO `--observe-only` com `runtime.lock` ocupado, HTTP observe-only 401/Bearer/403 sem OAuth, `window_observe` recusando janela não autorizada, `connect codex --observe-only` e troca de modo retornando `updated`); captura Win32 real da janela de teste em `window_capture`.
- **Testes de UI (egui):** smoke visual/interativo no Windows via janela real (12 páginas abertas, Codex conectar/desconectar com backup, salvar credencial, iniciar/parar daemon, iniciar ponte `mcp-http` e gerar token, autorizar janela de teste na página **Captura de janela** e capturar por cliente MCP independente — página 05). `egui_kittest` ainda não foi adotado.
- **Testes reais no Windows:** `ripcord doctor --json` renderizado na tela de diagnóstico; provedor Ollama local + credencial no cofre + daemon real via IPC; falta exercitar provider remoto real e Stop durante sessão ativa.
- **Sem regressão:** suíte completa do workspace (`cargo +stable-x86_64-pc-windows-gnu test --locked --workspace` neste ambiente, ou toolchain MSVC no CI).
