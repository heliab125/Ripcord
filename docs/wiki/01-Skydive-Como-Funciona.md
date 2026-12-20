# 01 — Como o Skydive funciona, ponto por ponto

**Alvo analisado:** aplicativo **ChatGPT/Codex Desktop** instalado no Windows — pacote MSIX `OpenAI.Codex_26.1215.5372.0_x64__2p2nqsd0c76g0` (app `26.1215.41732`, `codex-cli 0.179.0-alpha.5.1`) — em especial o recurso **Skydive** embutido em `app\resources\skydive\` e seus dados em `%USERPROFILE%\.codex\skydive\`.
**Método:** análise estática somente leitura com **REA 7.2.0 / Ghidra 12.2 / JDK 25** + inspeção de PE, ASAR, XAML, SQLite (cópia), mídia, plists e logs, conduzida por 4 subagentes independentes; nota detalhada de cada frente em `REA-Lab\notes\07..10`. Nada do app, de `%USERPROFILE%\.codex`, do Vovy ou do Ripcord foi modificado.

> **Clean-room:** esta página descreve **arquitetura, comportamento e contratos observados**. Nenhum código, asset, texto, token ou protocolo proprietário deve ser copiado para o Ripcord. Onde a evidência é indireta, o texto marca **[inferido]**; onde não há evidência, marca **[desconhecido]**.

---

## 1. Visão geral em uma página

O **Skydive** no Windows é um **companheiro nativo separado** (não um plugin MCP) que vive dentro do MSIX do ChatGPT/Codex:

- `resources\skydive\Skydive.exe` — app **Swift + WinUI 3** (13,4 MB, PE x64 nativo, sem CLR), com XAML compilado, runtime Swift (`swiftCore.dll`, `Foundation*.dll`, `swift_*`), runtime WinUI 3 (`Microsoft.ui.xaml.dll`, `Microsoft.WindowsAppRuntime.dll`, etc.), 70+ pastas de locale MUI, `resources.pri` e mídia própria (vídeos de boas-vindas/final/parada, ícones, sons, imagens de teclado/recibo).
- `resources\skydive\SkydiveRTC.dll` — biblioteca **WebRTC nativa** (10,5 MB) que exporta `skydive_rtc_*` (`create_v3/4/5`, `offer`, `try_answer`, `answer`, `send_v2`, `configure_video`, `admit_video`, `video_bitrate`, `take_keyframe_request`, `audio_v2`, `watch_reservation`, `generate_certificate`, `statistics_v2/3/4`, …), com libwebrtc/BoringSSL internamente.
- O app **ChatGPT/Codex** (host) só lança o Skydive quando o **gate Statsig `codex-app-skydive`** e a camada `skydive_holiday_promo` estão habilitados para a conta e a rede é irrestrita. O lançamento no Windows é feito por `resources\native\windows-account.node` → `launchSkydive({alias, pipeId, expectedImage})`, que valida PID/imagem/**UIAccess**, e a comunicação host↔Skydive ocorre por um **named pipe autenticado** `\\.\pipe\codex-skydive-<32hex>` com um protocolo minúsculo de linhas/JSON.
- O **cérebro e a conta** são do ChatGPT/Codex: o host passa ao Skydive apenas `{userID, accountID, sdkKey}` (chave pública do Statsig, **não** token OpenAI); o Skydive lê `CODEX_HOME`/`auth.json` por conta própria, verifica acesso/uso via `chatgpt.com`/`api.openai.com` e abre sua própria sessão **WebRTC** em `https+skydive-v1://chatgpt.com/realtime/sd` (modelos `sd-fast`/tiers de “Model Speed”).
- **Estado e histórico** ficam em SQLite local (`%USERPROFILE%\.codex\skydive\tasks\com.openai.skydive.<hash>\<hash>\primary.sqlite3`, `user_version=4`, 11 tabelas: `state`, `pending`, `tasks`, `files`, `file_task_refs`, `history_items`, `history_blobs`, `history_session`, `rtc_reservation`, `store_scope`), com metadados de tarefa em JSON claro, corpos/histórico/arquivos **selados** e reserva RTC selada por DPAPI; histórico com TTL de 7 dias.
- A **UX** é um composer flutuante (texto ou voz) que colapsa em **Task Pill** durante a execução, com **Notice Pill** para avisos/bloqueios de segurança, onboarding visual de 10 passos com vídeo/permissões/teste de atalho/tarefa de prática (formulário de despesa com recibo) e uma janela de feedback.
- O **loop de computer-use** do Skydive é próprio (visão + stream WebRTC + comandos do modelo + executor local + Guardian/auto-review + `Confirm` com timer). Ele é **separado** do stack de Computer Use do agente Codex (`node_repl`/`cua_repl` → `@oai/sky` → `codex-computer-use.exe`), que roda dentro das threads do Codex e é a via **legítima** para plugar o Ripcord via MCP (página 04).

---

## 2. Pilha nativa do Skydive (binários, UI e RTC)

### 2.1 `Skydive.exe`

- PE x64 nativo (machine `0x8664`, SHA-256 `ab09d43f…`), sem diretório CLR — não é .NET; construído em **Swift para Windows** + **WinUI 3 / Windows App SDK** (projeção WinRT do Swift), com seções de metadados Swift `.sw5*`, `swiftCore/Foundation/Concurrency/...` importados e **82 nomes de arquivos-fonte Swift embutidos** (`DesktopCapture`, `DesktopControl`, `SkydiveSessions`, `SkydiveTransceiver`, `SkydiveEngines`, `SkydiveWindows`, `SQLite`, `SkydiveProtocol`, `SkydiveAuth`, …) e libopus embutido. Exporta `SkydiveWindows_main`; **não** importa UIAutomation (o controle é por SendInput/ganchos de baixo nível + checagem de foco/integridade). Assinado por **OpenAI OpCo, LLC** com certificado curto Microsoft ID-verified (17→20/12/2026); o manifesto embutido pede `uiAccess="true"`.
- A pasta traz `swiftCore.dll` (6,0 MB), `Foundation.dll`, `FoundationEssentials.dll`, `FoundationInternationalization.dll`, `FoundationNetworking.dll`, `swift_Concurrency.dll`, `swift_RegexParser.dll`, `swift_StringProcessing.dll`, além do runtime WinUI (`Microsoft.ui.xaml.dll` 14,8 MB, `Microsoft.UI.Xaml.Controls.dll`, `Microsoft.WindowsAppRuntime.dll`, `Microsoft.UI.Input.dll`, `Microsoft.UI.Windowing.dll`, etc.).
- Importa 93 DLLs, incluindo `SkydiveRTC.dll`, `Microsoft.WindowsAppRuntime.dll`, `d3d11.dll`, `dxgi.dll`, `dwmapi.dll`, `USER32.dll`, `ole32.dll`, `WINMM.dll`, `WTSAPI32.dll`, `IMM32.dll`, `COMCTL32.dll`, `CRYPT32.dll`, WinRT e APIs de DPI/escala.
- **UI em XAML compilado** (`Skydive.xaml`, `ComposerMaterial.xaml`, `Welcome.xaml`, `ReceiptPractice.xaml`, `Feedback.xaml`, `TaskPill.xaml`, `TaskWorkingTitle.xaml`, `TaskActivity.xaml`, `NoticePill.xaml`, `TaskNotes.xaml`, recursos embutidos no exe): superfícies glass/acrylic, bordas arredondadas, foco e alto contraste.
- **Hotkey global:** usa `RegisterHotKey`/`UnregisterHotKey`; grava o atalho testado em `%USERPROFILE%\.codex\skydive-tested-shortcut.json`. O valor observado `{"key":32,"modifiers":6}` = **VK_SPACE + MOD_CONTROL(2) + MOD_SHIFT(4) = Ctrl+Shift+Space**; durante o onboarding são oferecidas três opções (Ctrl+Space, Ctrl+Shift+Space, Ctrl+Alt+Space) com teste e detecção de conflito.
- **Sem VersionInfo** de produto (comum em builds Swift); atualizado junto com o pacote MSIX do ChatGPT/Codex (não há updater próprio no Windows).
- Permissões/recursos: o MSIX declara `runFullTrust`, `uiAccess`, `graphicsCaptureProgrammatic`, `graphicsCaptureWithoutBorder`, `microphone`, `packagedServices`, `localSystemServices`, `unvirtualizedResources`; o addon nativo do host rejeita o processo Skydive se ele não tiver **UIAccess** ou a imagem esperada.

### 2.2 `SkydiveRTC.dll`

- PE x64 nativo (10,5 MB), C++ não gerenciado; importa Winsock (`WS2_32`), `IPHLPAPI`, `CRYPT32`, `WINMM`, `msdmo`, `ole32`, `USER32`, `KERNEL32`, `VCRUNTIME140*` e CRT UCRT.
- **Linka estaticamente o Google libwebrtc** (PeerConnection, ICE, DTLS, dcSCTP, Opus, H.264/VP8/VP9/AV1, dispositivo de áudio, SDP/BWE; sem marcadores LiveKit) e exporta **25 funções C `skydive_rtc_*`** usadas pelo `Skydive.exe`: criação de sessão (`create_v3/v4/v5`), oferta/resposta (`offer`, `try_answer`, `answer`, `send_v2`), vídeo (`configure_video`, `admit_video`, `video_bitrate`, `video_result`, `take_keyframe_request`, `finish_video`, `video`), áudio (`audio_ready`, `audio_v2`), reserva (`watch_reservation`, `unwatch_reservation`), certificado (`generate_certificate`), estatísticas (`statistics_v2/3/4`, `buffered_bytes`, `ready`) e destruição (`destroy`). O `Skydive.exe` importa 20 delas; o Ghidra confirma que todos os call sites ficam numa única região wrapper Swift (`0x1407ed000–0x140800700`, thunk table `0x140a21d1d–0x140a21d95`).
- O Skydive negocia áudio/vídeo e um canal de dados/ferramentas com o backend em `https+skydive-v1://chatgpt.com/realtime/sd` (scheme proprietário `https+skydive-v1`, header `X-Skydive-Preview`, “Skydive WebRTC reservation v1”, “SkydiveTransceiver”, telemetria `Skydive.TransceiverTelemetry`); eventos de protocolo incluem `SkydiveEvents/1` (JSON/MessagePack).
- **Reserva RTC:** o Skydive persiste uma reserva criptografada (DPAPI, `CRYPTPROTECT_DESKTOP`) na tabela `rtc_reservation` (`id`, `pid`, `encrypted` 7.590 B observados) para reconectar após reinício; o host JS **não** participa do RTC.

### 2.3 Captura, áudio e input (lado nativo)

- **Captura (dois backends):** Windows Graphics Capture (WGC) **e** DXGI Desktop Duplication (fallback) → textura GPU/D3D11 (BGRA→NV12) → encoder **Media Foundation H.264** por hardware/software com controle de bitrate/keyframe → trilha de vídeo WebRTC. O Skydive transmite **todos os displays**: o display sob o ponteiro é a visão principal e os demais vão como thumbnails; mover o ponteiro para uma thumbnail alterna a visão (“peek”).
- **Áudio:** captura de microfone via WASAPI + **process-loopback do Windows 11** (computer audio, requer build ≥ 20348) → Opus (`skydive_rtc_audio_v2`).
- **Protocolo de eventos/ferramentas:** JSON/MessagePack com `SkydiveEvents/1`; DSL de comandos (`click/scroll/press/hotkey/text/move/drag/sleep/wait/release/inspect/confirm/ink/canvas/task.*`).
- **Input:** injeção compatível com `SendInput`, checagem de foco/janela em primeiro plano, tratamento de UAC/elevação (janelas elevadas bloqueiam input), IME/composição, scroll por roda, drags confinados, liberação de teclas/botões presos em erro/timeout, e **períodos de quietude** após input do usuário ou sintético antes de considerar uma imagem “fresca”.
- **Monitor de input físico:** estruturas `PhysicalInputMonitorWindows`, `Skydive.LocalInputStatistics`, `LaunchMonitorWindows`; qualquer mouse/teclado físico durante a automação pausa a execução, solta inputs presos e espera uma nova captura.
- **Drawings/overlays:** overlay Direct2D/WinUI com anotações (caneta, marcador, formas, rótulos, canvas windows `.skydivecanvas`, limite de 32 canvases, `desktop` reservado ao overlay), exclusão do próprio overlay na captura e diagnósticos de desenho (limite de 64 MB).

> **Nota:** detalhes de compilador/CFG, endereços de funções e strings do PE estão em `REA-Lab\notes\07-skydive-native.md`.

---

## 3. O host ChatGPT/Codex Desktop

### 3.1 Arquitetura de processos e arquivos

- **Shell Chromium customizado (“Owl”):** `ChatGPT.exe` (5,1 MB, `chrome_exe`, versão 159.0.8154.113, ProductName Codex) + `chrome.dll` (343 MB) + recursos Chromium; `owl-app.ini` (`UserDataDirectoryName=Codex`, `AppVersion=26.1215.41732`) e `owl-electron-app.json` (`runtimeName: owl`).
- **`resources\app.asar`** (28 MB): processo principal JavaScript (`openai-codex-electron` 26.1215.41732, build 45005, entrada `.vite/build/early-bootstrap.js`; lógica principal em chunks `early-bootstrap-134…js` ~5,6 MB e `early-bootstrap-928…js` ~977 KB). É onde vivem o controlador do Skydive, o gerenciamento de MCP, plugins, updater e RPC para a webview.
- **`resources\webview.asar`** (426 MB, 15.337 arquivos): SPA React/rspack da interface (sidebar, settings, chat, `/settings/native-companion`, etc.), que fala com o main via proxy `appServices`.
- **`resources\codex.exe`** (405,9 MB, Rust, `codex-cli 0.179.0-alpha.5.1`): CLI + **`app-server`**. O app desktop o inicia como filho com **JSON-RPC/JSONL em stdio**: `-c features.code_mode_host=true app-server --analytics-default-enabled`, usando `CODEX_HOME = env ?? ~/.codex`. O app desktop, o Codex CLI e a extensão IDE **compartilham `~/.codex/config.toml`**.
- **`resources\cua_node\`** (221 MB): runtime Node `24.24.0-cua.1` (`node.exe`, `node_repl.exe`) + pacotes `@oai/sky` 0.8.8, `@oai/cua`, `@oai/cua-repl`, `@oai/browser-desktop`, Playwright, sharp etc. — usado pelo **Computer Use do Codex** (separado do Skydive).
- **`resources\native\*.node`**: addons N-API (`windows-account.node` com `launchSkydive`, `windows-updater.node`, etc.).
- **Pacote de runtime primário** `OpenAI.CodexPrimaryRuntime.v26-1218-836-0` (MSIX separado): toolchain Node/Python/pnpm/git/poppler/tectonic/libheif + plugins de documentos.
- **Sem sentinelas de fuse do Electron** em `ChatGPT.exe`/`Codex.exe` (não é Electron padrão; shell Chromium próprio).

### 3.2 Config do usuário (somente schema)

- `%USERPROFILE%\.codex\config.toml` (compartilhado com Codex CLI): `model_provider="openai"`, `model`, `notify`, `[mcp_servers.node_repl]`, `[mcp_servers.cua_repl]`, `[mcp_servers.tripo]` (exemplo de servidor HTTP de terceiros já presente), `[plugins.*]`, `shell_environment_policy`. O host edita apenas suas próprias chaves via app-server RPC (`config/read`, `config/batchWrite`, `config/value/write`, `config/mcpServer/reload`), preservando `[mcp_servers.*]` não relacionados.
- `%USERPROFILE%\.codex\computer-use\config.json` + `toml`: preferências do Computer Use do Codex (idioma, cor, `apps.allowed` — allow-list por app).
- `%LOCALAPPDATA%\Packages\OpenAI.Codex_2p2nqsd0c76g0\LocalCache\Local\com.openai.skydive*.plist`: preferências Swift do Skydive (`skydive.bundledSetupComplete=true`, `skydive.launcherInput="voice"`, modelos de startup `fast → sd-fast`, onboarding).
- `%LOCALAPPDATA%\Codex\Logs\...`: logs do desktop; o logger `native-app` registra `Native app started/exited {name,pid,mode}`.

### 3.3 Computer Use do Codex (não é o Skydive)

- Plugins empacotados `computer-use` e `unified-computer-use` expõem servidores MCP **stdio**:
  - `node_repl`: `node_repl.exe` com `NODE_REPL_TRUSTED_SERVICES={"sky":"@oai/sky/service","browser":...}`, `SKY_CUA_NATIVE_PIPE=1`, `SKY_CUA_NATIVE_PIPE_DIRECTORY=\\.\pipe\codex-computer-use-<uuid>`, allow-list de áudio `SKY_AUDIO_MODEL_ALLOWLIST` (ex.: `["gpt-6.3-astra"]`).
  - `cua_repl`: ferramentas `js`, `js_reset`, `turn_ended` para o plugin unificado.
- O processo principal do host roda um servidor de **named pipe** `\\.\pipe\codex-computer-use-<uuid>` com framing **4 bytes LE de tamanho + JSON** (máx. 8 MiB) e métodos JSON-RPC (`ping`, `close`, `request` com metadados `session_id`/`turn_id`, `end_turn`), encaminhando para `codex-computer-use.exe` (ou `codex-computer-use-swift.exe` nos alvos `windows_3`/`windows_desktop`).
- Aprovações do Computer Use: o helper gera elicitações que viram `requestComputerUseApproval` (ação `accept|decline|cancel`, persistência `always|session`, timeout 300 s) exibidas na UI; o host também injeta `notify = ["…codex-computer-use.exe","turn-ended", "--previous-notify", …]` no `config.toml`.
- Esse stack é o que atende as threads do Codex; **não há ligação direta** dele com o Skydive (o Skydive tem executor visual próprio).

---

## 4. Descoberta, gate e lançamento do Skydive

### 4.1 Caminho e entradas

- Caminho estático no host: `process.resourcesPath + "\skydive\Skydive.exe"` no Windows x64/arm64 (verificado com `existsSync` em build empacotada; ausente ⇒ nenhum serviço de companion).
- O MSIX declara:
  - segunda Application `Id="Skydive"` → `Executable="app/ChatGPT.exe"`, `uap10:Parameters="--open-skydive"` (menu Iniciar, logo própria);
  - **alias de execução** `openai-skydive-taskbar.exe → app/resources/skydive/Skydive.exe` (taskbar/alias);
  - provedor da **tecla Copilot** (`com.microsoft.windows.copilotkeyprovider`, Id `Skydive`).
- Entradas no host: botão no rodapé da sidebar (“Open/Hide/Stop Skydive”, estado `closed|visible|returning|working`), página **Settings → Skydive (`/settings/native-companion`)** que renderiza o catálogo de settings empurrado pelo Skydive (polling 2 s enquanto visível, oculta 8 controles internos, mapeia labels e oferece captura de atalho), grupo de debug “Skydive composer”, deep link `codex://skydive` (e `codex://skydive/usage?...`), CLI `ChatGPT.exe --open-skydive`, atalho de menu Iniciar/taskbar.

### 4.2 Gate (Statsig + conta)

- **Gate:** `codex-app-skydive` (`client.checkGate` com timeout de 5 s).
- **Camada dinâmica:** `skydive_holiday_promo` (`enabled`, `subtitle`; promo `holiday_2026`, default “From now through January 2, you can try Skydive for free for one hour each week.”).
- **Identidade:** exige `userID` e `customIDs.account_id`; `shortcutAccount()` só devolve `{userID, accountID, sdkKey}` se a avaliação publicada (`sdkKey`/payload) casar com a identidade atual, o gate estiver ativo e `network.isUnrestricted()` for verdadeiro; troca de identidade para e desabilita o Skydive.
- **Rede:** política de rede restrita ⇒ “Desktop network policy does not allow Skydive to run.”
- **SO:** no Windows só há lançamento em modo `open` (sem helper/background launch); no macOS 26+ há bundle independente, helper, handoff e updater próprio.

### 4.3 Lançamento e pipe

1. O host gera `pipeId` (16 bytes → 32 hex) e cria o servidor `\\.\pipe\codex-skydive-<pipeId>`, com fila de até 8 conexões pré-aceitas (só aceita peer cujo PID seja o do processo Skydive lançado).
2. Chama `windows-account.node.launchSkydive({alias, pipeId, expectedImage})` (alias `openai-skydive-taskbar.exe`; valida imagem esperada e **UIAccess**; timeout 5 s). No lado nativo, o Ghidra confirma: `main` em `0x1402634a0` trata `--standalone`; `FUN_1402642f0` faz o startup lendo `CODEX_HOME` e as variáveis de settings (nomes de 23/22 chars); `FUN_140256790` é o cliente do pipe que envia `token` + PID; `FUN_14030af80` parseia `--taskbar-action <uuid> <n>`. O fallback de spawn usa whitelist restrita de ambiente (`CODEX_HOME`, `CODEX_CLI_PATH`, `SKYDIVE_SETTINGS_SOCKET/TOKEN`, `SKYDIVE_HELPER`, `SKYDIVE_BACKGROUND_LAUNCH`).
3. O Skydive conecta no **socket de bootstrap**; o host escreve `{"home":"<CODEX_HOME>","token":"<64hex>"}\n`.
4. O Skydive abre uma **segunda conexão** para o mesmo pipe e envia `<token>\n` como primeira linha; essa passa a ser a conexão confiável (`n`). Conexões não autenticadas são destruídas após 5 s.
5. O protocolo é **newline-delimited**: linhas simples (`agent-ready <build>`, `open-composer`, `open-settings`, `remove-mini-shortcut <key>`) e objetos JSON com `sequence` (requisições do host `N≥1`; estado não solicitado `sequence:-1`; pedido de medição de âncora `sequence≤-2`).
6. O host envia `{sequence:0, login:{userID,accountID,sdkKey}, miniShortcut?}`; o Skydive passa a empurrar `sections/controls` do catálogo de settings e estado (`visible`, `working`, `returning`, `measureLauncher`, `settingsReady`, `supportsReveal`, `canReopen`, `error`). O host envia comandos `open`/`stop` com `anchor` (coordenadas de tela do botão/ícone da sidebar, medidas no DOM) e respostas de âncora; o Skydive usa isso para posicionar o launcher/HUD ao lado da UI do ChatGPT.
7. Se o host fechar/quitar, o Skydive no Windows é encerrado (`close`/SIGTERM → kill); não há helper/background launch no Windows. Saída inesperada do filho tem backoff exponencial 2 s→60 s (reinicia só se ainda habilitado).

### 4.4 Conta, backend e RTC

- O host **não passa token OpenAI** pelo pipe — apenas `userID`, `accountID` e `sdkKey` (chave pública do Statsig). O Skydive lê `CODEX_HOME`/`auth.json` por conta própria e fala com: `api.openai.com/auth|profile`, `chatgpt.com` (`/backend-api/wham/usage`, `/backend-api/tbo/primary`, `/backend-api/conversation/voice/skydive/feedback/complete`), `chatgpt.com/settings/usage`, `chatgpt.com/pricing/credits?source=skydive`, `chatgpt.com/admin/members?tab=requests`, `ab.chatgpt.com`, `chatgpt.com/ces/v1/rgstr`.
- Sessão em tempo real: **WebRTC proprietário** em `https+skydive-v1://chatgpt.com/realtime/sd` (via `SkydiveRTC.dll`), com reserva RTC persistida localmente (DPAPI) para reconexão.
- **Modelos:** o servidor expõe tiers de “Model Speed” (observado `fast` → `sd-fast`, label “Default”, caption “For everyday work”; “Applies next time you stop Skydive.”). Não há escolha de provedor externo nem API key do usuário.
- **Uso/limites:** trial promocional, créditos, avisos de uso (“… of your free trial left”, “Out of usage until…”, “Using credits”); links para usage/credits/admin; entitlement verificado no servidor (“This account doesn't have Skydive access”).
- **Telemetria:** eventos protobuf (`SkydiveOnboardingMilestoneObserved`, `SkydiveComputerUseStarted`, `computer.safety.started/finished`, `computer.inspect.started`, `telemetry.report`), endpoint CES e `ab.chatgpt.com`, analytics local opcional (`SKYDIVE_LOCAL_ANALYTICS`, `activity.sqlite3`).
- **Feedback:** `Feedback.xaml` — nota obrigatória, avaliação “Worked well/Needs improvement”, seleção de sessão recente, ID da sessão copiável, aviso “OpenAI recebe diagnóstico da sessão e seu e-mail ChatGPT, se disponível. Nenhum áudio ou vídeo é anexado.”, rate-limit de 15 min, estado “entrega não confirmada”.

---

## 5. UX e superfícies (catálogo observado)

| Superfície | Comportamento principal |
| --- | --- |
| **Composer** (`Skydive.xaml`, 17 KB) | Barra flutuante rounded/glass. Texto: placeholder “Control computer”; **Enter** envia e compartilha a tela; **Shift+Enter** nova linha; **Ctrl+Enter** envia e reabre ao concluir; **Esc** limpa rascunho (vazio ⇒ sai do editor); rascunho salvo com caret virtual quando sem foco. Menu de contexto: Reasoning…, Model Speed…, Settings… (`Ctrl+,`), Submit Feedback…, Quit Skydive. Botões: Reasoning chip, **Mic** (“Speak to Skydive, Share your screen” — estados StartingVoice ring/arc, MicGlyph, waveform de 4 barras), **Stop** (“Stop Skydive”), **Orb** (“Expand voice input”). Dica `StopHint`: `Esc` + “to stop”. |
| **Blossom/cursor** | Glifo de 56×56 (flor de 6 pétalas) com dois gradientes (Pigment/Energy), rotação, variante dobrada e ponteiro “model cursor” que “pousa” no alvo da ação (referências a “docked”, “ghost”, “motionTargets”, “departureHandoff”, “taskbarHome”). **Não reutilizar arte/formas.** |
| **Task Pill** + **WorkingTitle** + **TaskActivity** | Durante a execução o composer colapsa em pill compacta com botão expandir, título de uma linha ou “working title” com shimmer em loop de 3,6 s, spinner de arco 12×12 girando 360°/s, e botão Stop. |
| **Notice Pill** | Aviso com camada de segurança (`SafetyFill #37393B` dark), botão dispensar com swipe, ícone, título com tooltip “Reset”, veredito vermelho `"{Prefix} blocked"`, motivo em cinza e botão de ação inline (ex.: “Show”, “Dismiss”, “Open Settings”). Usada para bloqueios de segurança, avisos de uso e dicas. |
| **Welcome / Onboarding** | Vídeo hero (32,6 s com áudio) + cartões: boas-vindas (“Welcome to Skydive” / “Skydive works with Windows”), aviso de microfone (“When your mic is on, Skydive sends audio to OpenAI. This can include conversations nearby.” com “Continue without voice”), checagem da conta ChatGPT (erros “Not signed in”, “Codex is using an API key”, “Your ChatGPT account does not have Skydive access yet…”), permissão de **Screen Recording** (cartão com botão, anel de espera, status, dica para displays duplicados), aviso de compartilhamento de tela (todos os monitores, thumbnails, clicar/digitar em apps), escolha/teste do atalho global (3 opções, conflito), opt-in de voz (TeachingTip “Skydive is better with voice”), **tarefa de prática** (formulário “New expense” preenchido a partir de um recibo, contador “N of M fields complete”, validações), instruções de parada (double-Esc fora do texto, botão Stop), tela final (“Skydive is ready”, vídeo, dica da barra de tarefas), `bundledSetupComplete=true`. |
| **Feedback** | Painel de avaliação/nota + seletor de sessão + ID copiável + aviso de privacidade + envio; painel de status (vazio/sucesso/não confirmado/falha com “Try Again”). |
| **Task Notes** | Janela “Keep on top” com combo de diretório/arquivo e visualizador monoespaçado do VFS da tarefa (`notes.md`, `task1/notes.md`, patches `*** Begin Patch`/Add/Update/Delete File). |
| **Settings (no ChatGPT)** | Catálogo dinâmico empurrado pelo Skydive: Model Speed (`fast`/`sd-fast`), Reasoning, Cursor speed (presets “Deliberate/Balanced/Fastest” + custom), Virtual keyboard input (“Type to Skydive while it works”), Launcher shortcut (captura/teste), Recordings (salvar, incluir microfone, pasta), Custom instructions (≤32 KiB), Reset memory (apaga notas compartilhadas, tarefas concluídas e histórico da conta neste dispositivo; mantém pausadas/em uso), Usage/credits, Engines (dev). |
| **Vídeos/ícones/sons** | `SkydiveWelcome.mp4`, `SkydiveFinish.mp4`, `SkydiveStopping.mp4`, JPGs de abertura, ícones de app/taskbar (`SkydiveAppIcon/Open/Running/Preview.ico`), `Keyboard.png`, `ReceiptPaper.png`, `startUpdated.wav`/`endUpdated.wav`. **Proprietários — não copiar.** |

### 5.1 Máquina de estados (resumo)

```
[App fechado] --atalho/taskbar/Copilot/Codex--> [Checando conta ChatGPT]
  --> [Composer idle: "Control computer" + Mic + Reasoning]
       |-- texto --> [Draft] --Enter--> [Submitting] --+
       |-- Mic/voz --> [Starting voice] --> [Listening] (waveform, Stop) --> [Idle]
       +-----------------------------------------------+
  --> [Task running: Task Pill + shimmer + spinner + cursor/blossom]
       |-- input físico do usuário --> [Pausa + solta holds + espera frame novo]
       |-- safety check --> [Checking action for safety]
       |      |-- bloqueado --> [Notice Pill "<Prefix> blocked" + motivo + ação]
       |      |-- revisão --> [Confirm/review com timer; confirm cancel]
       |-- steering (texto/voz durante execução) --> atualiza instrução
       |-- troca de display (ponteiro na thumbnail) --> alterna visão principal
       |-- fim --> [Done: título fixa, cartão no histórico]
       |-- Stop/Esc/double-Esc/voz --> [Stopping: vídeo + solta inputs + para escuta/captura]
       +--> [Paused: crash/quit/stop do usuário; retomar só sob pedido]
```

**Caminhos de parada:** botão Stop (composer/pill), `Esc` (limpa rascunho; depois sai/para), **double-Esc fora do campo de texto** (parada de emergência global: para ações, escuta e visualização de tela), “Quit Skydive”, “Stop and hide composer”/“Stop Skydive and Hide Composer”, comandos de voz “Stop Voice”/“Cancel voice connection”, e pedido falado de parada que vira tarefa `paused`. Tarefas em execução são **auto-pausadas** em crash/quit com nota para retomar apenas sob solicitação.

---

## 6. Loop de execução, segurança e protocolo

### 6.1 Modelo de turno

1. Entrada do usuário (texto ou resumo falado) vira `request` de tarefa; o servidor atribui/atualiza o estado da tarefa.
2. O engine transmite continuamente quadros de tela + áudio pelo WebRTC; o modelo devolve `reasoning`, lotes `computer.commands` e, quando precisa, chamadas de ferramentas (VFS, histórico, canvas).
3. O executor local roda comandos linha a linha, checando foco/elevação/quietude, e devolve `computer.command.results` com o próximo quadro. Cada item é registrado em `history_items` (`reasoning`, `command`, `command_result`) citando uma ou duas tarefas.
4. Saída: tarefa `done` com `reason` (`success`/`paused`), título visível, cartão no histórico.

### 6.2 Linguagem de comandos voltada ao modelo (comportamento observado)

- **Coordenadas:** pixels da imagem; IDs de display/thumbnail; visão ativa no topo-esquerda; visão principal segue o mouse; velocidade do cursor (presets); `move X,Y [SPEED]` (e relativos `+/-`), `sleep`, `wait TIMESTAMP`.
- **Ponteiro/teclado:** left/right/middle, duplo/triplo clique, hold/release, drag com waypoints, `scrollDY[,DX]` (deltas de roda Win −32768…32767, 120 = entalhe), nomes de tecla, texto literal via pacotes Unicode, `type` vs atalhos (`ctrl`, `win`), `release` (limpa holds; auto-release em falha); **ações concluídas permanecem aplicadas** se o lote for interrompido.
- **Revisão/confirmação:** `confirm MILLISECONDS X,Y` pausa para revisão humana num ponto (clique/tecla ou timer), `confirm cancel`.
- **Desenho/anotações:** caneta/marcador/highlighter/borracha, cores nomeadas, velocidade `@1–@10000`, rótulos (`label X,Y … : TEXT`), formas (`line`, `rect`, `ellipse`, `arrow`, `arc`, `circle`, `polyline`, `path`, `text1`), seleção/undo, canvas `canvas ID X,Y,W,H [background COLOR] : Title` (`a-z0-9-_`, máx. 32, `desktop` reservado), persistência `.skydivecanvas`.
- **VFS de tarefa:** leitura/busca/listagem/stat em `notes.md`, `task1/notes.md`; patches `*** Begin Patch` (Add/Update/Delete File); memória permanente em `memory.md`/`preferences.md` (tarefa 0).
- **Histórico/contexto:** ler/buscar itens por referência `session1/window0/item000001 text|image|audio`, ler arquivos de tarefa; aviso de reset de janela de contexto e limites de leitura.
- **Eventos de protocolo (wire) vistos em strings:** entrada `session.created`, `session.history`, `session.state_snapshot`, `input.text.append`, `computer.commands`, `computer.label.updated`, `computer.safety.started/finished`, `computer.inspect.started`, `computer.command.results`, `computer.input.nack`, `tool.result.submit`, `memory.attachment.request/chunk/unavailable`, `memory.history.request/page`, `telemetry.report`, `task.activate`, `task.pause/dismiss/finish`, `confirm.cancel`, `canvas.list`, `annotations.clear`, `update`. (Formato exato de campos/direção é parcialmente **[desconhecido]**; a análise nativa está em `07-skydive-native.md`.)

### 6.3 Segurança, takeover e limites

- **Guardian / auto-review:** antes de executar, ações passam por checagem de segurança (`computer.safety.started/finished`, `computer.inspect.started`; “Checking this action for safety”). Resultados: permitido, bloqueado (“Action blocked by auto-review”, “Task stopped for safety”, Notice Pill “<Prefix> blocked” com motivo/ação) ou revisão/confirm (timer).
- **Takeover físico:** qualquer input físico durante automação pausa, solta teclas/botões, espera imagem nova; mensagens “Blocked or interrupted by user input”, “Released held input while waiting for a new display frame”; falha de comando limpa holds e pula o resto do lote.
- **Limites:** um lote de comandos em voo por vez (“Command inside an incomplete Skydive state edit”, “Expected Skydive command batch N”, “Overlapping typing command/ink previews”), fila de desktop limitada, limite de tamanho de pedido (1…8192 bytes UTF-8; resumo falado 1…512), limites de modelo/visão.
- **Privacidade:** permissão de captura do Windows + divulgação explícita (tela inteira, todos os monitores/thumbnails, mic aberto envia áudio a OpenAI, pode incluir conversas próximas); não foram encontradas strings de mascaramento de apps sensíveis no Windows (só “secure system prompt may be active”/secure desktop) — **[desconhecido]** se há blackout por app.
- **Limitações de sistema:** desktop seguro/UAC bloqueia input; troca de layout/display exige verificação; overlay Direct2D pode falhar; monitor de input pode falhar; áudio do sistema requer build ≥ 20348.

---

## 7. Persistência local e dados

### 7.1 `primary.sqlite3` (`user_version=4`; WAL; `synchronous=FULL`; ~2,3 MB observados)

Caminho: `%USERPROFILE%\.codex\skydive\tasks\com.openai.skydive.<sha256>\<sha256>\primary.sqlite3` (+ `-shm`, `-wal`).

| Tabela | Linhas observadas | Conteúdo / semântica |
| --- | ---: | --- |
| `state` | 1 | `revision=2208`, `last_update_id`, `last_digest` (32 bytes), `writer_epoch`, `next_task_id=58`, `import_id`, `last_receipt_*` |
| `pending` | 0 | Outbox crash-safe: `sequence`, `id`, `kind` (`intent` JSON / `submission` BLOB), `payload`, `accepted` |
| `tasks` | 57 | Record JSON **em claro**: pedido, título, visível/oculto, estado/lifecycle, timestamps, `reason` (`success`/`paused`), citações; `wire_bytes == len(record)` |
| `files` | 30 | UUID, `owner_task_id`, `revision` 1–18, `ciphertext` (base64 selado), `wire_bytes`; arquivos podem ser citados por outras tarefas via `file_task_refs` (44 linhas) |
| `history_items` | 2.717 | ID `sessionN/window0/itemNNNNNN`; `kind` `reasoning`/`command`/`command_result` (1599/269/849); `created`, `expires_at` (TTL 7 dias = 604.800 s), `revision`, `record` JSON (metadados + `task_ids` + `ciphertext` selado) |
| `file_item_refs` / `history_blobs` | 0 / 0 | Anexos selados (≤8 MiB cada; ≤32 MiB por update) |
| `history_session` | 1 | `number`, `id`, `confirmed`, `activity`, `writer_pid`, `writer_process` (lock de escritor) |
| `rtc_reservation` | 1 | `id` UUID, `pid`, `encrypted` (7.590 B) — blob **DPAPI** (`CRYPTPROTECT_DESKTOP`) para reconexão RTC |
| `store_scope` | 1 | Digest de 32 bytes que amarra o store ao escopo/conta |

- **Invariantes/limites (SQL embutido no exe):** snapshot/bootstrap tarefas+arquivos ≤ 7 MiB; sessão ≤ 8 MiB; oferta ≤ 10 MiB; instruções customizadas ≤ 32 KiB; input ≤ 8 KiB; single-writer; revisão otimista com `last_update_id`/`last_receipt_id` idempotentes; GC de histórico expirado (7 dias); reset de memória apaga notas compartilhadas, tarefas concluídas e histórico, mantendo pausadas/em uso.
- **Selagem:** corpos de `files`, `history_items` e `history_blobs` começam com `01 00 00` + bytes de alta entropia; o esquema AEAD/chaves exatas **não está no store** — **[desconhecido]** (não estava no escopo recuperar chaves; não tentar).
- **Outros bancos embutidos:** `skydive.sqlite3` (conta: `context_*`, `history_*`, `note_files`, `task_meta` — legado/migração) e `activity.sqlite3` (contadores de métricas por hora); `note_files` também aparece no schema novo. O exe importa DPAPI para os blobs selados/reserva.

### 7.2 Outros artefatos

- `Canvases\windows.json` = `{"version":1,"windows":[]}` — registro de janelas de canvas abertas (schema de canvas não vazio **[desconhecido]**).
- `%USERPROFILE%\.codex\skydive-tested-shortcut.json` = `{"key":32,"modifiers":6}` = Ctrl+Shift+Space (escrito pelo `Skydive.exe`).
- Plists Swift em `LocalCache\Local`: `skydive.bundledSetupComplete`, `skydive.launcherInput="voice"`, `skydive.onboardingFirstText`, `skydive.onboardingFlowOwner`, `skydive.startupModels` (default `fast → sd-fast`).
- Trace de execução observado (2 sessões em 19/12/2026): onboarding completo, teste de atalho, 57 tarefas (12 visíveis/45 ocultas, 11 `success` + 1 `paused`), sessões de voz em pt-BR, anotações/zoom/comentários em imagens, pesquisa de uso conduzida pelo próprio Skydive no Codex (`/settings/usage`) e navegação em artigos de ajuda. (Sem reproduzir conteúdo privado.)

---

## 8. O que isso significa para o Ripcord

| Achado do Skydive/Codex | Implicação para o Ripcord |
| --- | --- |
| O host Codex compartilha `~/.codex/config.toml` e aceita MCP stdio (provado com `ripcord mcp`) | **Caminho A:** usar a conta ChatGPT/Codex como cérebro via `[mcp_servers.ripcord]`; nenhuma API key no Ripcord |
| Vovy só aceita MCP HTTP loopback/HTTPS e pede chave em 401/403 | **Caminho B:** `ripcord mcp-http` em loopback com Bearer token; sem alterar o Vovy |
| Skydive tem UX rica (composer, task/notice pills, onboarding, settings catalog, atalho com conflito, tasks/journal) | Absorver os *comportamentos* na GUI Rust (`ripcord-app`) e no HUD, com arte/textos próprios |
| Skydive usa RTC/endpoint/gate proprietários e conta ChatGPT para um executor fechado | **Não imitar**; usar MCP público do agente; manter o Ripcord aberto, multi-provedor e local-first |
| Host usa pipe autenticado com bootstrap `{home, token}`, settings catalog, âncora medida e estados explícitos | Reaproveitar os padrões de arquitetura (Rust) em UI↔daemon/HUD, sem copiar protocolo/código |

Detalhamento de melhorias: **[02 — Mapa de melhorias](02-Mapa-de-Melhorias.md)**. UI configurável: **[03 — Aplicativo de interface em Rust](03-App-Interface-Rust.md)**. Integração com Vovy/Codex: **[04 — Integração com Vovy e ChatGPT/Codex](04-Integracao-Vovy-Codex.md)**.

---

## 9. Desconhecidos e limites desta análise

- Algoritmo AEAD/chaves de selagem dos blobs de arquivos/histórico; derivação do `store_scope`; ciclo de vida de `history_session.id/confirmed`; payload completo de analytics; esquema de canvas não vazio.
- Interior completo do `webview.asar` (15 mil arquivos; só superfícies Skydive/native-companion foram inspecionadas) e definição exata do transporte `appServices`.
- Chamada exata de ativação dentro de `windows-account.node` (`launchSkydive`) — **[inferido]** via strings/imports (não desmontado em profundidade).
- Detalhes de funções internas do `Skydive.exe`/`SkydiveRTC.dll` estão em `07-skydive-native.md`; ficaram parciais: decompilação completa dos módulos Swift, análise Ghidra das assinaturas do `SkydiveRTC.dll`, esquema exato de selagem/DPAPI, cauda do parser `--taskbar-action` e análise profunda do renderer `webview.asar`.
- Não foi executado nenhum comando de controle do Skydive nem alterado o perfil real do ChatGPT/Codex; testes de MCP do Ripcord rodaram em `CODEX_HOME` temporário.
