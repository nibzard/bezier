# bezier

**A ~119 KB `#![no_std]` Rust + Metal GPU fullscreen screensaver built for overnight AI agent runs on macOS.**

![bezier Metal GPU screensaver with subtle agent status whisper](assets/preview.png)

> **Give this to your agent:**
> ```text
> Install bezier and its agent skill from https://github.com/nibzard/bezier (curl binary to ~/.local/bin/bezier and save skills/bezier/SKILL.md to ~/.agents/skills/bezier/SKILL.md), then use it to keep this Mac awake with backlight at 0 during long runs.
> ```

Keeps macOS awake (`caffeinate -d -i`), dims the display backlight to `0.0` (restored on exit), stays strictly single-instance (`flock`), runs at **`~0.1%` CPU / `0` idle wakeups** when dimmed (`0%` when another app is in front), pulses organically with live CPU load, and sweeps 100% of the display across 7 smoothly morphing math modes.

## Install

```sh
mkdir -p ~/.local/bin && curl -fsSL https://github.com/nibzard/bezier/releases/latest/download/bezier-macos-arm64 -o ~/.local/bin/bezier && chmod +x ~/.local/bin/bezier
```

Install the agent skill too (Claude Code / Codex / Antigravity):

```sh
mkdir -p ~/.agents/skills/bezier && curl -fsSL https://raw.githubusercontent.com/nibzard/bezier/main/skills/bezier/SKILL.md -o ~/.agents/skills/bezier/SKILL.md
```

Or build from source:

```sh
cargo install --git https://github.com/nibzard/bezier
```

## Usage

```sh
bezier start                                     # overnight mode (random morph, caffeinate ON, backlight -> 0.0)
bezier start --for 8h --ac-only                  # auto-exit after 8h; only hold sleep lock on AC power
bezier start --no-dim                            # preview at 24 FPS Retina (Space/b toggles 0.0)
bezier note "rendering 4/10"                     # subtle drifting whisper shown when peeking (Space/b)
bezier run -- make render                        # run any command, then return to bezier on exit
bezier open Blender --fullscreen --wait          # open GUI app fullscreen, return to bezier on close
bezier show                                      # bring running bezier back to front & re-dim
bezier stop                                      # stop cleanly & restore backlight
```

## Controls

- `Esc` / `q` / `Cmd+Q` — quit and restore backlight
- `Space` / `b` — toggle backlight (`0.0` ↔ saved)
- `h` — toggle subtle `awake · cpu · note` whisper while visible
- `Tab` / `m` / `←` / `→` / `1`–`7` — morph across the 7 modes (`bezier`, `superformula`, `attractor`, `lissajous`, `maurer`, `epicycle`, `pendulum`)
