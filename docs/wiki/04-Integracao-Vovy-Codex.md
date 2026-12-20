# 04 — Integração com Vovy e com o agente ChatGPT/Codex (sem modificar nenhum dos dois)

**Pergunta do usuário:** *“Dá para integrar o nosso aplicativo dentro do ChatGPT/Codex (o ‘DOT’/agente da conta ChatGPT) e fazer a ligação usando a nossa conta ChatGPT, para o agente se conectar no nosso aplicativo e mexer no computador como se fosse o Skydive — só que usando o Ripcord como mãos — em vez de depender de provedores externos com API key? E o aplicativo de interface funcionar junto com o Vovy, sem mudar nada e mantendo o nosso código em Rust?”*

**Resposta curta: sim — e o caminho principal já foi provado ao vivo, sem API key externa e sem alterar o app.**

1. **ChatGPT/Codex Desktop (agente da conta do usuário) → Ripcord como mãos (Opção A, funciona hoje):** o app ChatGPT/Codex Desktop compartilha `%USERPROFILE%\.codex\config.toml` com o Codex CLI e aceita servidores MCP locais (stdio) em **Configurações → MCP servers → Add server** (ou via `ripcord connect codex`). Registrando `ripcord mcp`, o agente logado na **conta ChatGPT** chama as 6 ferramentas do Ripcord (`desktop_observe`, `desktop_act`, `overlay_annotate`, `session_status`, `session_resume`, `session_stop`). O raciocínio continua sendo o do agente ChatGPT/Codex da conta; o Ripcord executa captura, input, HUD e a trava `Confirm` local em Rust. **Isso foi testado em perfil `CODEX_HOME` isolado:** `codex.exe app-server` → `mcpServerStatus/list` retornou `ripcord` v0.4.1 com as 6 ferramentas, sem login/API key para iniciar/listar o MCP.
2. **Vovy como cérebro/interface → Ripcord como mãos (Opção B, pequeno trabalho em Rust):** adicionar o subcomando **`ripcord mcp-http`** (servidor MCP **Streamable HTTP** em loopback `127.0.0.1`, com Bearer token). O Vovy já aceita “custom MCP server” por URL `http://127.0.0.1:<porta>/mcp`, inclusive pedindo chave estática quando recebe `401/403`; o usuário só adiciona a URL + chave em Vovy → Connections, sem alterar o Vovy. O mesmo endpoint pode ser usado pelo Codex/outros clientes que prefiram HTTP.

> **Nota (20/12/2026):** se o bridge `mcp-http` subir pela GUI **sem daemon**, ele ocupa `~/.config/ripcord/run/runtime.lock` e um `ripcord mcp` normal (stdio) falha com `Another acting Ripcord process already holds runtime.lock` — use o daemon residente (compartilha via IPC) ou `--observe-only` (leitura, sem trava; ver página 05). O caminho oficial para levar ferramentas locais ao chat do Dot (Secure MCP Tunnel + plugin custom) está documentado na página 05, sem integração declarada.

> **Limite importante:** o Ripcord **não** contém chaves da OpenAI nem imita tokens/pipe do Skydive. A conta ChatGPT/Codex continua autenticada pelo app oficial; o Ripcord só fornece ferramentas locais via MCP. Não há bypass de autenticação, assinatura, entitlement ou limites de plano. O Skydive é um companheiro separado, fechado, liberado por gate/entitlement no servidor — imitá-lo exigiria falsificar identidade de pacote, burlar gate e reimplementar RTC proprietário; isso está **fora de escopo** (detalhes na Parte C).

---

## Parte A — Vovy 0.7.2 como cérebro/interface (zero alterações no Vovy)

### A.1 O que o Vovy suporta (confirmado no `app.asar`)

- Vovy tem cliente MCP embutido (`StreamableHTTPClientTransport`, descoberta OAuth) e UI de **Connectors** com “adicionar servidor personalizado por URL”.
- `addCustomServer` (`out/main/index.js` ~72060–72150) aceita **somente** `https://…` ou `http://` em **loopback** (`127.0.0.1`, `localhost`, `[::1]`), rejeita `command`/`args` (stdio) e rejeita caminhos que pareçam segredo. Ou seja: o Vovy **fala HTTP com o servidor**; não executa comandos stdio.
- Fluxo de sondagem do Vovy (`probeServer` ~71955–71967 + `addCustomServer` ~72060–72150):
  1. tenta descoberta OAuth;
  2. se não houver OAuth, faz um `initialize` MCP **sem autenticação** (`mcpProbe` ~61479–61491, protocolo `2025-11-25`):
     - resposta **401/403** ⇒ modo “key”: Vovy pede uma chave ao usuário e a envia como `Authorization: Bearer <chave>` em todas as requisições (guardada selada via `safeStorage`/DPAPI);
     - resposta **200** ⇒ modo “open” (sem chave);
     - sem resposta MCP ⇒ “unreachable”.
  3. `checkServerHost` permite loopback e bloqueia IPs privados não-loopback; redirecionamentos são bloqueados; o fetch verificado recheca o destino.
- O agente do Vovy (Loop/chat/voz) pode usar as ferramentas dos conectores; servidores customizados aparecem na lista de conectores e passam pelas travas locais de escrita/descrição não confiável do Vovy.

### A.2 Arquitetura da ponte Rust `ripcord mcp-http`

```
┌──────────────────────────── Vovy 0.7.2 (inalterado) ────────────────────────────┐
│  Loop / voz / agente (modelo da conta Vovy)                                      │
│       │ tool calls do connector "Ripcord"                                        │
│  ConnectorHost ──StreamableHTTPClientTransport──► http://127.0.0.1:<porta>/mcp   │
└──────────────────────────────────────┬───────────────────────────────────────────┘
                                       │ MCP Streamable HTTP (JSON-RPC 2.0), Bearer
┌──────────────────────────────────────▼───────────────────────────────────────────┐
│ ripcord mcp-http (Rust — novo subcomando em src/mcp_http.rs)                    │
│  • POST /mcp: initialize/ping/tools/list/tools/call • DELETE sessão • GET = 405  │
│  • bind 127.0.0.1 (nunca 0.0.0.0)  • Bearer token (32 bytes)  • Host/Origin check│
│  • mesmo dispatch/Host de src/mcp.rs; anexa ao daemon via IpcHost::attach        │
└──────────────────────────────────────┬───────────────────────────────────────────┘
                                       │ \\.\pipe\ripcord-ipc-<user> (BE u32 + MessagePack)
┌──────────────────────────────────────▼───────────────────────────────────────────┐
│ ripcord daemon (Rust, inalterado no núcleo)                                      │
│  controle/safety gate, captura Win32, input, HUD, Confirm local, memória         │
└──────────────────────────────────────────────────────────────────────────────────┘
```

**Por que subcomando no crate principal?** Reutiliza `src/mcp.rs` (mesmas 6 ferramentas/erros), `Host`/`IpcHost` e as regras de single-writer (`DesktopClaim`) sem duplicar lógica nem alterar o IPC fechado do daemon. Um processo `ripcord mcp-http` é apenas mais um cliente do daemon (como `ripcord mcp`), não um segundo dono do desktop.

### A.3 Especificação de `ripcord mcp-http`

**CLI implementada (Phases 0–1):**
```text
ripcord mcp-http [--bind 127.0.0.1] [--port 47825|0] [--token-file <path>] [--port-file <path>] [--headless] [--config <TOML>]
ripcord mcp --print-config [opencode|codex|claude-code|cursor|vovy]
```

- **Bind:** sempre loopback (`127.0.0.1`/`localhost` ou `::1`); qualquer outro endereço é recusado com erro antes de abrir o socket. Porta padrão `47825`; `0` escolhe porta efêmera.
- **Porta/token:** o token padrão fica em `~/.config/ripcord/mcp-http.token` (sobrescrito por `--token-file`), criado com permissão do dono (`0600` em Unix; DACL restrita ao SID do usuário via `icacls` no Windows). São 32 bytes aleatórios do CSPRNG do SO em hex (64 caracteres), comparação em tempo constante; um arquivo existente com menos de 32 caracteres é rejeitado. `--port-file <path>` grava `{pid, host, port, token_file}` em JSON ao subir. `ripcord mcp --print-config vovy` imprime um bloco auxiliar com URL, `token_file` e comando de start.
- **Auth:** exige `Authorization: Bearer <token>` em toda requisição; sem token ou com token errado → `401` JSON **sem** `WWW-Authenticate`/metadata OAuth (para o Vovy permanecer em modo “key” e não tentar OAuth).
- **Host/Origin:** aceita somente `Host` loopback na porta correta; rejeita `Origin` de browser (ausente ou loopback próprio); sem CORS wildcard; sem redirects; corpo máximo de 16 MiB.
- **HTTP MCP Streamable:** `POST /mcp` com `Content-Type: application/json`; responde JSON único por requisição (ou array em batch) e `202 Accepted` sem corpo para notificações. `initialize` cria uma sessão e devolve `Mcp-Session-Id`; requisições seguintes com esse header reutilizam o estado de observação da sessão (sem header, usa uma sessão padrão compartilhada). `DELETE /mcp` descarta a sessão (ou `204` se não houver header). `GET /mcp` retorna `405` com `Allow: POST, DELETE` (SSE não é oferecido; o cliente Streamable HTTP do Vovy aceita `405`). Protocolos aceitos no `initialize`: `2024-11-05`, `2025-03-26`, `2025-06-18`, `2025-11-25` (default `2025-11-25`); o header `MCP-Protocol-Version` não é validado.
- **Métodos:** `initialize` (retorna `capabilities.tools.listChanged=false`, `serverInfo{name:"ripcord",version}`, e `instructions` curtas: observar antes de agir, passar envelope, coordenadas normalizadas, `Confirm` é local), `notifications/initialized` (202), `ping`, `tools/list` (mesmas 6 ferramentas + anotações MCP), `tools/call` (mesmo dispatch/erros `-32001/-32002/-32602`). Requisições com método desconhecido recebem `-32601`; JSON inválido recebe `-32700`.
- **Anotações MCP das ferramentas:** `desktop_observe`, `session_status` e `session_resume` têm `readOnlyHint:true`, `destructiveHint:false`, `idempotentHint:true`, `openWorldHint:false`; `desktop_act` e `session_stop` têm `destructiveHint:true` (`desktop_act`: `readOnlyHint:false`, `idempotentHint:false`; `session_stop`: `idempotentHint:true`); `overlay_annotate` não é destrutiva (`readOnlyHint:false`, `destructiveHint:false`). As mesmas anotações e `instructions` valem no `ripcord mcp` stdio.
- **Concorrência/ordem:** `session_stop` é processado sem esperar o lock da sessão (caminho stateless), então preempta um `desktop_observe`/`desktop_act` lento pendente; demais chamadas da mesma sessão continuam serializadas e o daemon/single-writer segue valendo (`Busy`).
- **Log/auditoria:** o transporte não grava token, corpo JSON-RPC nem screenshots em log (só a linha de escuta em stderr e `tracing::debug` em erro de conexão). O histórico de execuções continua no ledger de telemetria do daemon (`telemetry/history`, metadados sem payload); não há arquivo de auditoria HTTP separado nesta fase.

**Ferramentas expostas:** as 6 do `ripcord mcp` (`desktop_observe`, `desktop_act`, `overlay_annotate`, `session_status`, `session_resume`, `session_stop`) + opcionalmente ferramentas de integração:
- `ripcord_ui_open(page)` → abre/foca `ripcord-app` (páginas permitidas: `providers`, `models`, `voice`, `tasks`, `memory`, `integrations`, `doctor`);
- `ripcord_doctor()` → `doctor --json` sanitizado;
- `ripcord_config_snapshot()` / `ripcord_provider_list()` → leitura sanitizada (sem segredos) para a UI/Vovy exibir estado.

> Ferramentas de escrita de configuração via Vovy/MCP só devem existir se o usuário quiser; qualquer ferramenta de escrita entra como `destructiveHint`/aprovação do Vovy e continua sujeita às regras locais do Ripcord. O núcleo de controle do desktop não muda.

### A.4 Passo a passo no Vovy (sem mudar nada nele)

1. Rodar `ripcord daemon` e `ripcord mcp-http --port 47825` — ou, sem terminal, abrir `ripcord-app` → **Integrações** → cartão **Ponte MCP HTTP** → **Iniciar ponte** (e **Copiar URL**/**Copiar token**). `ripcord mcp --print-config vovy` mostra URL, caminho do token e comando de start.
2. Abrir Vovy → Connections/Connectors → adicionar servidor personalizado:
   - URL: `http://127.0.0.1:47825/mcp`
   - Nome: `Ripcord`
   - Chave: colar o token do arquivo `~/.config/ripcord/mcp-http.token` (o Vovy sonda sem chave, recebe `401` sem `WWW-Authenticate`, pede a chave e valida o `initialize` autenticado com `200`).
3. O Vovy cria o conector “Ripcord” e lista as ferramentas (com namespace do conector). 
4. Pedir ao agente do Vovy (voz/texto): *“Use o Ripcord para observar a tela e clicar no botão X”*. O cérebro é o modelo da conta Vovy; captura/input/HUD/`Confirm` são do Ripcord local. O gate `Confirm` do Ripcord não pode ser aprovado pelo Vovy/MCP.
5. Para configuração: *“Abra as configurações do Ripcord”* → `ripcord_ui_open` → `ripcord-app` (Rust) na página pedida.

### A.5 Coexistência e conflitos

- **Single actuator:** só um dos stack (Ripcord daemon, Vovy computer-use ou Skydive) deve dirigir o desktop por vez. O Ripcord já tem `DesktopClaim`; se outro estiver ativo, o bridge deve reportar `Busy`/erro claro, não disputar input.
- **Hotkey:** Vovy usa `Ctrl+Shift+Space` (global) e PTT Right Ctrl; o Skydive testado também usa `Ctrl+Shift+Space`. O Ripcord deve **detectar conflito** e sugerir/atribuir outro atalho de launcher (ex.: `Ctrl+Alt+Space`) ou o usuário escolhe; não registrar silenciosamente um atalho já ocupado.
- **Overlays:** HUD do Ripcord continua excluído da própria captura; evitar dois overlays always-on-top no mesmo canto (respeitar âncora escolhida e permitir ocultar HUD).
- **Sem segredos compartilhados:** Ripcord usa seu próprio `~/.config/ripcord/` e token do bridge; nunca lê `vovy-desktop.json`/DPAPI do Vovy. O Vovy guarda a chave do bridge no `safeStorage` dele.

---

## Parte B — Agente ChatGPT/Codex da conta do usuário como cérebro (Ripcord como mãos)

### B.1 Como o app ChatGPT/Codex Desktop funciona (confirmado)

- Instalado em `C:\Program Files\WindowsApps\OpenAI.Codex_26.1215.5372.0_x64__2p2nqsd0c76g0` (pacote MSIX `OpenAI.Codex`, exibido como **ChatGPT**, app `26.1215.41732`; `codex-cli 0.179.0-alpha.5.1`).
- É um shell Chromium customizado (“Owl”, `ChatGPT.exe` 5,1 MB + `chrome.dll` 343 MB) que carrega `resources\app.asar` (processo principal: `.vite/build/early-bootstrap.js`) e `resources\webview.asar` (SPA React). O backend do agente é o **`resources\codex.exe app-server`**, filho via **JSON-RPC/JSONL em stdio** (`-c features.code_mode_host=true app-server …`), com `CODEX_HOME = env ?? ~/.codex`.
- O app desktop, o Codex CLI e a extensão IDE **compartilham `~/.codex/config.toml`**. O próprio Computer Use nativo do Codex é entregue por servidores MCP stdio (`node_repl`, `cua_repl` → `@oai/sky` → `codex-computer-use.exe`), e o app tem a UI oficial **Settings → MCP servers → Add server** (STDIO ou Streamable HTTP), que grava `mcp_servers.<nome>` via `config/batchWrite` preservando outras entradas.
- **Prova ao vivo (perfil isolado, sem tocar no `~/.codex` real):** com `CODEX_HOME` temporário contendo `[mcp_servers.ripcord] command='…\Ripcord\target\release\ripcord.exe' args=["mcp","--headless"]`, o `codex.exe app-server` respondeu `initialize` e `mcpServerStatus/list` com o servidor **`ripcord` v0.4.1 e as 6 ferramentas**. Nenhum login ChatGPT/API key foi usado para iniciar/listar o MCP; a autenticação da conta continua no app.
- O `ripcord connect codex` escreve `[mcp_servers.ripcord] command="<exe>" args=["mcp"]` com `toml_edit`, é idempotente e preserva outras tabelas. **Melhorias já implementadas:** respeita `CODEX_HOME` quando definido e não vazio (senão `~/.codex/config.toml`), aceita `--headless` (grava `args=["mcp","--headless"]`), `--dry-run` (informa `path`/`changed`/`outcome` sem escrever) e `disconnect codex` remove tanto `["mcp"]` quanto `["mcp","--headless"]`; `ripcord mcp --print-config codex` imprime o bloco TOML com `startup_timeout_sec`/`tool_timeout_sec`. Na GUI (`ripcord-app` → **Integrações**) o cartão Codex mostra caminho/status, botões Conectar/Desconectar com backup automático, opção headless, bloco TOML para copiar e lembrete de reiniciar/nova thread; o cartão também cobre Claude Code, OpenCode e Cursor.

### B.2 Opção A (recomendada — funciona hoje): registrar `ripcord mcp`

**Configuração recomendada** (via Settings UI, `ripcord connect codex`, ou append no `~/.codex/config.toml`):
```toml
[mcp_servers.ripcord]
command = 'C:\Users\kelve\Documents\Antigravity\Ripcord\target\release\ripcord.exe'
args = ["mcp"]                 # ou ["mcp", "--headless"] para modo silencioso
startup_timeout_sec = 30
tool_timeout_sec = 120
enabled = true
# default_tools_approval_mode = "prompt"   # manter aprovação no Codex além do gate local
```
- **`args = ["mcp"]` vs `["mcp", "--headless"]`:**
  - `["mcp"]`: sobe o overlay/HUD nativo no processo MCP — `overlay_annotate` aparece, botão/HUD e o cartão de **`Confirm` local** funcionam. Para ficar discreto, usar `[ui] hud_style = "tray_only"` (ou pill pequeno) no `ripcord.toml`.
  - `["mcp","--headless"]`: sem HUD/tray e com `NoopOverlay`; anotações não aparecem e o cartão de `Confirm` não pode ser exibido — validar o comportamento de ações de risco antes de confiar só no modo headless.
- **Passos no app:** Settings → MCP servers → Add server → “Connect to a custom MCP” → nome `ripcord` → STDIO → command `...\ripcord.exe` → args `mcp` → Save → **Restart**/nova thread. No compositor, `/mcp` deve listar `ripcord` e suas 6 ferramentas.
- **Coexistência com o Computer Use nativo:** o modelo pode preferir os plugins nativos `computer-use`/`unified-computer-use` (`node_repl`/`@oai/sky`). Para o Ripcord ser o executor principal, o usuário pode desativar esses plugins nas configurações (o app preserva `plugins.<id>.enabled=false`); não fazer isso por script sem pedir.
- **Aprovação:** deixar `default_tools_approval_mode = "prompt"` (ou `writes`) para o Codex pedir aprovação no chat **além** do `Confirm` local do Ripcord. `approve`/`auto` removem a aprovação do lado Codex — só usar se o usuário confiar apenas no gate local.
- **Instruções/anotações MCP (implementadas):** o `initialize` devolve `instructions` curtas (observar primeiro, passar o envelope, coordenadas normalizadas, `Confirm` é local, use `session_stop`) e as ferramentas trazem `annotations` (`readOnlyHint: true` para `desktop_observe`/`session_status`/`session_resume`; `destructiveHint: true` para `desktop_act`/`session_stop`; `overlay_annotate` não destrutiva). Ajuda o modelo a escolher bem e o modo `writes` do Codex a classificar corretamente.
- **Limitações:** só alcança o agente de threads do Codex/ChatGPT (não o loop de voz RTC do Skydive); superfície de 6 ferramentas de pixel/envelope; threads já abertas antes do registro precisam de nova thread/restart; ferramentas de risco continuam dependendo do `Confirm` local (não aprovar pelo chat).

### B.3 Opção B (ponte HTTP): `ripcord mcp-http`

Útil para o **Vovy** (obrigatório, pois ele só fala HTTP) e opcionalmente para o Codex/outros clientes:
```toml
[mcp_servers.ripcord]
url = "http://127.0.0.1:47825/mcp"
bearer_token_env_var = "RIPCORD_MCP_TOKEN"
# ou http_headers_helper = '...\ripcord.exe mcp-http-header'  # imprime {"Authorization":"Bearer …"}
# ou http_headers = { Authorization = "Bearer …" }            # texto plano em config.toml (evitar)
startup_timeout_sec = 30
tool_timeout_sec = 120
```
O Codex aceita `url` + `bearer_token_env_var`/`http_headers_helper`/`http_headers` e transporte Streamable HTTP (confirmado no schema/UI/docs do app). A mesma instância `ripcord mcp-http` atende Vovy e Codex simultaneamente (single-writer do daemon garante a serialização).

**Prova ao vivo (20/12/2026, perfil `CODEX_HOME` temporário):** com `mcp-http --port 0` (token em arquivo privado) e `[mcp_servers.ripcord] url="http://127.0.0.1:<porta>/mcp" bearer_token_env_var="RIPCORD_MCP_TOKEN"`, o `codex.exe app-server` respondeu `mcpServerStatus/list` com `ripcord` v0.4.1, `authStatus: "bearerToken"`, `httpOrigin` correto e as 6 ferramentas com `annotations` — sem tocar no `~/.codex` real. O probe sem chave recebe `401` sem `WWW-Authenticate`; o `initialize` autenticado devolve `protocolVersion: 2025-11-25`, `instructions` e `Mcp-Session-Id`; `notifications/initialized` → `202`; `GET /mcp` → `405`; `session_stop` encerra a sessão. `http_headers_helper` não foi implementado (não é necessário com `bearer_token_env_var`; o token do arquivo pode ser exportado para essa variável).

### B.4 Outras opções (ranqueadas)

| Rank | Opção | O que é | Prós | Contras / bloqueios | Esforço |
|---|---|---|---|---|---|
| **1** | **A. `[mcp_servers.ripcord]` stdio** | Registrar `ripcord mcp` no Codex/ChatGPT Desktop | Já existe; **provado ao vivo**; usa a conta ChatGPT como cérebro; sem API key; compartilhado por Desktop/CLI/IDE; doc oficial; aprovação por tool | Só threads do agente Codex; 6 tools de pixel; `--headless` perde HUD/Confirm; conflita com plugins CUA nativos se não desativar; falta `instructions`/annotations e `connect` ignorar `CODEX_HOME` | **S** |
| **2** | **B. `ripcord mcp-http` loopback** | Subcomando MCP Streamable HTTP + Bearer | Funciona no **Vovy sem alterar** e no Codex por HTTP; token-gated; multi-cliente; reusa `mcp.rs` | Implementar HTTP/SSE/sessão, ACL/token, Origin/Host; nova superfície local | **M** |
| **3** | **D. Uplink Codex já existente** (`CodexAppServer`/ACP) | Ripcord já chama `codex app-server`/ACP como *brain* para jobs de texto | Usa login ChatGPT; zero trabalho de auth; complementa A/B | **Não** dá ferramentas de desktop do Ripcord ao Codex (só texto); `codex-acp` não está instalado aqui | S–M |
| **4** | **C. Proxy OpenAI-compatible/base URL** | Fazer o Codex/ChatGPT usar um endpoint local que injeta ferramentas do Ripcord | Em tese controlaria o loop | Auth da conta ChatGPT é presa ao provider `openai`/backend ChatGPT; proxying/interceptar tráfego autenticado é risco de credencial/ToS; MCP é o ponto de extensão suportado | M–L, **não recomendado** |
| **5** | **E. Imitar Skydive (pipe/RTC)** | Fazer o Ripcord se passar pelo executor `Skydive.exe` | Nenhum ganho legítimo | Gate Statsig `codex-app-skydive`, entitlement/verificação server-side, alias MSIX assinado/UIAccess, RTC proprietário `https+skydive-v1://chatgpt.com/realtime/sd`; exigiria spoof de pacote/token → tampering/ToS | **excluído** |

### B.5 O que o Skydive realmente é (por que não imitar)

- `resources\skydive\Skydive.exe` (13,4 MB, Swift + WinUI 3) + `SkydiveRTC.dll` (10,5 MB, WebRTC nativo) + XAML/mídia; é um companheiro separado dentro do MSIX `OpenAI.Codex`, não um plugin MCP.
- O host só o lança quando o gate **`codex-app-skydive`** (Statsig, com identidade `userID` + `account_id` e publication `sdkKey`) está habilitado e a rede é irrestrita; usa `resources\native\windows-account.node launchSkydive({alias, pipeId, expectedImage})`, valida PID/imagem/**UIAccess**, e conversa por `\\.\pipe\codex-skydive-<32hex>` (bootstrap `{home, token}` + JSON-lines de settings/estado).
- O Skydive autentica a conta ChatGPT via `CODEX_HOME`/Codex app-server e abre sessão WebRTC própria em `https+skydive-v1://chatgpt.com/realtime/sd`; o modelo do servidor é `sd-fast`/tiers ("Model Speed"), sem escolha de provedor externo. O host não intermedeia o RTC nem o loop de computer-use do Skydive.
- Portanto “usar a conta ChatGPT para mexer no computador através do Ripcord” se resolve pelo **agente Codex/ChatGPT + MCP** (Opções A/B), não por imitar o canal fechado do Skydive. O Ripcord ganha o cérebro da conta ChatGPT sem tocar em tokens, gates ou RTC proprietário.

### B.6 Receita de verificação segura (sem alterar `~/.codex` real)

1. Criar um diretório temporário `CODEX_HOME` (ex.: `REA-Lab\skydive-analysis\codex-agent-copy\probe-home`) com `config.toml` contendo apenas `[mcp_servers.ripcord]` + `command`/`args` apontando para `Ripcord\target\release\ripcord.exe` (`args=["mcp","--headless"]` para o teste não abrir HUD).
2. Chamar `codex.exe app-server` com `CODEX_HOME=<temp>` e enviar JSON-RPC `initialize` + `mcpServerStatus/list` (script `probe-app-server.mjs` já criado em `REA-Lab\skydive-analysis\codex-agent-copy\`); conferir `ripcord` v0.4.1 e as 6 ferramentas.
3. Testar `ripcord connect codex --host-config <temp>\config.toml [--headless] [--dry-run]` (idempotente, preserva outras tabelas) — ou definir `CODEX_HOME=<temp>` e omitir `--host-config`; `codex.exe mcp list --json` com o perfil temporário confirma o registro.
4. Só depois, com o app fechado/reiniciável, o usuário aplica no perfil real via Settings UI ou `ripcord connect codex`.

### B.7 Critérios de aceite da integração ChatGPT/Codex

1. `ripcord connect codex` (ou Settings UI) grava apenas `[mcp_servers.ripcord]` no `config.toml` do perfil, sem tocar em outros provedores/credenciais/plugins.
2. O agente ChatGPT/Codex (conta do usuário) lista e chama as 6 ferramentas do Ripcord.
3. Uma tarefa real (“observe a tela e clique em X”) é executada pelo Ripcord (captura/input/HUD/`Confirm` locais), com o agente decidindo os passos — sem API key configurada no Ripcord.
4. O `Stop` (atalho/HUD/`session_stop`) e o `Confirm` local continuam funcionando; nenhum cliente MCP consegue aprovar `Confirm`.
5. Testes em `CODEX_HOME` temporário passam sem alterar o `~/.codex\config.toml` real.

---

## Parte C — Resumo do que implementar no Ripcord (mantendo tudo em Rust)

| Ordem | Item | Onde | Tamanho | Status (20/12/2026) |
|---|---|---|---|---|
| 1 | `ripcord connect codex`: respeitar `CODEX_HOME`, opção `--headless`/`--dry-run`, `mcp --print-config codex|vovy` | `src/connect/mod.rs`, `src/cli/mod.rs`, `src/main.rs` | S | **Feito** |
| 2 | `mcp.rs`: `instructions` no `initialize` + `annotations` (`readOnlyHint`/`destructiveHint`) nas tools | `src/mcp.rs` | S | **Feito** (stdio e HTTP) |
| 3 | `ripcord mcp-http`: Streamable HTTP loopback + Bearer + `401` sem OAuth para modo key do Vovy + `tools/list/call` + sessões + stop preemptivo | `src/mcp_http.rs`, `src/cli/mod.rs`, `src/main.rs`, `src/lib.rs` | M | **Feito** (SSE/`GET` = 405; auditoria via ledger do daemon; ferramentas extras `ripcord_ui_open`/`ripcord_doctor` adiadas para a GUI) |
| 4 | `ripcord-app` (GUI Rust/egui): telas da página 03, incluindo Integrações (Codex/Vovy) com instalação com backup e botão de abrir URL/token do bridge | `crates/ripcord-app/` | M–L | **MVP feito** (11 páginas; Codex/Vovy com backup/token; onboarding, gráficos e i18n da GUI pendentes) |
| 5 | Descoberta de modelos/provedores + `EnvFileStore` em processo (nunca via IPC/argv) + teste de conexão assíncrono | `src/models/discover.rs`, `crates/ripcord-app/` | M | **Feito (básico)** (`discover_models` OpenAI/Ollama/Gemini + worker/teste via `dispatch_provider` na GUI) |
| 6 | Hotkey global/PTT e Task Pill/Notice Pill (inspirados em comportamento, arte/textos próprios) | `src/desktop/win32/`, `src/overlay/`, `crates/ripcord-app/` | M–L | Pendente (fase 3) |
| 7 | Testes: `mcp-http` (probe Vovy `2025-11-25` sem chave → 401; com chave → 200; `tools/list`/`tools/call`), `connect codex` com `CODEX_HOME`, agente Codex em perfil temporário | `tests/mcp_http_suite.rs`, `tests/cli_suite.rs`, `src/connect/mod.rs`, `src/mcp_http.rs` | M | **Feito** (unitários + integração + sondas ao vivo Vovy-style e Codex HTTP em `CODEX_HOME` temporário) |

**Evidências:** `REA-Lab\notes\10-codex-agente-integracao.md` (integração Codex/Vovy), `08-skydive-host.md` (host/bridge), `09-skydive-ux-spec.md` (UX/dados/spec), `07-skydive-native.md` (binários nativos) e artefatos em `REA-Lab\skydive-analysis\`.
