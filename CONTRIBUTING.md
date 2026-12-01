# Contributing to Rnes

Thanks for taking a look. Rnes is a small Rust project, so the process is
deliberately light.

## Before you start

- Open an issue for a bug or a feature so the approach can be agreed first.
- Keep pull requests focused. One fix or feature per PR is easier to review.
- Do not include ROM files, BIOS files, screenshots of copyrighted games, or
  cheat collections you do not have permission to redistribute.

## Building and testing

```powershell
cargo build --release
cargo test
```

Please run `cargo test` before opening a pull request. If you touch the UI,
also run the screenshot smoke test:

```powershell
cargo run --release -- --view library --screenshot shots\library.png --frames 40
```

## Code style

- Match the existing structure and naming in `src/`.
- Keep comments for non-obvious decisions, not for restating code.
- Avoid adding dependencies unless they remove more code than they add.
- UI text should use plain ASCII punctuation: commas, semicolons and periods
  instead of em dashes, and straight quotes instead of curly quotes.

## Commit messages

Use short imperative subjects, for example:

```
Fix save-slot cycling
Add mapper 71 support
```

## Reporting bugs

Include the Rnes version, Windows version, the mapper shown in the sidebar,
and steps to reproduce. A screenshot of the About dialog helps. Do not attach
a ROM unless you own it and are allowed to share it.
