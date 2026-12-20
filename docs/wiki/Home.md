# Wiki do Ripcord

**Ripcord** é um fork independente e rebatizado do [DeskDive](https://github.com/lymvista/DeskDive) (MIT OR Apache-2.0), mantido em Rust, com foco em controle de desktop local, baixa latência, qualquer modelo e trava de confirmação local. Repositório: <https://github.com/heliab125/Ripcord>.

Esta wiki registra a análise **clean-room / somente leitura** feita no aplicativo **ChatGPT/Codex Desktop** instalado no Windows (`OpenAI.Codex_26.1215.5372.0_x64__2p2nqsd0c76g0`), em especial o recurso **Skydive** (`resources\skydive\Skydive.exe`, `SkydiveRTC.dll`, XAML, mídia, dados em `%USERPROFILE%\.codex\skydive`), e no **Vovy 0.7.2** já mapeado, para responder a três perguntas:

1. Como o Skydive funciona, ponto por ponto?
2. O que podemos melhorar no Ripcord, mantendo o núcleo em **Rust**?
3. Como construir um aplicativo de interface **totalmente funcional e configurável** (provedor, modelo, credenciais, segurança, HUD, histórico) e como integrá-lo ao **Vovy** e ao **agente ChatGPT/Codex** sem modificar esses aplicativos?

## Páginas

| Página | Conteúdo |
| --- | --- |
| [01 — Como o Skydive funciona](01-Skydive-Como-Funciona.md) | Engenharia reversa ponto a ponto: pilha nativa, host ChatGPT/Codex, integração com a conta/agente, dados, UX e máquina de estados |
| [02 — Mapa de melhorias do Ripcord](02-Mapa-de-Melhorias.md) | Matriz de lacunas Skydive × Ripcord × Vovy, prioridades P0/P1/P2 e roadmap técnico em Rust |
| [03 — Aplicativo de interface em Rust](03-App-Interface-Rust.md) | Arquitetura, telas e status do app `ripcord-app` (F0–F3 MVP em egui: provedores, modelos/rotas, credenciais, controle, voz/HUD, atividade, memória, integrações, diagnóstico, TOML) |
| [04 — Integração com Vovy e ChatGPT/Codex](04-Integracao-Vovy-Codex.md) | Como o Ripcord pode ser usado como "mãos" pelo Vovy e pelo agente ChatGPT/Codex da conta do usuário, sem alterar nenhum dos dois aplicativos |
| [05 — Captura de janela autorizada + modo observação](05-Captura-Janela-MCP.md) | Por que o STDIO falha com `runtime.lock` ocupado, `--observe-only`, ferramenta `window_observe` com autorização na GUI, prova local e caminho oficial para o chat do Dot |

## Escopo, ética e limites

- **Somente leitura:** nenhum arquivo do ChatGPT/Codex, de `%USERPROFILE%\.codex`, do Vovy, do OpenSkydive ou do Ripcord foi modificado durante a análise. Cópias de trabalho e evidências ficam em `C:\Users\kelve\Documents\Antigravity\REA-Lab\skydive-analysis\` e as notas em `C:\Users\kelve\Documents\Antigravity\REA-Lab\notes\`.
- **Clean-room:** a wiki documenta *comportamento, arquitetura e contratos observados*. Nenhum código, token, chave, cookie, asset proprietário ou texto privado de usuário do ChatGPT/Skydive/Vovy é copiado para o Ripcord. A implementação no Ripcord deve ser escrita do zero em Rust, com assets e textos próprios.
- **Sem burlar autenticação/licença:** a integração com a conta ChatGPT/Codex usa apenas os mecanismos públicos de configuração/MCP do aplicativo e a sessão já autenticada pelo usuário. Não há extração de tokens, hook em processo, engenharia de bypass de assinatura ou uso de endpoints não documentados para contornar limites de plano/termos.
- **Código do Ripcord continua em Rust:** as propostas de UI e pontes de integração são crates/binários Rust dentro do repositório Ripcord; nenhuma reescrita em Electron/Node é necessária.

## Fontes de evidência (laboratório local)

- `REA-Lab\notes\07-skydive-native.md` — binários nativos `Skydive.exe` / `SkydiveRTC.dll` / XAML.
- `REA-Lab\notes\08-skydive-host.md` — host ChatGPT/Codex (`app.asar`, `webview.asar`, `cua_node`, `codex.exe`, lançamento do Skydive).
- `REA-Lab\notes\09-skydive-ux-spec.md` — banco SQLite do Skydive, logs, mídia, UX, spec funcional e comparação.
- `REA-Lab\notes\10-codex-agente-integracao.md` — integração do Ripcord com o agente ChatGPT/Codex da conta do usuário.
- `REA-Lab\notes\06-vovy-map.md` — mapa estático do Vovy 0.7.2 (Electron 43.8.10, `app.asar`, MCP/connectors, IPC, backend Supabase).
- `REA-Lab\notes\05-ghidra.md` — ambiente Ghidra 12.2 + JDK 25 usado pelo REA no Windows.
- Repositório Ripcord: `C:\Users\kelve\Documents\Antigravity\Ripcord` (código-fonte Rust, `docs/`, `docs/wiki/`).

> **Aviso:** os documentos desta wiki são um estudo técnico de interoperabilidade e UX. Recursos do OpenAI Skydive, ChatGPT/Codex e Vovy são propriedade de seus respectivos donos; o Ripcord é um projeto independente sob `MIT OR Apache-2.0`, sem afiliação com OpenAI ou Vovy.
