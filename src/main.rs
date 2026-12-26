#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_main)]
#![cfg_attr(test, allow(dead_code))]

mod bezier;
mod sys;

use core::ffi::{CStr, c_char, c_void};
#[cfg(not(test))]
use core::ffi::c_int;

use bezier::{FrameViewC, Mode, SceneManager, eq_ascii_ci};
use sys::{BacklightGuard, CaffeinateGuard, InstanceLock, StateGuard};

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe { sys::abort() }
}

struct Config {
    mode: Option<Mode>,
    auto_cycle: bool,
    cycle_secs: f32,
    blend_secs: f32,
    fps: u32,
    dim_fps: u32,
    low_mem: bool,
    hud: bool,
    ac_only: bool,
    max_duration_secs: u32,
    trails: usize,
    brightness: Option<f32>,
    caffeinate: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: None,
            auto_cycle: true,
            cycle_secs: 25.0,
            blend_secs: 4.5,
            fps: 24,
            dim_fps: 2,
            low_mem: false,
            hud: true,
            ac_only: false,
            max_duration_secs: 0,
            trails: 26,
            brightness: Some(0.0),
            caffeinate: true,
        }
    }
}

struct AppState {
    scene: SceneManager,
    backlight: BacklightGuard,
}

extern "C" fn on_step(
    ctx: *mut c_void,
    dt: f32,
    width: f32,
    height: f32,
    cpu_load: f32,
    out_frame: *mut FrameViewC,
) {
    if ctx.is_null() || out_frame.is_null() {
        return;
    }
    let state = unsafe { &mut *(ctx as *mut AppState) };
    let frame = state.scene.step_and_build(dt, width, height, cpu_load);
    unsafe {
        *out_frame = frame;
    }
}

extern "C" fn on_toggle_backlight(ctx: *mut c_void) -> bool {
    if ctx.is_null() {
        return false;
    }
    let state = unsafe { &mut *(ctx as *mut AppState) };
    state.backlight.toggle()
}

extern "C" fn on_mode_change(ctx: *mut c_void, delta_or_index: i32, absolute: bool) {
    if ctx.is_null() {
        return;
    }
    let state = unsafe { &mut *(ctx as *mut AppState) };
    state.scene.change_mode(delta_or_index, absolute);
}

extern "C" fn on_focus_change(ctx: *mut c_void, focused: bool) -> bool {
    if ctx.is_null() {
        return false;
    }
    let state = unsafe { &mut *(ctx as *mut AppState) };
    if focused {
        state.backlight.apply_dim()
    } else {
        state.backlight.is_dimmed()
    }
}

const HELP_TEXT: &[u8] = b"\
bezier - 100 KB no_std Rust + Metal fullscreen screensaver for overnight agent runs

USAGE:
  bezier [OPTIONS]                 Run fullscreen screensaver (single-instance)
  bezier start [OPTIONS]           Start screensaver detached in background
  bezier show                      Bring running screensaver back to front & re-dim
  bezier stop                      Stop running screensaver & restore brightness
  bezier note <TEXT | --clear>     Set/clear subtle whisper shown when peeking
  bezier run [--bright] -- <CMD...>
                                   Run any command, then return to bezier on exit
  bezier open <APP> [FLAGS] [-- <ARGS>...]
                                   Open an app (e.g. Blender, Google Chrome),
                                   optionally fullscreen & wait, then return

SCREENSAVER OPTIONS:
  --mode <MODE>                    random | bezier | superformula | attractor |
                                   lissajous | maurer | epicycle | pendulum (default: random)
  --cycle-secs <N>                 Seconds per mode before morphing (default: 25)
  --blend-secs <N>                 Duration of morph & blend transition (default: 4.5)
  --for <DUR>                      Auto-exit after duration (e.g. 8h, 90m, 1h30m)
  --ac-only                        Only prevent system sleep on AC power (caffeinate -s)
  --no-dim                         Keep current display backlight (default dims to 0.0)
  --brightness <0.0..1.0>          Set explicit backlight level while running
  --no-caffeinate                  Do not run caffeinate (default: enabled)
  --no-hud                         Hide subtle awake/cpu/note whisper when visible
  --fps <N>                        Frame rate when visible (default: 24, range: 5..60)
  --dim-fps <N>                    Frame rate when backlight is 0 (default: 2, range: 1..30)
  --low-mem                        Always use 1x Metal drawable scale
  --trails <N>                     Trailing curve count (default: 26, range: 4..60)
  -h, --help                       Show this help

OPEN SUBCOMMAND FLAGS:
  --fullscreen                     Put the app's front window in macOS full screen
  --bright                         Temporarily restore backlight while app is open
  --wait                           Wait until the app closes, then run `bezier show`

CONTROLS WHILE RUNNING:
  Esc / q / Cmd+Q / Ctrl+C         Quit and restore backlight & stop caffeinate
  Tab / m / Left / Right / 1..7    Smoothly morph between the 7 math modes
  Space / b                        Toggle display backlight between 0 and saved level
  h                                Toggle subtle awake/cpu/note whisper overlay
";

fn arg_bytes<'a>(ptr: *const c_char) -> &'a [u8] {
    if ptr.is_null() {
        b""
    } else {
        unsafe { CStr::from_ptr(ptr).to_bytes() }
    }
}

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: c_int, argv: *const *const c_char) -> c_int {
    let args: &[*const c_char] = if argc > 1 && !argv.is_null() {
        unsafe { core::slice::from_raw_parts(argv.add(1), (argc - 1) as usize) }
    } else {
        &[]
    };

    if let Some(&first_ptr) = args.first() {
        let first = arg_bytes(first_ptr);
        if first == b"-h" || first == b"--help" || first == b"help" {
            sys::write_stdout(HELP_TEXT);
            return 0;
        }
        if first == b"start" {
            return sys::start_detached(&args[1..]);
        }
        if first == b"show" || first == b"return" {
            return sys::show_screensaver();
        }
        if first == b"stop" {
            return sys::stop_screensaver();
        }
        if first == b"note" || first == b"status" {
            return handle_note(&args[1..]);
        }
        if first == b"run" {
            return handle_run(&args[1..]);
        }
        if first == b"open" {
            return handle_open(&args[1..]);
        }
    }

    let cfg = match parse_config(args) {
        Ok(c) => c,
        Err(msg) => {
            sys::write_stderr(b"bezier: ");
            sys::write_stderr(msg);
            sys::write_stderr(b"\nRun `bezier --help` for usage.\n");
            return 2;
        }
    };

    run_screensaver(cfg);
    0
}

fn handle_note(args: &[*const c_char]) -> i32 {
    if args.is_empty() {
        return sys::set_note(None);
    }
    let first = arg_bytes(args[0]);
    if first == b"--clear" || first == b"-c" || first == b"clear" {
        return sys::set_note(None);
    }
    let mut joined = sys::StackStr::<200>::new();
    for (idx, &ptr) in args.iter().enumerate() {
        if idx > 0 {
            joined.push_bytes(b" ");
        }
        joined.push_bytes(arg_bytes(ptr));
    }
    sys::set_note(Some(joined.as_bytes()))
}

fn handle_run(args: &[*const c_char]) -> i32 {
    let mut restore_brightness = false;
    let mut idx = 0;
    while idx < args.len() {
        let s = arg_bytes(args[idx]);
        if s == b"--" {
            idx += 1;
            break;
        } else if s == b"--bright" || s == b"--restore-brightness" {
            restore_brightness = true;
            idx += 1;
        } else if s == b"-h" || s == b"--help" {
            sys::write_stdout(HELP_TEXT);
            return 0;
        } else if !s.starts_with(b"-") {
            break;
        } else {
            sys::write_stderr(b"bezier run: unknown flag (use `--bright` or `-- <cmd>`)\n");
            return 2;
        }
    }
    sys::run_wrapped_command(&args[idx..], restore_brightness)
}

fn handle_open(args: &[*const c_char]) -> i32 {
    let mut app_ptr: *const c_char = core::ptr::null();
    let mut app_slice: &[u8] = b"";
    let mut fullscreen = false;
    let mut restore_brightness = false;
    let mut wait = false;
    let mut extra = [core::ptr::null::<c_char>(); 48];
    let mut extra_len = 0;
    let mut after_sep = false;

    for &ptr in args {
        if after_sep {
            if extra_len < extra.len() {
                extra[extra_len] = ptr;
                extra_len += 1;
            }
            continue;
        }
        let s = arg_bytes(ptr);
        if s == b"--" {
            after_sep = true;
        } else if s == b"--fullscreen" || s == b"-f" {
            fullscreen = true;
        } else if s == b"--bright" || s == b"--restore-brightness" {
            restore_brightness = true;
        } else if s == b"--wait" || s == b"-w" {
            wait = true;
        } else if s == b"-h" || s == b"--help" {
            sys::write_stdout(HELP_TEXT);
            return 0;
        } else if app_ptr.is_null() && !s.starts_with(b"-") {
            app_ptr = ptr;
            app_slice = s;
        } else {
            sys::write_stderr(b"bezier open: unexpected argument\n");
            return 2;
        }
    }

    if app_ptr.is_null() {
        sys::write_stderr(
            b"bezier open: missing <APP> name (e.g. `bezier open Blender --fullscreen --wait`)\n",
        );
        return 2;
    }

    sys::open_app(
        app_ptr,
        app_slice,
        fullscreen,
        restore_brightness,
        wait,
        &extra[..extra_len],
    )
}

fn parse_config(args: &[*const c_char]) -> Result<Config, &'static [u8]> {
    let mut cfg = Config::default();
    let mut i = 0;
    while i < args.len() {
        let a = arg_bytes(args[i]);
        if a == b"--mode" {
            i += 1;
            let name = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--mode requires a mode name"[..])?;
            if eq_ascii_ci(name, b"random")
                || eq_ascii_ci(name, b"shuffle")
                || eq_ascii_ci(name, b"cycle")
                || eq_ascii_ci(name, b"all")
            {
                cfg.auto_cycle = true;
                cfg.mode = None;
            } else if let Some(m) = Mode::parse(name) {
                cfg.mode = Some(m);
                cfg.auto_cycle = false;
            } else {
                return Err(b"unknown --mode value");
            }
        } else if a == b"--cycle-secs" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--cycle-secs requires a number"[..])?;
            let v = sys::parse_f32(s).ok_or(&b"invalid --cycle-secs value"[..])?;
            cfg.cycle_secs = v.clamp(1.5, 3600.0);
        } else if a == b"--blend-secs" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--blend-secs requires a number"[..])?;
            let v = sys::parse_f32(s).ok_or(&b"invalid --blend-secs value"[..])?;
            cfg.blend_secs = v.clamp(0.5, 15.0);
        } else if a == b"--for" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--for requires a duration (e.g. 8h, 90m)"[..])?;
            cfg.max_duration_secs =
                sys::parse_duration_secs(s).ok_or(&b"invalid --for duration"[..])?;
        } else if a == b"--ac-only" {
            cfg.ac_only = true;
        } else if a == b"--no-hud" {
            cfg.hud = false;
        } else if a == b"--no-dim" {
            cfg.brightness = None;
        } else if a == b"--brightness" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--brightness requires a value (0.0..1.0)"[..])?;
            let v = sys::parse_f32(s).ok_or(&b"invalid --brightness value"[..])?;
            cfg.brightness = Some(v.clamp(0.0, 1.0));
        } else if a == b"--no-caffeinate" {
            cfg.caffeinate = false;
        } else if a == b"--fps" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--fps requires an integer"[..])?;
            let v = sys::parse_u32(s).ok_or(&b"invalid --fps value"[..])?;
            cfg.fps = v.clamp(5, 60);
        } else if a == b"--dim-fps" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--dim-fps requires an integer"[..])?;
            let v = sys::parse_u32(s).ok_or(&b"invalid --dim-fps value"[..])?;
            cfg.dim_fps = v.clamp(1, 30);
        } else if a == b"--low-mem" {
            cfg.low_mem = true;
        } else if a == b"--trails" {
            i += 1;
            let s = args
                .get(i)
                .map(|&p| arg_bytes(p))
                .ok_or(&b"--trails requires an integer"[..])?;
            let v = sys::parse_u32(s).ok_or(&b"invalid --trails value"[..])?;
            cfg.trails = (v as usize).clamp(4, 60);
        } else {
            return Err(b"unknown option");
        }
        i += 1;
    }
    Ok(cfg)
}

fn run_screensaver(cfg: Config) {
    let Some(_instance_lock) = InstanceLock::try_acquire() else {
        if !sys::activate_existing_if_running() {
            sys::write_stdout(b"bezier already running\n");
        }
        return;
    };

    let _caffeinate = CaffeinateGuard::start(cfg.caffeinate, cfg.ac_only);
    let backlight = BacklightGuard::new(cfg.brightness);
    let _state = StateGuard::write(backlight.saved_level(), cfg.brightness);
    let initially_dimmed = backlight.is_dimmed();

    let raw = unsafe { sys::calloc(1, core::mem::size_of::<AppState>()) as *mut AppState };
    if raw.is_null() {
        return;
    }

    unsafe {
        core::ptr::write(&mut (*raw).backlight, backlight);
        (*raw).scene.init(
            sys::time_seed(),
            cfg.mode,
            cfg.auto_cycle,
            cfg.cycle_secs,
            cfg.blend_secs,
            cfg.trails,
        );

        sys::bezier_app_run(
            cfg.fps,
            cfg.dim_fps,
            initially_dimmed,
            cfg.low_mem,
            cfg.hud,
            cfg.max_duration_secs,
            raw as *mut c_void,
            on_step,
            on_toggle_backlight,
            on_mode_change,
            on_focus_change,
        );

        core::ptr::drop_in_place(&mut (*raw).backlight);
        sys::free(raw as *mut c_void);
    }
}
