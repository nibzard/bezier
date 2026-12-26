---
name: bezier
description: Control the local bezier Metal screensaver during overnight or long-running macOS agent jobs — keep the Mac awake with backlight at 0, whisper agent status notes, yield cleanly when opening GUI apps like Blender or Chrome full screen, and return focus to the screensaver when done.
---

# Bezier (Overnight Agent Screensaver)

`bezier` is an ultra-compact (`~102 KB`) single-instance Metal GPU fullscreen screensaver for macOS designed for overnight AI agent runs. It keeps the Mac awake (`caffeinate -d -i`), sets the display backlight to `0.0` (restored cleanly on exit), runs at `~0.1%` CPU when dimmed (`0%` CPU while another app is focused), and pulses organically with host CPU load.

## When to use

- Before starting a long unattended or overnight run (to protect the display and keep the Mac awake without locking the session).
- Around GUI automation, headless/headed browser tasks (Chrome, Playwright), or 3D renders (Blender) that need a full-screen window and then should hand the screen back to `bezier`.
- To post a short status whisper visible only when the user peeks (`Space`/`b`).

## Commands

```sh
# Start overnight mode (single-instance, random smooth morph, caffeinate ON, backlight -> 0.0)
bezier start

# Optional overnight guardrails: auto-stop after 8h, or only prevent sleep on AC power
bezier start --for 8h --ac-only

# Post or clear a 1-line status whisper (shown faintly only when the user peeks with Space/b)
bezier note "house · rendering 4/10"
bezier note --clear

# Wrap any CLI/GUI command: runs it, then automatically returns focus & dimming to bezier
bezier run -- blender --python render.py
bezier run --bright -- playwright test

# Open a macOS GUI app fullscreen, wait for it to close, then return to bezier
bezier open Blender --fullscreen --wait
bezier open "Google Chrome" --fullscreen --wait -- https://example.com

# Return focus & backlight dimming to the running screensaver after a GUI step
bezier show

# Stop cleanly and restore saved backlight brightness
bezier stop
```

## Notes for agents

- `bezier` is single-instance (`flock` on `/tmp/bezier-screensaver.lock`): calling `bezier start` when already running safely focuses the existing process without clobbering saved brightness.
- Do **not** pass `--no-dim` during unattended overnight runs unless the user explicitly asked to watch the curves; default dimming (`0.0`) keeps CPU at `~0.1%` and saves backlight wear.
- While another app (e.g., Blender or Chrome) is focused in front of `bezier`, `bezier` automatically pauses rendering (`0%` CPU). Call `bezier show` when the GUI step finishes.
