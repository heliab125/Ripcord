<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/ripcord-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="../../assets/ripcord-logo-light.png">
  <img alt="Ripcord" src="../../assets/ripcord-logo-light.png" width="300">
</picture>

# Ripcord

**Нативное управление рабочим столом на Rust с открытым исходным кодом для Linux, macOS и Windows.**
**Любая модель. Один бинарник ~10–14 MB. Мгновенная пауза при перехвате и локальное подтверждение.**

> Ripcord is an independent fork of [DeskDive](https://github.com/lymvista/DeskDive) by lymvista, maintained by heliab125. See [NOTICE](../../NOTICE) for attribution.

<sub>Обновляетесь с v0.3? Изучите <a href="https://github.com/heliab125/Ripcord/discussions">руководство по обновлению и архитектуре v0.4.0 в Discussions</a>.</sub>

<p>
  <a href="../../README.md">English</a> |
  <a href="../../README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.ko.md">한국어</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.pt-BR.md">Português</a> |
  Русский
</p>

<p>
  <a href="https://github.com/heliab125/Ripcord/releases/tag/v0.4.1-ripcord.1"><img alt="Release v0.4.1-ripcord.1" src="https://img.shields.io/badge/release-v0.4.1-ripcord.1-D94E28?style=flat-square"></a>
  <a href="../../LICENSE-MIT"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-111214?style=flat-square"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20|%20macOS%20|%20Windows-555555?style=flat-square">
  <a href="../../skills/ripcord/SKILL.md"><img alt="Works with Claude Code, Codex, OpenCode, Cursor" src="https://img.shields.io/badge/works%20with-Claude%20Code%20|%20Codex%20|%20OpenCode%20|%20Cursor-111214?style=flat-square"></a>
</p>

<img alt="Ripcord управляет Google Chrome и Excalidraw с прозрачным HUD, шлюзом подтверждения и мгновенной остановкой" src="../../assets/ripcord-demo.gif" width="880">

<sub>Живой захват X11 в Google Chrome и Excalidraw: прозрачный HUD исключается из кадров, явный запрос `Confirm action?` перед очисткой холста, отклик `Stop` `10.74 ms` и `Cancel` `15.89 ms`.</sub>

</div>

Ripcord дает любой ИИ-модели (или вашему текущему агенту для кода) наблюдение за экраном с низкой задержкой, управление указателем и клавиатурой и клик-сквозные оверлеи без оболочки Electron и без требования CUDA. Физическое движение мыши или нажатие клавиши мгновенно ставит выполнение на паузу, а рискованные действия ждут локального клика по `Confirm`, который внешние MCP-клиенты не могут подтвердить или обойти.

---

## Установка

### Настройка через агента для кода

Вставьте этот запрос в Claude Code, Codex, OpenCode или Cursor (либо добавьте навык командой `npx skills add heliab125/Ripcord`):

```text
Read https://raw.githubusercontent.com/heliab125/Ripcord/main/skills/ripcord/SKILL.md and set up Ripcord for me. Install the binary, run `ripcord doctor --json`, and register it with `ripcord connect <claude-code|codex|opencode|cursor>` without changing existing providers or environment variables.
```

### Прямая установка

```sh
# Linux или macOS (релизные архивы Linux включают поддержку Wayland)
curl -fsSL https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.sh | sh

# Из исходного кода (Rust 1.89+; на Linux добавьте --features wayland)
cargo install --locked --git https://github.com/heliab125/Ripcord
```

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/heliab125/Ripcord/main/scripts/install.ps1 | iex
```

Официальные готовые бинарники и файл `SHA256SUMS` публикуются только в [GitHub Releases](https://github.com/heliab125/Ripcord/releases) и индексируются на [heliab125.github.io/Ripcord/ru/](https://heliab125.github.io/Ripcord/ru/). Сторонние сайты загрузок и пакеты сообщества не аффилированы с проектом и могут содержать устаревшие версии; проверяйте архивы по `SHA256SUMS` перед запуском.

<details>
<summary>Прямые загрузки релиза v0.4.1 и заметки для первого запуска</summary>

| Платформа | Архив (`SHA256SUMS` рядом) | Target triple |
| --- | --- | --- |
| Windows x64 | [`ripcord-x86_64-pc-windows-gnu.zip`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/ripcord-x86_64-pc-windows-gnu.zip) | `x86_64-pc-windows-gnu` |
| macOS Apple Silicon | `ripcord-aarch64-apple-darwin.tar.gz` | `aarch64-apple-darwin` |
| macOS Intel | `ripcord-x86_64-apple-darwin.tar.gz` | `x86_64-apple-darwin` |
| Linux x86_64 | `ripcord-x86_64-unknown-linux-gnu.tar.gz` | `x86_64-unknown-linux-gnu` |
| Linux ARM64 | `ripcord-aarch64-unknown-linux-gnu.tar.gz` | `aarch64-unknown-linux-gnu` |

> **Fork note:** release `v0.4.1-ripcord.1` publishes a self-contained Windows x64 binary (GNU build); on Linux/macOS use `scripts/install.sh` or `cargo install --locked --git https://github.com/heliab125/Ripcord` (builds from source) until CI publishes those assets.


- **Windows**: бинарники пока не имеют подписи Authenticode. Сверьте хэш по [`SHA256SUMS`](https://github.com/heliab125/Ripcord/releases/download/v0.4.1-ripcord.1/SHA256SUMS) и при предупреждении SmartScreen нажмите **Подробнее -> Выполнить в любом случае**.
- **macOS**: после проверки `SHA256SUMS` снимите карантин (`xattr -d com.apple.quarantine "$(command -v ripcord)"`) и выдайте разрешения Screen Recording и Accessibility. См. [docs/macos.md](../../docs/macos.md).
- **Linux X11 / Wayland**: релизные архивы включают `--features wayland` и собраны под `GLIBC 2.39` (Ubuntu 24.04). Пользователям KDE Plasma следует один раз выполнить `ripcord register`. См. [docs/wayland.md](../../docs/wayland.md).

</details>

---

## Использование

| Режим | Команда запуска | Описание |
| --- | --- | --- |
| **Автономный** | `ripcord ui`<br>`ripcord run --text-only` | Мастер настройки из 3 шагов, 7 языков интерфейса (включая русский), консольный интерфейс из 4 экранов (`Live`, `Models`, `Activity`, `System`), опциональная локальная запись экрана, голосовые и текстовые сессии. |
| **MCP для агентов** | `ripcord connect claude-code`<br><sub>Также: `codex`, `opencode`, `cursor`</sub> | Регистрирует `ripcord mcp` без изменения текущих провайдеров (6 инструментов: `desktop_observe`, `desktop_act`, `overlay_annotate`, `session_status`, `session_resume`, `session_stop`). |
| **CLI и локальный ACP** | `ripcord doctor --json`<br>`ripcord uplink list` | 19 команд с `--json` (`provider`, `credential`, `daemon`, `session`, `record`, `memory`, `usage`, `history`) и локальные ACP-каналы для `qwen`, `gemini`, `claude-agent-acp`, `codex-acp` и `qodercli`. |

Подробные примеры находятся в [docs/cli-and-tui.md](../../docs/cli-and-tui.md) и [docs/configuration.md](../../docs/configuration.md). Для проверки системы без API-ключей выполните `ripcord doctor --json` или `ripcord self-check`.

---

## Архитектура

![Четырехслойная архитектура Ripcord v0.4](../../assets/ripcord-how-it-works.png)

Ripcord разделен на четыре слоя: точки входа (`ui`, `cli`, `mcp`, `uplink`, нативный HUD и трей), резидентный демон с единственным писателем и локальным шлюзом безопасности, 5-ролевой роутер инференса (`Speech`, `Brain`, `Decide`, `Motor`, `Verify`, где обязателен только `Brain`, а значения по умолчанию для `motor` и `verify` работают без CUDA) и четыре унифицированных бэкенда ОС (`X11`, `Wayland`, `macOS`, `Windows`). Подробнее см. в [docs/architecture.md](../../docs/architecture.md) и [инженерной заметке о v0.4.0](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/ru/).

---

## Безопасность и границы данных

- **Физический перехват**: сдвиг мыши за пределы мертвой зоны или нажатие любой клавиши сразу ставит автоматизацию на паузу и отпускает зажатые клавиши.
- **Мгновенная остановка**: двойной `Escape` или кнопка `Stop` на HUD немедленно останавливают сессию.
- **Локальный шлюз `Confirm`**: рискованные действия ждут клика `Confirm` в локальном оверлее. Клиенты MCP и синтетические события не могут подтвердить его. Если бэкенд указателя Wayland не подтверждает физическое происхождение клика, карточки подтверждения возвращают `Unavailable`.
- **Исключение HUD**: Ripcord скрывает собственный плавающий оверлей из кадров захвата экрана.

| Режим | Какие данные покидают машину | Назначение |
| --- | --- | --- |
| `doctor` / `self-check` / `bench` | Никаких (только TCP-проверка настроенных адресов) | Локальная машина |
| Локальный `Ollama` + Whisper + `direct` / `os` | Никаких | `127.0.0.1` / ваша локальная сеть |
| Пошаговый API (`DeepSeek`, OpenAI-compat, Anthropic) | Скриншоты без HUD + текст запроса | Настроенный endpoint |
| Живой голос и экран (`Gemini 4 Live`, `Qwen Omni`) | Аудио с микрофона + периодические кадры | Настроенный realtime API |

---

## Ripcord и OpenAI Skydive

![Сравнение Ripcord v0.4 с OpenAI Skydive](../../assets/ripcord-benchmarks.png)

| Параметр | Ripcord | OpenAI Skydive |
| --- | --- | --- |
| **Лицензия** | `MIT OR Apache-2.0` | Проприетарная |
| **Модели** | Любая модель на 5 заменяемых ролях | Только модели OpenAI |
| **Платформы** | Linux (X11 и Wayland), macOS, Windows | Приложение ChatGPT для macOS и Windows (без Linux) |
| **Поставка и стоимость** | Один бинарник ~10–14 MB; $0 локально или свои ключи | ChatGPT Pro (`$100–$500/мес`) или Business Premium (`$125/мес`); акция Plus / Business Standard 1 ч/нед до 2 января 2027 |
| **Интерфейсы** | TUI (7 языков), CLI из 19 команд (`--json`), MCP, локальный ACP | Потребительский графический клиент |

*Данные сравнения актуальны на 20 декабря 2026 года.*

---

## Проверка на 4 средах рабочего стола

| Среда | Размер бинарника | Ключевые замеры | Статус поддержки |
| --- | --- | --- | --- |
| **Linux X11** | `13.8 MiB` | Захват 1080p `5.74 ms`, отклик `Stop` `10.74 ms`, указатель Dexter `24.83 ms` | Полный захват, ввод, HUD и подтверждение; GPU-воркеры опциональны |
| **Linux Wayland** | `13.8 MiB` | KWin `ScreenShot2` `21.24 ms`, живое переключение масштаба Sway `1.0 <-> 1.5` | Включен в релизы Linux; подтверждение остается fail-closed там, где недоступен физический источник (`--session x11` запускает XWayland) |
| **macOS Apple Silicon** | `10.2 MiB` | Освобождение управления `5.57–10.63 ms p50` на 5 сценариях (Apple M4) | Снять карантин и выдать разрешения Screen Recording + Accessibility |
| **Windows 10/11** | `11.4 MiB` | Многослойный HUD (`100%`/`150%` DPI), восстановление трея, запуск демона из TUI `~872 ms` | Одновременные мониторы со смешанным DPI запланированы в `v0.4.x` |

Подробная методика, тесты Decider и заметки по платформам находятся в [docs/benchmarks.md](../../docs/benchmarks.md).

---

## Документация и сообщество

- **Руководства**: [Архитектура](../../docs/architecture.md) · [Конфигурация (`v1` и миграция с `v0.3`)](../../docs/configuration.md) · [CLI, TUI и ACP](../../docs/cli-and-tui.md) · [Бенчмарки и заметки](../../docs/benchmarks.md) · [macOS](../../docs/macos.md) · [Wayland и X11](../../docs/wayland.md)
- **Сайт и индекс для ИИ**: [Сайт (ru)](https://heliab125.github.io/Ripcord/ru/) · [Заметка об архитектуре v0.4.0 (7 языков)](https://heliab125.github.io/Ripcord/notes/v0-4-architecture/ru/) · [`llms.txt`](https://heliab125.github.io/Ripcord/llms.txt) · [`SKILL.md`](../../skills/ripcord/SKILL.md)
- **Сообщество и правила**: [Discussions](https://github.com/heliab125/Ripcord/discussions) · [CONTRIBUTING.md](../../CONTRIBUTING.md) · [GOVERNANCE.md](../../GOVERNANCE.md) · [CODE_OF_CONDUCT.md](../../CODE_OF_CONDUCT.md) · [SECURITY.md](../../SECURITY.md) · [Code signing policy](../../SECURITY.md#code-signing-policy) · [NOTICE](../../NOTICE) · [`MIT`](../../LICENSE-MIT) OR [`Apache-2.0`](../../LICENSE-APACHE)
