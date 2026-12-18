<div align="center">

<img src="design/logo.svg" alt="StreamFab Limiter logo" width="112" />

# StreamFab Limiter

**Cap StreamFab's bandwidth without slowing down anything else on your PC.**

[![Release](https://img.shields.io/github/v/release/davamudev/streamfab-limiter?style=flat-square&color=7b2ff7)](https://github.com/davamudev/streamfab-limiter/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/davamudev/streamfab-limiter/release.yml?branch=master&style=flat-square&label=release)](https://github.com/davamudev/streamfab-limiter/actions/workflows/release.yml)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078d4?style=flat-square)
![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-ff3e00?style=flat-square&logo=svelte&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-stable-000000?style=flat-square&logo=rust&logoColor=white)
[![License](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

[Download](https://github.com/davamudev/streamfab-limiter/releases/latest) · [How it works](#-how-it-works) · [Development](#-development)

</div>

---

## ✨ Features

- 🎯 **Per-app shaping** — only StreamFab's traffic is limited (`StreamFab64.exe`, `QCef.exe`, `ffmpeg.exe`…). Browsers, games and calls keep full speed.
- 🕒 **Schedules** — set an all-day limit or create time slots (e.g. unlimited at night, 20 Mbps during work hours).
- 📺 **Per-service limits** — separate caps for Netflix, Prime Video, Disney+, HBO Max, Apple TV, SkyShowTime, Crunchyroll, DAZN, or any custom module you define by domain.
- 📈 **Live dashboard** — real-time speed chart, applied limit and active connections.
- 🗓️ **Activity history** — per-module chart of the last 6 h, 24 h or 7 days: see when each service was downloading and whether it held the expected speed.
- ⚡ **Zero configuration in StreamFab** — no proxy, no settings to change. The limiter starts when StreamFab opens and stops when it closes.
- 🖥️ **Tray app** — runs quietly in the system tray, with optional notifications and start with Windows (via a scheduled task, so there is no UAC prompt on every login).
- 🌍 **English & Spanish** UI.

## 📦 Installation

1. Download the latest `StreamFab.Limiter_x.y.z_x64-setup.exe` from [Releases](https://github.com/davamudev/streamfab-limiter/releases/latest).
2. If an older version is running, close it with **Exit** from the tray icon.
3. Run the installer, open the app and accept the administrator prompt.

> [!NOTE]
> Administrator rights are required because packet interception relies on the WinDivert kernel driver.

## 🔧 How it works

StreamFab Limiter uses the [WinDivert](https://reqrypt.org/windivert.html) driver to intercept the connections owned by processes running from StreamFab's install folder.

| Technique | What it does |
|---|---|
| **TCP window clamping** | Shrinks the receive window in the ACKs your PC sends, so the server only transmits at the allowed rate — no packet loss, no retransmissions. |
| **Delay queue (GCRA)** | Paces packets precisely and smooths out bursts. |
| **Drop** | Safety valve only, used if a connection's queue overflows. |
| **SNI classification** | Each connection is assigned to a service by reading the server name in the TLS ClientHello. |

```mermaid
flowchart LR
    SF[StreamFab processes] -->|packets| WD[WinDivert]
    WD --> C{SNI → service}
    C --> W[TCP window clamp]
    W --> Q[GCRA delay queue]
    Q --> NET((Network))
```

## 🛠️ Development

**Requirements:** Windows x64, [Rust](https://rustup.rs/) (stable, MSVC toolchain) and Node.js 20+.

```powershell
npm install
npm run dev            # UI only, in the browser, with mocked data
npm run tauri dev      # full app (debug, no elevation)
cd src-tauri; cargo test
npm run tauri build    # release .exe (requires admin) + NSIS installer
```

Debug builds don't request elevation. To exercise the engine, run `src-tauri\target\debug\streamfab-limiter.exe` as administrator.

### Project structure

```
src/                     Svelte 5 UI (pages, components, i18n, store)
src-tauri/
├── src/
│   ├── shaper.rs        Engine: TCP window, delay queue, connection tracking
│   ├── windivert.rs     Dynamic binding to WinDivert.dll
│   ├── packet.rs        IPv4/IPv6, TCP and UDP parsing
│   ├── sni.rs           TLS SNI extraction
│   ├── limiter.rs       GCRA rate limiter
│   ├── schedule.rs      Time slots
│   ├── streamfab.rs     StreamFab processes, TCP table and StreamFab.ini
│   ├── autostart.rs     Startup scheduled task
│   └── config.rs        Settings and default services
└── windivert/           WinDivert 2.2.2 (x64)
```

## 🚀 Release workflow

| Branch | Purpose |
|---|---|
| `develop` | Default branch for day-to-day work. Pull requests and pushes run the CI checks. |
| `master` | Stable. Every merge from `develop` builds the installer and publishes a GitHub release tagged `v<version>`. |

To ship a new version on `develop`:

1. Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Add a section for it to [`CHANGELOG.md`](CHANGELOG.md) — it becomes the release notes (preview with `node scripts/release-notes.mjs`).
3. Open a pull request from `develop` to `master` and merge it.

## 📄 License

[MIT](LICENSE). WinDivert is bundled under its own license (LGPLv3 / GPLv2) — see [`src-tauri/windivert/LICENSE-WinDivert.txt`](src-tauri/windivert/LICENSE-WinDivert.txt).

<sub>StreamFab is a trademark of its respective owner. This project is not affiliated with or endorsed by DVDFab / StreamFab.</sub>
