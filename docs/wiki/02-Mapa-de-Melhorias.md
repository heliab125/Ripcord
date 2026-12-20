# 02 — Mapa de melhorias do Ripcord (com base no Skydive, Vovy e Codex)

Esta página consolida, em uma visão de produto e engenharia, o que o estudo do **OpenAI Skydive (Windows)**, do **ChatGPT/Codex Desktop** e do **Vovy 0.7.2** revelou que podemos melhorar no **Ripcord v0.4.1** — sem perder o que o Ripcord já faz melhor (Rust nativo, binário pequeno, qualquer modelo, `Confirm` local, privacidade local-first, Linux/Wayland) e sem copiar código, assets, textos ou protocolos proprietários.

> Evidências detalhadas: `REA-Lab\notes\07-skydive-native.md`, `08-skydive-host.md`, `09-skydive-ux-spec.md`, `10-codex-agente-integracao.md`, `06-vovy-map.md`. Matriz completa de 35 capacidades em `09-skydive-ux-spec.md` §6.2.

---

## 1. Resumo executivo — onde estamos e onde podemos chegar

| Dimensão | OpenAI Skydive (Win) | Ripcord v0.4.1 (hoje) | O que fazer no Ripcord |
| --- | --- | --- | --- |
| Interface | Composer flutuante WinUI 3 + Task Pill + Notice Pill + onboarding visual + settings no ChatGPT | TUI (4 views) + HUD pill/companion/Confirm nativo; **sem GUI desktop** | **P0:** `ripcord-app` em Rust/egui com todas as telas de configuração (página 03) |
| Cérebro / conta | Conta ChatGPT via Codex app-server; modelo fixo `sd-fast` | Qualquer provedor (15 kinds, 5 papéis) ou uplinks ACP/Codex | **P0:** facilitar “usar agente ChatGPT/Codex” via MCP (`ripcord mcp`) e ponte HTTP (`ripcord mcp-http`) (página 04) |
| Voz / gatilho | Launcher global `Ctrl+Shift+Space` (3 opções testadas), composer com mic, voz RTC, sem PTT evidente | Wake-word config + sessões de voz + realtime WS; **sem hotkey global/PTT nativo** | **P0:** hotkey global de launcher + **push-to-talk** (hold/toggle) + conflito com Vovy/Skydive |
| Segurança / confirmação | Guardian/auto-review, `Confirm` com timer, Notice Pill “blocked + motivo”, auto-pause em crash/quit | `Confirm` local forte (MCP não aprova), `confirm_all`, `dry_run`, calm guard, takeover físico | **P1:** Notice/verdict pill com motivo, pausa de revisão no meio da tarefa, opt-in auto-review, auto-pause/resume de tarefa |
| Tarefas / histórico | Task store SQLite (tarefas visíveis/ocultas, subtarefas, arquivos selados, histórico 7 dias, citações) | Histórico de execuções (`ripcord history`) + usage; **sem entidades de tarefa/journal por passo** | **P0/P1:** task store + journal em Rust (SQLite) + telas Tasks/History na GUI |
| Integrações | Nenhuma (MCP não é exposto); só host Codex interno | `ripcord mcp` stdio (6 tools), `connect` p/ 4 hosts, ACP uplinks; **sem HTTP MCP** | **P0:** `ripcord mcp-http` loopback + Bearer (Vovy sem alterações; Codex HTTP opcional) + `connect codex` respeitando `CODEX_HOME` |
| Contexto de tela | Stream de todos os monitores (WGC+H.264/WebRTC), display sob o ponteiro, thumbnails, grounding por visão | Captura HUD-free, ROI, single monitor; **sem UIA/AX tree**, sem multi-monitor “follow pointer” | **P1:** leitor UIA/AX opcional; **P2:** multi-monitor com thumbnails |
| Privacidade/permite | Permissões via onboarding + capability MSIX; sem máscara de apps sensíveis evidente | Local-first, sem telemetria, memória rejeita segredos, credenciais 0600 | **P1:** central de permissões na GUI, máscara de apps sensíveis/janelas privadas, i18n/acessibilidade |
| Distribuição/confiança | Atualiza junto com MSIX assinado | GitHub Releases; binários Windows **sem assinatura Authenticode** | **P2:** assinatura Windows + verificação de atualização opcional |

**Conclusão:** o Ripcord já é tecnicamente mais aberto e flexível que o Skydive em modelo/provedor e segurança de confirmação; as maiores lacunas são de **produto/UX** (GUI, onboarding, hotkeys/PTT, tarefas/histórico visual) e de **integração** (MCP HTTP para Vovy, MCP mais “bem descrito” para o Codex). O caminho para usar a conta ChatGPT como cérebro já funciona via MCP local (Opção A), sem API key.

---

## 2. O que o Skydive faz bem (comportamento a absorver, não copiar)

1. **Modelo mental centrado em tarefa:** tarefa visível com título/pedido/estado, subtarefas ocultas, `active/done/paused`, motivo (`success`, `paused`), auto-pause em crash/quit e retomada explícita.
2. **Histórico journalado e citável:** cada passo (reasoning, comando, resultado) vira item de histórico ligado a tarefas/arquivos, com TTL de 7 dias, corpos selados e citações `sessionN/window0/item…`; permite replay/depuração.
3. **Onboarding que termina em prática real:** boas-vindas → conta → permissão de tela → aviso de compartilhamento → escolha/teste de atalho → opt-in de voz → tarefa de prática (formulário com recibo) → como parar → pronto.
4. **UX de segurança explícita:** “Checking this action for safety”, bloqueio com motivo + ação + dispensar, pausa de revisão com `Confirm` e timer, e **Stop em todo lugar** (botão, Esc/double-Esc, voz, sair/ocultar).
5. **Composer/hotkey/launcher:** composer flutuante com regras de teclado claras (Enter envia, Shift+Enter nova linha, Ctrl+Enter envia e reabre, Esc limpa/sai), colapsa em Task Pill com título shimmer + spinner, atalho global testado e persistido (`Ctrl+Shift+Space`), âncora medida na janela do host para o launcher/HUD encostar.
6. **Contexto rico de tela:** todos os monitores transmitidos; display sob o ponteiro é a visão principal; thumbnails permitem “espiar” e alternar; regras de “imagem nova” após input (quiet periods).
7. **Voz com saúde visível:** estados Starting/Listening/Paused/Muted, waveform, detecção de perda de microfone, avisos de fila de vídeo/áudio.
8. **Diagnóstico/feedback com ID de sessão:** janela de feedback com nota obrigatória, ID da sessão copiável, diagnóstico sem áudio/vídeo, estado “entrega não confirmada”.

> **Clean-room:** nomes “Skydive/Hyperdrive”, flor/blossom, cursor-modelo, vídeos, XAML, cores, ícones, sons e textos do Skydive são proprietários e **não** entram no Ripcord. Reimplementar os *comportamentos* com identidade Ripcord (laranja/`Ripcord`, arte própria, textos próprios em 7 idiomas).

---

## 3. Backlog priorizado (com módulos Rust do Ripcord)

### P0 — Próxima release (maior impacto de produto/integração)

| ID | Item | Descrição / comportamento alvo | Onde implementar (Rust) | Tam. |
| --- | --- | --- | --- | --- |
| **R-UI-1** | **`ripcord-app` (GUI Rust)** | Novo binário `eframe/egui` com sidebar (Visão geral, Provedores, Modelos, Credenciais, Controle, Voz & HUD, Tarefas/Atividade, Memória, Integrações, Diagnóstico, TOML), barra de status persistente (daemon, sessão, rota ativa, voz, custo, **STOP**) | `crates/ripcord-app/` (novo crate no workspace); linka `ripcord` lib; IPC só para runtime; config/segredos em processo | L |
| **R-UI-2** | **Trocar provedor / escolher modelo** | CRUD de provedores por `kind` (15 kinds), credenciais (env/store, mascarado), “Buscar modelos” (`/models`, Ollama `/api/tags`, Anthropic/Gemini) + fallback manual/ID, teste de conexão assíncrono, matriz dos 5 papéis com presets (“Tudo local”, “DeepSeek”, “Live voice”, “Custom”), aviso “aplica na próxima sessão” | `src/models/discover.rs` (novo), `src/config/persist.rs`, `src/cli/management.rs`; UI em `crates/ripcord-app` | L |
| **R-UI-3** | **Central de permissões/onboarding** | Wizard visual 7 locales: idioma → `doctor` ao vivo (captura, injeção, monitor físico, HUD/Capture exclusion, gravação, microfone) com botões “Reabrir configurações do Windows”/re-testar → provedor/credencial ou ACP local → brain/modelo/modo → atalho testado → **tarefa de prática própria** (ex.: organizar 3 arquivos/Markdown, sem tocar dados reais) → integrações (copiar URL Vovy, instalar Codex) | `crates/ripcord-app/pages/onboarding`, `src/doctor.rs`, `i18n` | M |
| **R-VOX-1** | **Hotkey global + Push-to-Talk** | Atalho global de launcher configurável com captura de teclas, teste e persistência (`tested-shortcut.json`), detecção de conflito (Vovy usa `Ctrl+Shift+Space`; sugerir `Ctrl+Alt+Space`), PTT hold/toggle (ex.: Right Ctrl/RAlt) com estados visuais, barge-in/cancelar | `src/desktop/win32/` (RegisterHotKey/hook), X11/macOS depois; IPC/overlay para pill de voz | M–L |
| **R-INT-1** | **`ripcord mcp-http`** | Subcomando MCP Streamable HTTP em `127.0.0.1` com Bearer token (arquivo 0600/ACL), `401/403` sem OAuth para o Vovy pedir chave, `initialize/tools/list/tools/call`, `instructions`, `annotations`, auditoria local; mesmo dispatch/Host do `ripcord mcp` | `src/mcp_http.rs`, `src/mcp.rs`, `src/cli/mod.rs`, `src/main.rs` | M |
| **R-INT-2** | **`connect codex` / MCP polish** | Respeitar `CODEX_HOME`; opção `--headless`, `--dry-run`, `mcp --print-config codex|vovy`; adicionar `instructions` e `annotations` (`readOnlyHint` em observe/status/resume; `destructiveHint` em act) no servidor MCP | `src/connect/mod.rs`, `src/mcp.rs`, `src/cli/mod.rs` | S |
| **R-UI-4** | **Tela de Integrações** | Cartões Codex Desktop (status lido de `config.toml`, instalar/atualizar/remover com backup + `toml_edit`, lembrete de restart/nova thread), Vovy (URL+token do `mcp-http`, passo a passo), Claude Code/OpenCode/Cursor, uplinks ACP; botão “testar ferramentas MCP” | `crates/ripcord-app`, `src/connect`, `src/mcp_http` | M |
| **R-HUD-1** | **Task Pill + Notice Pill + launcher ancorado** | Evoluir overlay nativo: pill de tarefa com título de trabalho (animação discreta, respeita reduced-motion), spinner, subtarefa; pill de aviso/bloqueio com motivo + ações; opção de composer flutuante com regras de teclado; ancoragem opcional à janela/HUD | `src/overlay/{win32,render,layout,mod}.rs` | M |
| **R-SAF-1** | **Verdict/Notice + motivo no bloqueio** | Registrar e mostrar por que uma ação foi bloqueada/interrompida (política, foco, elevação, take-over, timeout), com “Mostrar/Dispensar”; gravar no journal/histórico | `src/control/{gate,owner}`, `src/overlay`, `src/telemetry` | S |

### P1 — Em seguida (paridade de experiência e profundidade)

| ID | Item | Descrição | Onde |
| --- | --- | --- | --- |
| **R-TSK-1** | Task store local | SQLite (`tasks.sqlite3` em `~/.config/ripcord/` ou `%APPDATA%`): tarefas visíveis/ocultas, subtarefas (`parent_id`), título/pedido, estado `queued/active/done/paused/blocked`, motivo, timestamps, arquivos revisionados com referências, outbox/pending crash-safe | `src/tasks/` (novo), `rusqlite`/`sqlite` crate |
| **R-TSK-2** | Journal + histórico | Registro por passo (observação, resumo de decisão, comandos, resultados, vereditos, citações a task/file); retenção configurável (default 7 dias); export JSON/MD; criptografia em repouso opcional via DPAPI/keystore; redação de segredos | `src/telemetry/history.rs`, `src/tasks/` |
| **R-TSK-3** | Auto-pause/resume | Crash/quit deixam tarefa `paused` com nota; retomar só por ação explícita; limites de snapshot/bootstrap | `src/control/`, `src/daemon/` |
| **R-UI-5** | Telas Tarefas/Histórico | Lista de tarefas com subtarefas expansíveis, timeline de passos, screenshots retidas com opção de privacidade, filtros (status/app/modelo), exportar/apagar, retenção | `crates/ripcord-app/pages/tasks` |
| **R-UI-6** | Editor de memória | Listar/adicionar/editar/esquecer/buscar, perfis, importar/exportar, revisão; memória ligada a tarefas | `crates/ripcord-app/pages/memory` |
| **R-VOX-2** | Voz ponta a ponta | Verificar/completar `openai-realtime` em `models/` (Hoje há `openai-realtime` no catálogo, default `wss://api.openai.com/v1/realtime`), TTS/earcons próprios sintetizados, medidor de microfone, troca de dispositivo, avisos de saúde | `src/models/`, `src/audio/`, `crates/ripcord-app` |
| **R-VOX-3** | Steering | Inserir texto/voz em tarefa em andamento (“interromper para instrução”), cancelar plano atual sem parar tudo | `src/daemon/`, `src/control/`, `src/host/` |
| **R-SAF-2** | Auto-review opcional | Pré-checagem de lote de ações de risco configurável (off / regras locais / LLM decider), **nunca** substituindo o `Confirm` local | `src/control/gate.rs`, `src/models/decider/` |
| **R-SAF-3** | Revisão no meio da tarefa | Primitiva `request_review(ponto, timeout_ms)` cancelável, com pausa e retomada (como o `confirm` do Skydive) | `src/control/owner/review.rs`, `mcp.rs` |
| **R-SAF-4** | Máscara de apps sensíveis | Detectar gerenciadores de senha, janelas privadas/incognito, tela segura UAC e excluir/avisar na captura (Win/macOS/Linux) | `src/desktop/`, `src/frame.rs` |
| **R-SAF-5** | UIA / árvore de acessibilidade | Leitor opcional da árvore UIA no Windows (e AX no macOS) como contexto extra de grounding, além de pixels | `src/desktop/win32/` |
| **R-INT-3** | Shell integration Windows | Tray completo (abrir GUI, mostrar/ocultar HUD, iniciar/parar voz, gravar, configurações, sair), Jump List, atalho de menu Iniciar, protocolo `ripcord://` validado; **sem** sequestrar tecla Copilot | `src/tray/win32.rs`, `crates/ripcord-app`, instalador |
| **R-POL-1** | i18n + acessibilidade | Traduzir todas as strings novas da GUI nos 7 locales; navegação por teclado, nomes de leitor de tela, alto contraste, reduced-motion | `src/i18n/`, `crates/ripcord-app` |
| **R-POL-2** | Medidor de custo/orçamento | Exibir custo estimado da sessão no HUD/GUI, alertar perto do `max_session_micro_usd` | `src/telemetry/pricing.rs`, HUD/GUI |
| **R-INT-4** | Assinatura/actualização | Assinar binários Windows (Authenticode) e verificação de update só por notificação/checksum | CI/release |

### P2 — Depois

| ID | Item | Descrição |
| --- | --- | --- |
| **R-TSK-4** | Notas/arquivos por tarefa + canvas persistente | VFS simples (`notes.md` por tarefa, patches) e anotações persistentes exportáveis (`ripcordcanvas.json`) |
| **R-TSK-5** | Memória ↔ tarefas com busca | Índice FTS e escopos (global/perfil/tarefa), import/export |
| **R-DSP-1** | Multi-monitor “follow pointer” | Stream de todos os monitores com thumbnails e troca de visão principal (captura/overlay); hoje `monitor_id` é único |
| **R-UI-7** | Galeria de gravações | Start/stop, escolher pasta, incluir microfone/HUD, abrir no Explorer |
| **R-DIAG-1** | Bundle de diagnóstico/feedback | Exportar zip sanitizado (`doctor --json` + logs + ID da sessão), link para issue no GitHub |
| **R-WIN-1** | Agendamento/watch | Tarefas agendadas/periódicas usando o task store e o `watch` existente |
| **R-PLAT-1** | Hotkey broker | Registro de atalhos entre Ripcord/Vovy/outros apps para evitar conflito silencioso |
| **R-POL-3** | Galeria/skins próprios | Novos skins de companion originais (sem arte do Skydive/Vovy) e tons de earcons sintetizados |

---

## 4. O que **não** fazer (limites legais/técnicos)

- **Não copiar** código, XAML, textos, ícones, vídeos, sons, cores ou marca do Skydive/ChatGPT/Vovy/OpenSkydive. O Ripcord mantém sua própria identidade (laranja/`Ripcord`, arte e copy próprios).
- **Não imitar o Skydive** (pipe `codex-skydive-*`, gate `codex-app-skydive`, alias/UIAccess, `https+skydive-v1://`/RTC, `rtc_reservation`): é superfície fechada com entitlement server-side; tentar burlar é tampering/ToS. Use MCP público do Codex/ChatGPT + daemon Ripcord.
- **Não extrair/proxear tokens** do ChatGPT/Codex/Vovy nem interceptar tráfego autenticado para “usar a conta” fora do MCP/ACP suportado.
- **Não quebrar o núcleo Rust:** GUI e bridge são crates/subcomandos Rust; sem Electron/Node no caminho do Ripcord.
- **Não perder as garantias atuais:** `Confirm` local nunca aprovado por MCP/Vovy/Codex; aprovações e credenciais nunca cruzam o IPC fechado do daemon; single-writer (`DesktopClaim`) permanece.

---

## 5. Roadmap sugerido e critérios de aceite

| Fase | Conteúdo | Critério de pronto |
| --- | --- | --- |
| **0. Base de integração** (1–3 dias) | `connect codex` respeita `CODEX_HOME` + `--headless`/`--dry-run`; `mcp.rs` com `instructions` + `annotations`; testes em `CODEX_HOME` temporário | Agente ChatGPT/Codex lista e chama as 6 tools; `ripcord connect codex` preserva tabelas e comentários; 1054+ testes verdes |
| **1. Ponte HTTP** (3–5 dias) | `ripcord mcp-http` loopback + Bearer + `401/403` p/ Vovy + `tools/list/call` + auditoria + `ripcord_ui_open`; card/instruções Vovy | Adicionar `http://127.0.0.1:<port>/mcp` no Vovy → pede chave → conecta → `ripcord_desktop_observe/act` funcionam com `Confirm` local |
| **2. GUI essencial** (1–2 semanas) | `crates/ripcord-app` (egui): shell/status/STOP + Provedores + Modelos/Rotas + Credenciais + Config TOML + onboarding/diagnóstico + Integrações (Codex/Vovy) | Usuário troca provedor, busca/escolhe modelo, testa, muda rota e vê `doctor` sem editar TOML; segredos nunca em log/argv/IPC |
| **3. Voz/HUD/Tarefas** (2–3 semanas) | Hotkey global/PTT, Task Pill/Notice Pill, central de permissões, task store + journal + telas Tarefas/Histórico, auto-pause/resume, Notice/verdict | Paridade de UX com Skydive nos fluxos principais + vantagens Ripcord (qualquer modelo, local-first, Linux) |
| **4. Polimento** | i18n 7 locales, a11y, UIA, máscara de apps sensíveis, multi-monitor, assinatura Windows, documentação | Release `ripcord-app` + `ripcord mcp-http`; suíte completa + testes E2E no Windows real |

**Métricas de sucesso:** (1) configurar um provedor/modelo do zero leva < 2 min na GUI; (2) agente ChatGPT/Codex executa uma tarefa real via `ripcord mcp` sem API key no Ripcord; (3) Vovy conecta no bridge e chama ferramentas do Ripcord sem alterar o Vovy; (4) `Confirm` local nunca aprovado por cliente externo; (5) binário principal `ripcord` continua ~10–15 MB e Rust puro.

**Status em 20/12/2026:** Fases 0, 1 e 2 (MVP) implementadas e testadas no fork:
- **Fase 0/1:** `src/connect/mod.rs`, `src/mcp.rs`, `src/mcp_http.rs`, `src/cli/`, `src/main.rs` — R-INT-2 concluído; R-INT-1 concluído no transporte (loopback + Bearer + `401` sem OAuth + sessões + `instructions`/`annotations` + `session_stop` preemptivo; `GET` = `405`, sem SSE; auditoria de execução pelo ledger do daemon). Sondas ao vivo: probe estilo Vovy (401 sem chave → 200 com chave → `tools/list`/`tools/call`) e Codex `app-server` via HTTP com `bearer_token_env_var` em `CODEX_HOME` temporário (6 ferramentas).
- **Fase 2 (GUI MVP):** `crates/ripcord-app/` (eframe/egui 0.33) com Visão geral/STOP, Provedores, Modelos & Rotas, Credenciais, Controle, Voz & HUD, Atividade, Memória, Integrações (4 hosts + ponte Vovy `mcp-http`), Diagnóstico e Config TOML; `ripcord::models::discover_models`, `persist::save_control_settings`/`save_ui_settings`; testes do crate e smoke interativo no Windows (página 03). R-UI-1/R-UI-2/R-INT-1/2 e o básico de R-UI-4/R-INT-3 estão cobertos; R-UI-3 (wizard), R-VOX-1/2, R-HUD-1, R-TSK-1..3, R-SAF-1..5 e polimento (R-POL-1..3) seguem pendentes.
- **Captura de janela + modo observação (20/12/2026):** novo `ripcord mcp --observe-only` / `mcp-http --observe-only` (não disputa `runtime.lock`, só ferramentas de leitura), ferramenta MCP `window_observe` (snapshot JPEG de uma única janela autorizada pelo usuário na GUI → página **Captura de janela**) + `window_list_authorized`, e recusa `-32003` para janela não autorizada. Isso resolve o conflito diagnosticado: `ripcord mcp --headless` normal falha com `ClaimError::Busy` quando uma ponte `mcp-http` standalone (sem daemon) segura `runtime.lock`; com daemon residente os dois compartilham via IPC. Prova local validada com clientes Node.js independentes (STDIO e HTTP); caminho oficial para o chat do Dot (Secure MCP Tunnel/plugin custom) documentado sem declarar integração — página 05.
- **Pendências menores:** ferramentas MCP `ripcord_ui_open`/`ripcord_doctor`, novo release/tag com o binário `ripcord-app` + `mcp-http` + captura de janela e atualização dos workflows (escopo `workflow` no `gh`). Detalhes exatos nas páginas 03, 04 e 05.

---

## 6. Rastreabilidade (achado → ação)

| Achado do estudo | Ação no Ripcord |
| --- | --- |
| Skydive tem composer/task pill/notice pill/onboarding visual (09 §4) | R-UI-1..3, R-HUD-1, R-SAF-1 |
| Skydive usa conta ChatGPT via Codex app-server e modelo fixo `sd-fast` (08, 09) | R-INT-2, Opção A (página 04): agente da conta como cérebro via MCP; Ripcord mantém escolha de qualquer modelo |
| Codex Desktop aceita MCP stdio e compartilha `~/.codex/config.toml`; prova ao vivo das 6 tools (10) | R-INT-2 + instruções MCP; `ripcord connect codex` respeitar `CODEX_HOME` |
| Vovy só aceita MCP HTTP loopback/HTTPS e pede chave em `401/403` (06, 08, 10) | R-INT-1 `ripcord mcp-http` com `401/403` sem OAuth, Bearer e Streamable HTTP |
| Skydive tem hotkey global testada `Ctrl+Shift+Space`; Vovy usa o mesmo atalho (08, 09) | R-VOX-1: hotkey capturável + teste + conflito; default sugerido `Ctrl+Alt+Space` |
| Skydive task store/journal/TTL 7 dias (09) | R-TSK-1/2/3, R-UI-5 |
| Skydive Guardian/confirm/Notice/auto-pause (09) | R-SAF-1/2/3, R-TSK-3 |
| Skydive permissões no onboarding e feedback com ID de sessão (09) | R-UI-3, R-DIAG-1 |
| Host usa pipe autenticado com bootstrap `{home, token}`, catálogo de settings e âncora medida (08) | Reaproveitar padrões em Rust: UI↔daemon já tem pipe SID-locked; settings catalog e anchor para HUD/launcher (R-UI-1, R-HUD-1) |
| CUA do Codex expõe UIA/`@oai/sky` e aprovação por app (08, 10) | R-SAF-4/5: UIA opcional + lista de apps permitidos; sem depender do binário proprietário |
| Vovy tem gates de privacidade, memória SQLite FTS5, crews/cron (06) | R-SAF-4, R-TSK-5, R-WIN-1 (ideias de comportamento, código próprio) |
