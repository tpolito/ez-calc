# ez-calc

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

## Blood version

`blood/` holds a port of the whole app to [Blood](https://github.com/anomalyco/blood) 0.0.19: the engine (including the parts of fend it needs), the CLI and the desktop app. It reads the same scratch file and settings. [bench/RESULTS.md](bench/RESULTS.md) compares the two.

| Package | Purpose |
|---|---|
| `blood/fend` | Port of fend-core: numbers, units, expression language |
| `blood/engine` | Calculation engine |
| `blood/pad` | Editor and Vim mode, without UI |
| `blood/app` | Desktop app |
| `blood/cli` | `ez-calc-cli` |
| `blood/bench` | Benchmark and comparison tools |

```sh
cd blood && blood test && blood build cli.main -o dist/ez-calc-cli
../scripts/build-blood-app.sh        # desktop app into blood/dist (Linux x86-64)
```

Not the same as in the Rust version: the font is typed by name instead of picked from a list, comments are not italic, the system's light/dark setting is read once at startup, and macOS is untested.
