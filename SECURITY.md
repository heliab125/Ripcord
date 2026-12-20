# Security Policy

## Reporting a vulnerability

If you discover a security issue in Ripcord (for example, credential leakage in logs/diagnostics, bypass of the destructive confirmation gate, unintended input injection during paused/terminated states, or overlay spoofing), please report it privately via GitHub Security Advisories on `https://github.com/heliab125/Ripcord/security/advisories/new` instead of opening a public issue.

## Security model and boundaries

Ripcord is a desktop automation tool that observes the screen and injects mouse/keyboard input under user supervision:
- **Credentials**: API keys are loaded strictly from process environment variables or `~/.config/ripcord/env` and are redacted from debug output, logs, and diagnostics. Never place literal secrets in TOML config files.
- **Physical takeover & emergency stop**: Physical mouse movement over the deadband or keystrokes outside Ripcord immediately transition a running session to `Paused` and release held synthetic inputs. Pressing `Escape` twice or clicking `Stop` locks the session (`Terminated`).
- **Destructive action gate**: Potentially destructive intents or labels freeze execution in `Reviewing`, release held inputs, and require an explicit desktop click on `Confirm` before the deadline. Timeouts always discard the proposal cleanly. When the active overlay does not support local confirmation (for example, headless or non-confirming overlays), confirmation-gated actions fail immediately without entering `Reviewing` or applying input.
- **No remote confirmation**: MCP tools and remote model responses cannot confirm, bypass, or clear a `Reviewing` gate.

## Official distribution channels

Official Ripcord binaries, install scripts, and `SHA256SUMS` are published only from `https://github.com/heliab125/Ripcord` (GitHub Releases and `main`) and indexed at `https://heliab125.github.io/Ripcord/`. Third-party download websites and community-maintained packages are unaffiliated; verify downloaded archives against the release `SHA256SUMS` on GitHub Releases before running them.

## Code signing policy

The upstream DeskDive project uses free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). This fork inherits the policy and release workflow, but binaries published by this fork are currently **unsigned** unless a maintainer configures signing; always verify downloaded archives against `SHA256SUMS` from the fork's GitHub Releases.

### Roles and responsibilities

- **Maintainer**: `@heliab125` (reviews and merges pull requests; approves releases).
- **Original upstream maintainers**: see [DeskDive](https://github.com/lymvista/DeskDive) for upstream governance and signing. Upstream design and protocol credits are recorded in [NOTICE](NOTICE).

Only release artifacts built directly from public source in this repository via GitHub Actions (`.github/workflows/release.yml`) should be published as releases of this fork.

### Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

In practice, Ripcord sends screenshots, audio, or text prompts strictly to the model endpoints explicitly configured by the user (local loopback/LAN servers or user-configured API providers). Ripcord collects no analytics, telemetry, or crash reports of its own.

