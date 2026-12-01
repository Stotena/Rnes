# Changelog

All notable changes to Rnes are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions use
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.7.1] - 2026-11-30

### Fixed

- The library search field no longer draws the magnifier over the text, and a
  clear button appears once a query is typed.
- Settings is tall enough for the Display tab, so the last toggle is no longer
  cut off. Longer tabs scroll with a visible scrollbar.
- The About dialog fits on short screens and scrolls instead of running past the
  bottom edge.
- The cheats list shows whole cards instead of clipping the next one in half.
- Continue Playing paths shorten at the end of the file name instead of showing
  an ellipsis in the middle of a word.
- Palette preview swatches sit closer together.
- CLI screenshot mode reports the console refresh rate instead of 0 FPS.

## [1.7.0] - 2026-11-30

First public release.

### Added

- NES core with 6502 CPU, PPU, five-channel APU, DMA and two controller ports.
- Mappers: NROM, MMC1, UxROM, CNROM, MMC3, AxROM, GxROM and Camerica.
- Folder library with recursive scanning, search, folder filters and recent
  games.
- Bundled cheat collection plus external Jnes-format `.cht` support.
- Game Genie and Pro Action Replay codes, multi-code groups and manual codes.
- Ten save-state slots, battery saves, IPS patching and ZIP loading.
- Portable settings, saves and screenshots beside the executable.
- Configurable keyboard bindings for two players, turbo fire and fast-forward.
- Fullscreen, screenshots and a CLI screenshot mode for UI testing.
- Windows release archive with README, license and third-party notices.

### Changed

- About dialog lists the mappers that are actually supported.
- README now matches the implementation instead of advertising unsupported
  mappers and storage paths.

### Fixed

- Save-slot cycling now reaches all ten slots.
- Changing the game palette while paused now refreshes the picture immediately.
- Settings shows a live palette preview so the choice is visible without a ROM.
- Removed em dashes and curly quotes from interface text.
- The library no longer labels ROM size as "play".

## [1.0.0]

Internal prototype. Not publicly released.
