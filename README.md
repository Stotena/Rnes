# Rnes

Rnes is a portable NES emulator for Windows, written in Rust with an
[egui](https://github.com/emilk/egui) interface. It plays `.nes` and `.zip`
ROMs, keeps a folder-backed game library, and works with the classic Jnes
cheat database format.

![Rnes welcome screen](docs/screenshots/welcome.png)

## Features

- **NES core**: 6502 CPU, PPU, five-channel APU, two controller ports, DMA,
  and cartridge mappers NROM, MMC1, UxROM, CNROM, MMC3, AxROM, GxROM and
  Camerica.
- **Folder library**: point Rnes at one or more folders. Every `.nes` and
  `.zip` below them, including subfolders, appears in a searchable library.
- **Cheats out of the box**: a curated cheat collection is compiled into the
  executable. Import a `Jnes.cht` file to use your own collection instead.
- **Game Genie and Pro Action Replay** codes, multi-code groups, and manual
  codes.
- **Save states** in ten slots, battery saves, IPS patching, and ZIP loading.
- **Custom dark interface** with a coral accent, a folder sidebar, modal
  dialogs, and a distraction-free game view.
- **Screenshots and fullscreen** with F11 / F12, plus a CLI screenshot mode
  for testing the interface without a human.

## Download

Grab the latest `Rnes-<version>-win64.zip` from
[Releases](https://github.com/Stotena/Rnes/releases), unpack it anywhere, and
run `rnes.exe`. No installer or runtime is required. Rnes is portable: its
settings, saves and screenshots stay in the same folder as the executable.

## Quick start

1. Start Rnes and choose **Open ROM** for a single game, or **Add folder**.
2. Every ROM under that folder is scanned recursively. Use the sidebar folder
   list or **Library** (`Ctrl+L`) to browse, filter and search.
3. Click a game to play. Rnes remembers recent games and the last folder.

![Rnes library](docs/screenshots/library.png)

## Using cheat databases

Rnes understands the Jnes cheat database format:

```ini
[BF679159-00000000]
Name=Mega Man 2 (U)
Code0=00A2-09,Infinite\Lives
Note0=Turn this off to refuel
```

A collection is built into the executable, so cheats are available offline
with nothing to install. To use a different collection:

1. Open **Cheats** while a game is running, then **Change...**.
2. Pick your `Jnes.cht`. Rnes stores the location and loads it automatically
   from then on.
3. Matching cheats appear under **Available for this game** with **Add** and
   **Add all** buttons.

Rnes also auto-discovers a collection in these places:

- next to `rnes.exe`, or in a `cheats` subfolder beside it
- the working directory
- the path in the `RNES_CHEAT_DB` environment variable

Original Jnes used a historical CRC variant that is not the standard iNES
CRC-32. Rnes tries both CRCs first and then falls back to title matching that
ignores region, revision and dump tags, so databases still work with
GoodNES-style names.

The bundled collection is third-party data. See
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

![Rnes cheats](docs/screenshots/cheats.png)

## Controls

| Action | Key |
| --- | --- |
| D-pad | Arrow keys |
| A / B | Z / X |
| Start / Select | Enter / Shift |
| Turbo A / Turbo B | C / V |
| Fast-forward | Space |
| Pause | P |
| Reset console | Ctrl+R |
| Save / load state | F5 / F8 |
| Previous / next save slot | F6 / F7 |
| Fullscreen | F11 |
| Screenshot | F12 |
| Open ROM | Ctrl+O |
| Library | Ctrl+L |
| Leave fullscreen or close a dialog | Esc |

Player 2 uses W / A / S / D for the D-pad, F / G for A / B, Q / E for
Select / Start, and R / T for turbo. Every binding can be changed in
**Settings > Controls**.

![Rnes settings](docs/screenshots/settings.png)

## Command line

```
rnes [OPTIONS] [ROM]

  -r, --rom <FILE>         Load a .nes or .zip ROM at startup
  -s, --screenshot <FILE>  Render the interface, save a PNG, then exit
      --frames <N>         Frames to render before the screenshot (default 24)
      --paused             Start with the console paused
      --fullscreen         Start in fullscreen
      --view <NAME>        Open settings, audio, controls, files, cheats,
                           library or about
  -h, --help               Show this help
  -V, --version            Show the version
```

Examples:

```powershell
rnes --rom "C:\Games\Contra (U).nes"
rnes --rom "C:\Games\Contra (U).nes" --view cheats --screenshot shots\cheats.png
rnes --view library --screenshot shots\library.png --frames 30
```

## Portable data

Everything Rnes writes stays in the folder that contains `rnes.exe`:

- `settings.json`: preferences, recent games, library folders, cheat profiles.
- `saves\*.rns`: save states.
- `saves\*.sav`: battery-backed cartridge saves.
- `screenshots\*.png`: F12 captures, unless you choose another folder in
  **Settings > Files**.
- `cheats.cht` or `cheats\cheats.cht`: optional external cheat collection.

Nothing is installed and nothing is written outside that folder. Move or
delete the folder and no traces are left behind. To keep the data elsewhere,
for example on a USB stick, set the `RNES_HOME` environment variable to a
directory.

## Building

Requires a recent stable Rust toolchain (1.88 or newer).

```powershell
cargo build --release
cargo test
```

The executable lands at `target\release\rnes.exe`. `cargo test` covers the
CPU and cartridge parsing, the library scanner, cheat database parsing and
matching, per-game cheat persistence, controller bindings, and the test ROM.

To build the release archive:

```powershell
powershell -ExecutionPolicy Bypass -File tools\package.ps1
```

The zip lands in `dist\`.

## Compatibility notes

Rnes is an independent emulator, not a cycle-accurate preservation project.
The CPU is stepped per instruction and the PPU is stepped by cycle counts, so
most games in the supported mapper list run, but timing-sensitive titles may
not behave exactly like a front-loading NES. The following are not supported
yet:

- mappers outside the list above, including MMC5, VRC and FME-7
- NSF playback
- gamepads and other physical controllers
- netplay, rewind and shader packs

## Project layout

```
src/            emulator core, application state, UI theme and widgets
assets/         bundled cheat collection
docs/           screenshots used by this README
tools/          test ROM, ROM generator and release packaging script
.github/        CI and tagged release workflows
```

## Credits

Rnes is created by [Stotena](https://github.com/Stotena). Source and releases
live at [github.com/Stotena/Rnes](https://github.com/Stotena/Rnes).

The emulator's design and feature set were informed by the reference NES core
at [honkinglin/rnes](https://github.com/honkinglin/rnes), a wgpu/winit
implementation. Thanks to its authors for the reference. Rnes itself is an
independent implementation built on egui with its own code, and does not
bundle or include their source.

The cheat database format is compatible with Jnes by Gent. The database itself
is third-party data and is covered in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). NES is a trademark of
Nintendo; this project is not affiliated with Nintendo.

![Rnes About dialog](docs/screenshots/about.png)

## License

Rnes is released under the MIT License. See [LICENSE](LICENSE).
