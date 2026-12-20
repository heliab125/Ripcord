# 05 — Captura MCP de uma única janela autorizada + modo observação sem `runtime.lock`

**Status (20/12/2026):** implementado e validado localmente em prova somente leitura, com cliente MCP independente (Node.js) por STDIO e HTTP. Nenhum segredo real, `~/.codex`, token do bridge ou trava real do usuário foi alterado; a prova rodou em perfil temporário. Evidências: `REA-Lab\window-capture-proof\` (`README.md`, `stdio-while-locked.json`, `http-proof.json`, `authorized-window.jpg`, scripts clientes independentes).

## 1. Por que o MCP STDIO falhava quando outra instância estava ativa

- `src/control/claim.rs`: `DesktopClaim::try_acquire(<config>/run)` abre `runtime.lock` e chama `File::try_lock()` (trava exclusiva do SO, não bloqueante, liberada só quando o processo fecha o fd; o arquivo não é apagado no drop).
- Sem daemon residente, `ripcord mcp` e `ripcord mcp-http` iniciam um host local em `src/main.rs` → `launch()`, que chama `desktop_claim(&app)` antes de criar o servidor MCP. Se o bridge `mcp-http` já estiver rodando como host local (por exemplo, iniciado pela GUI com “Daemon: parado”), ele segura `runtime.lock`; o `ripcord mcp --headless` que o Codex tenta iniciar falha com `ClaimError::Busy`, sai com código 5 e o cliente vê a inicialização MCP falhar: `Another acting Ripcord process already holds ...\runtime.lock`.
- Com o **daemon residente** rodando, `ripcord mcp` e `ripcord mcp-http` anexam via `IpcHost::attach` e não adquirem a trava novamente — a arquitetura já permite compartilhar o processo legítimo que possui a tela. O conflito ocorre quando a ponte sobe sozinha, sem daemon.
- O erro “Pausar sessão: Daemon não está em execução” era o botão Pausar sendo clicado com o daemon parado; a GUI agora desabilita Pausar/Retomar sem daemon e mostra um aviso no cartão da ponte quando ela roda sem daemon e ocupa `runtime.lock`.

### Modo de observação (`--observe-only`)

`ripcord mcp --observe-only` e `ripcord mcp-http --observe-only` são desviados em `execute` **antes** de carregar config/modelos/credenciais, anexar ao daemon, chamar `launch()` ou adquirir `DesktopClaim`/`runtime.lock`. Eles:

- iniciam mesmo com outra instância Ripcord ativa segurando `runtime.lock`; não apagam nem alteram a trava;
- não constroem backend de desktop, hooks de input, overlay, HUD ou owner de controle;
- expõem somente ferramentas MCP de leitura: `window_observe` e `window_list_authorized`;
- não expõem `desktop_observe` (tela inteira), `desktop_act`, `overlay_annotate`, `session_stop`, shell, teclado ou mouse;
- não fazem captura contínua nem loop em background; cada chamada é um único snapshot.

O modo normal (`ripcord mcp`/`mcp-http` sem `--observe-only`) continua com as 6 ferramentas e o gate `Confirm` local inalterados. `connect codex --observe-only` / GUI (Integrações → “Modo observação”) gravam `args = ["mcp","--observe-only"]` (ou `["mcp","--observe-only","--headless"]`).

## 2. Ferramenta `window_observe` e autorização pelo usuário

- **Autorização:** página **Captura de janela** (`ripcord-app --page windows`) lista janelas visíveis (HWND, PID, app, título) para o usuário escolher e clicar **Autorizar**. O botão **Revogar** remove a autorização. O MCP nunca cria autorizações e não lista janelas não autorizadas.
- **Arquivo:** `~/.config/ripcord/window-authorizations.json`, privado do dono (escrita atômica via `config::credentials::replace`). Cada entrada guarda `window_id` (HWND), `pid`, `title`, `app`, `executable`, `class` e `authorized_at_ms`. A autorização vale para a instância da janela: se o app fechar/reiniciar ou a identidade mudar, é preciso autorizar de novo. É possível definir `expires_at_ms` no arquivo (a UI ainda não expõe expiração).
- **`window_observe`** (`readOnlyHint: true`): argumento opcional `window_id`; sem `window_id` só captura se houver exatamente uma janela autorizada aberta. Resposta MCP:
  - bloco `text` com JSON `{ window_id, pid, title, app, class, width, height, mime_type: "image/jpeg", jpeg_bytes }`;
  - bloco `image` `{ type: "image", mimeType: "image/jpeg", data: <base64> }`.
  - O `structuredContent` é omitido de propósito (alguns clientes, como o Codex CLI, descartam a imagem irmã quando ele está presente).
- **`window_list_authorized`** (`readOnlyHint: true`): retorna apenas autorizações ativas e se a janela está aberta; nunca enumera janelas não autorizadas.
- **Recusas:** `window_id` fora do arquivo de autorizações → erro JSON-RPC `-32003` (`Window is not authorized in Ripcord`) sem `result` e sem inspecionar a janela; autorizada fechada/minimizada/identidade alterada ou falha de captura → `-32004`; ferramenta de controle/argumento inválido/`null` → `-32602`.
- **Captura Win32:** `PrintWindow(hwnd, hdc, PW_RENDERFULLCONTENT)` com fallback `flags=0` em DIB 32-bit (somente o HWND autorizado; sem `BitBlt` de tela inteira); filtros de janela visível/não cloaked; limite 8192×8192 e 32M pixels; recusa janela minimizada/oculta. Em plataformas sem implementação (hoje fora do Windows) retorna `Unavailable`.

## 3. Validação local executada

1. Janela WinForms de teste `Ripcord Window Capture Test` (560×340) e outra `Ripcord Unauthorized Test`; apenas a primeira foi autorizada clicando **Autorizar** na GUI com `USERPROFILE` temporário.
2. Ponte normal standalone em perfil temporário ocupou `runtime.lock`; `ripcord mcp --headless` normal falhou com código 5 e mensagem da trava.
3. Cliente Node.js independente em `ripcord mcp --observe-only` (STDIO), com a ponte normal ainda ativa: `initialize` → `tools/list` (`["window_observe","window_list_authorized"]`) → `window_observe` da janela autorizada devolveu `title: "Ripcord Window Capture Test"`, `width: 560`, `height: 340`, JPEG de 23.034 bytes (dimensões JPEG reais 560×340) → `window_observe` da janela não autorizada devolveu `-32003` → `desktop_act` devolveu `-32602`. `runtime.lock` temporário continuou intacto e a ponte continuou rodando.
4. Cliente Node.js independente em `ripcord mcp-http --observe-only` (porta loopback efêmera, token temporário novo): sem `Authorization` → `401` sem `WWW-Authenticate`; com Bearer → `initialize` `200` + `Mcp-Session-Id`, `notifications/initialized` `202`, `tools/list` 2 ferramentas, captura autorizada 560×340, não autorizada `-32003`, `GET /mcp` `405`.
5. Testes automatizados: `tests/observe_suite.rs` (3), unidade de `observe`/`window_capture`/`window_auth` (incluindo criação e captura real de janela Win32 no teste), `cargo test --locked --lib`, `mcp_http_suite`, `mcp_suite`, `cli_suite` e `ripcord-app` verdes.

## 4. Caminho oficial para o chat do Dot (não verificado no destino)

Pesquisa nas páginas oficiais da OpenAI em 20/12/2026; **nada foi configurado ou declarado como integrado no Dot**:

- **Dots usam plugins do ChatGPT:** a FAQ oficial “Dots privacy, security, and safety FAQs” (`https://help.openai.com/en/articles/20001529-dots-privacy-security-and-safety-faqs`) diz que o dot usa os plugins já configurados no ChatGPT/ChatGPT Work/Codex e que as permissões de plugin são compartilhadas; a página “Connect computers and apps to your dot” (`https://learn.chatgpt.com/docs/dots/computers-and-apps`) separa plugins de conexão do computador local.
- **MCP customizado no ChatGPT:** “Connecting custom MCP servers in ChatGPT” (`https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt`) e “Add custom MCP server” (`https://developers.openai.com/api/docs/guides/custom-mcp-server`) descrevem **ChatGPT web → Plugins → Add custom MCP server** com **URL HTTPS pública** ou **Tunnel (Secure MCP Tunnel)**, transporte SSE/Streamable HTTP e autenticação **OAuth / No authentication / OAuth or no authentication**. A FAQ oficial diz explicitamente que **não dá para conectar a um servidor MCP local diretamente**: “ChatGPT connects to remote MCP servers” — servidor privado/local exige Secure MCP Tunnel. O acesso a MCP custom é documentado para ChatGPT Business/Enterprise/Edu (web), sujeito a permissões de workspace/admin.
- **Secure MCP Tunnel:** `https://developers.openai.com/api/docs/guides/secure-mcp-tunnels` (20/12/2026): o `tunnel-client` roda na rede local, abre conexão **somente de saída** HTTPS para a OpenAI e encaminha JSON-RPC para um servidor MCP local via **stdio ou HTTP**; requer `tunnel_id` do Platform, runtime API key, permissões Tunnels Read/Use (Read+Manage para criar/editar), associação do tunnel ao workspace ChatGPT e o plugin custom MCP em ChatGPT → Plugins com Connection = Tunnel. Suporta testes privados/uso por ChatGPT, Codex e API, mas não substitui HTTPS público para submissão de plugin público.
- **Conclusão:** o caminho oficial para disponibilizar uma ferramenta MCP local ao chat do Dot sem abrir porta de entrada é configurar o **Secure MCP Tunnel** oficial apontando para um servidor local (por exemplo `ripcord.exe mcp --observe-only`, que é stdio e não usa Bearer) e adicionar o plugin custom MCP via Tunnel no ChatGPT, sujeito a plano/workspace/permissões e aprovação do aviso de risco. O `ripcord mcp-http --observe-only` local com Bearer estático não é conectável diretamente: ChatGPT não alcança `localhost` e as opções documentadas de autenticação não incluem Bearer estático. Nada disso foi executado/verificado nesta tarefa (sem túnel, sem porta pública, sem alterar conta/workspace/Dot); a configuração local `[mcp_servers.ripcord]` do Codex não implica integração com o chat do Dot.
