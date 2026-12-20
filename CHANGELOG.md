# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.3.0] - 2026-12-20

### Added

- Random slots: a schedule slot can use a speed range (for example 1–2 MB/s) instead of a fixed limit. The speed jumps to random values within the range, and each value lasts a random time, from 1 minute up to half the slot (at most 90 minutes). The sequence is different every day, so downloads never follow the same daily pattern, and it doesn't change when the app restarts.
- "Vary start and end": a slot's start and end times can shift randomly by up to ± the chosen minutes each day. Full-day slots (same start and end time) are never shifted.

### Changed

- Schedule-change notifications are only shown when entering or leaving a slot, not on every random speed change.

## [1.2.0] - 2026-12-18

### Added

- Activity history: each module (and StreamFab as a whole on the Dashboard) shows a chart of its average speed and expected limit over the last 6 hours, 24 hours or 7 days, so you can check when it was downloading and whether it kept the expected speed. History is saved per minute and kept for 7 days.

### Changed

- Prime Video now includes the Akamai domains (`akamaized.com`, `akamaized.net`, `akamaihd.net`) by default; they are added to existing configurations automatically.
- Cleaner domain list for each module: built-in domains now ship with the app and update with each release. They sit in a collapsible "Built-in" section where each one can be turned off, and the domains you add are listed separately.

### Fixed

- The speed, limit and edit columns in the Modules list are now aligned across all rows.

## [1.1.0] - 2026-12-17

### Changed

- English is now the default language for new installations, both in the app and in the installer.
- The installer is available in English and Spanish and follows the Windows display language.

### Notes

- Existing installations keep their current language. It can be changed at any time in **Settings → Language**.

## [1.0.0] - 2026-12-17

First stable release.

### Added

- Per-application bandwidth limiting for StreamFab (`StreamFab64.exe`, `QCef.exe`, `ffmpeg.exe`…) without affecting any other software.
- Traffic shaping based on WinDivert: TCP receive-window clamping plus a GCRA delay queue, for smooth and precise limits without packet loss.
- Per-service limits for Netflix, Prime Video, Disney+, HBO Max, Apple TV, SkyShowTime, Crunchyroll and DAZN, detected through the TLS SNI. Custom services can be defined by domain.
- Weekly schedule with time slots and an all-day default limit.
- Live dashboard with a real-time speed chart, the limit currently applied and active connections.
- Automatic start and stop together with StreamFab, with no configuration needed in StreamFab.
- System tray mode, desktop notifications and start with Windows through a scheduled task (no UAC prompt at every login).
- English and Spanish user interface.

[1.2.0]: https://github.com/davamudev/streamfab-limiter/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/davamudev/streamfab-limiter/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/davamudev/streamfab-limiter/releases/tag/v1.0.0
