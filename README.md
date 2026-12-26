# bezier

Tiny (`~102 KB`) `#![no_std]` Rust + Metal GPU fullscreen math screensaver for macOS Apple Silicon. Keeps macOS awake (`caffeinate -d -i`), dims backlight to `0.0` (restored on exit), runs at `~0.1%` CPU when dimmed (`0%` unfocused), and morphs smoothly across 7 math modes with full-screen coverage.

## Install

```sh
mkdir -p ~/.local/bin && curl -fsSL https://github.com/nibzard/bezier/releases/latest/download/bezier-macos-arm64 -o ~/.local/bin/bezier && chmod +x ~/.local/bin/bezier
```

Or build from source:

```sh
cargo install --git https://github.com/nibzard/bezier
```

## Usage

```sh
bezier start                                     # overnight mode (random morph, caffeinate ON, backlight -> 0.0)
bezier start --no-dim                            # preview with backlight on
bezier open Blender --fullscreen --wait          # open app fullscreen, return to bezier on exit
bezier show                                      # bring running bezier back to front & re-dim
bezier stop                                      # stop & restore backlight
```

## Controls

- `Esc` / `q` / `Cmd+Q` — quit and restore backlight
- `Space` / `b` — toggle backlight (`0.0` ↔ saved)
- `Tab` / `m` / `←` / `→` / `1`–`7` — morph between the 7 modes (`bezier`, `superformula`, `attractor`, `lissajous`, `maurer`, `epicycle`, `pendulum`)
