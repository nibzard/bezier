# bezier

Ultra-compact (`~102 KB`), zero-dependency **`#![no_std]` Rust + Metal GPU** fullscreen pseudo-screensaver for macOS Apple Silicon.

Designed to protect your display and keep macOS awake during overnight agent runs without locking the session or interfering with scripts that launch full-screen apps like Blender or Google Chrome.

## Features

- **7 generative math modes + smooth random morphing:**
  1. `bezier` — classic bouncing 4-point closed C¹ Bézier ribbon
  2. `superformula` — morphing Gielis Superformula layered tunnels
  3. `attractor` — 3D Aizawa chaotic strange attractor (RK4)
  4. `lissajous` — drifting multi-frequency harmonograph knots
  5. `maurer` — crystalline Maurer Rose moiré webs
  6. `epicycle` — blooming Fourier epicycle mandalas
  7. `pendulum` — chaotic twin double-pendulum Bézier ribbons
- **Smooth geometric contour morphing + hardware Screen blending** (`kCGBlendModeScreen` / Metal blend hardware) with ergonomic full-screen drift so every edge and corner is swept over time.
- **Overnight power & screen protection:**
  - Runs `caffeinate -d -i -w <pid>` by default (keeps display + system awake, auto-exits cleanly).
  - Dims the MacBook display backlight to `0.0` via `DisplayServices` and always restores your saved brightness on exit.
  - Auto-throttles to `2 FPS` + `1×` Metal drawable scale when dimmed (`~0.1%` CPU, `0` idle wakeups) and `24 FPS` full Retina when visible (`~1.1%` CPU).
  - Pauses rendering completely (`0%` CPU) whenever another app takes focus.
- **Script-friendly:** Normal window level (`NSNormalWindowLevel`) so scripts can open Blender, Chrome, or other apps full screen and return cleanly with `bezier show`.

## Build & Install

Requires macOS (Apple Silicon) with Rust and Xcode Command Line Tools:

```sh
cargo install --path .
```

## Usage

```sh
# Start overnight mode in background (random morph, caffeinate ON, backlight -> 0.0)
bezier start

# Preview with backlight kept on (Space/b toggles 0.0 live)
bezier start --no-dim

# Pick a specific mode or adjust transition timing
bezier start --no-dim --mode maurer
bezier start --no-dim --cycle-secs 15 --blend-secs 4

# Script helpers: open an app fullscreen, wait for exit, then return to bezier
bezier open Blender --fullscreen --wait
bezier open "Google Chrome" --fullscreen --wait -- https://example.com

# Return focus & dimming to the running screensaver manually
bezier show

# Stop remotely or from any shell (restores backlight & stops caffeinate)
bezier stop
```

## Controls While Running

- `Esc` / `q` / `Cmd+Q` / `Ctrl+C` — exit cleanly, restore backlight, stop `caffeinate`
- `Space` / `b` — toggle display backlight between `0.0` and saved brightness
- `Tab` / `m` / `←` / `→` — smoothly morph to next / previous math mode
- `1`–`7` — morph directly to mode 1–7
