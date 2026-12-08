# ez-calc

<img width="1490" height="1012" alt="image" src="https://github.com/user-attachments/assets/d6f27c0e-ff32-44bc-b013-61a8e958a466" />

A small, fast notepad calculator in the style of Soulver and NumPad: type plain text and each line's result appears beside it.

```
Rent: $1,250 + 15%        $1,437.50
$10 for lunch × 2         $20.00
b = 120,000 ms in min     2 mins
a = (3,245.86 - 1906.00)  1,339.86
```

Features: units and conversions, percentages, variables, `sum`/`prev`/`line3` references, comments and labels, syntax highlighting, an optional Vim mode, and light/dark themes. Press F1 or `?` for the full reference.

Built with Rust, [GPUI](https://gpui.rs) ([gpui-kit](https://gpui-kit.com)) and [fend](https://github.com/printfn/fend).

## Install

Needs a recent stable [Rust](https://rustup.rs).

**Linux**

```sh
./scripts/install-linux.sh   # installs into ~/.local (bin, icon, .desktop entry)
```

**macOS**

```sh
./scripts/install-macos.sh  # ez-calc.app into ~/Applications, ez-calc-cli into ~/.local/bin
```

Override locations with `APP_DIR=/Applications` and/or `PREFIX=/usr/local`.

## Layout

| Crate | Purpose |
|---|---|
| `crates/engine` | Calculation engine (no UI) |
| `crates/app` | Desktop app |
| `crates/cli` | `ez-calc-cli file.calc`, or pipe text in; `--reference` prints the syntax reference |

Your scratch buffer is saved in your data directory as `ez-calc/scratch.calc`, and settings in your config directory as `ez-calc/settings.json`.

## Develop

```sh
cargo test --workspace
cargo run -p ez-calc
```
