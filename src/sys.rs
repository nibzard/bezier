use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr;

use crate::bezier::FrameViewC;

const RTLD_LAZY: c_int = 0x1;
const SIGTERM: c_int = 15;
const SIGKILL: c_int = 9;
const O_RDONLY: c_int = 0;
const O_WRONLY: c_int = 1;
const O_RDWR: c_int = 2;
const O_CREAT: c_int = 0x0200;
const O_TRUNC: c_int = 0x0400;
const O_CLOEXEC: c_int = 0x0100_0000;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const CLOCK_REALTIME: c_int = 0;

const STATE_PATH_C: &[u8] = b"/tmp/bezier-screensaver.state\0";
const LOCK_PATH_C: &[u8] = b"/tmp/bezier-screensaver.lock\0";
const NOTE_PATH_C: &[u8] = b"/tmp/bezier-screensaver.note\0";

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

pub type StepCallback = extern "C" fn(
    ctx: *mut c_void,
    dt: f32,
    width: f32,
    height: f32,
    cpu_load: f32,
    out_frame: *mut FrameViewC,
);
pub type ToggleCallback = extern "C" fn(ctx: *mut c_void) -> bool;
pub type ModeCallback = extern "C" fn(ctx: *mut c_void, delta_or_index: i32, absolute: bool);
pub type FocusCallback = extern "C" fn(ctx: *mut c_void, focused: bool) -> bool;

unsafe extern "C" {
    pub fn abort() -> !;
    pub fn calloc(count: usize, size: usize) -> *mut c_void;
    pub fn free(ptr: *mut c_void);
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn getpid() -> c_int;
    fn fork() -> c_int;
    fn setsid() -> c_int;
    fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
    fn execvp(file: *const c_char, argv: *const *const c_char) -> c_int;
    fn _exit(status: c_int) -> !;
    fn waitpid(pid: c_int, stat_loc: *mut c_int, options: c_int) -> c_int;
    fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn dup2(fd1: c_int, fd2: c_int) -> c_int;
    fn unlink(path: *const c_char) -> c_int;
    fn usleep(usec: c_uint) -> c_int;
    fn clock_gettime(clock_id: c_int, tp: *mut Timespec) -> c_int;
    fn _NSGetExecutablePath(buf: *mut c_char, bufsize: *mut u32) -> c_int;

    pub fn bezier_app_run(
        fps: u32,
        dim_fps: u32,
        initially_dimmed: bool,
        low_mem_always: bool,
        hud_enabled: bool,
        max_duration_secs: u32,
        ctx: *mut c_void,
        on_step: StepCallback,
        on_toggle_backlight: ToggleCallback,
        on_mode_change: ModeCallback,
        on_focus_change: FocusCallback,
    );
    pub fn bezier_activate_pid(pid: i32) -> bool;
}

pub fn write_fd(fd: c_int, bytes: &[u8]) {
    let mut off = 0;
    while off < bytes.len() {
        let n = unsafe { write(fd, bytes.as_ptr().add(off) as *const c_void, bytes.len() - off) };
        if n <= 0 {
            break;
        }
        off += n as usize;
    }
}

pub fn write_stdout(bytes: &[u8]) {
    write_fd(1, bytes);
}

pub fn write_stderr(bytes: &[u8]) {
    write_fd(2, bytes);
}

pub fn time_seed() -> u64 {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { clock_gettime(CLOCK_REALTIME, &mut ts) };
    ((ts.tv_sec as u64) << 32) ^ (ts.tv_nsec as u64) ^ (unsafe { getpid() } as u64)
}

pub fn process_alive(pid: u32) -> bool {
    unsafe { kill(pid as c_int, 0) == 0 }
}

pub fn send_sigterm(pid: u32) -> bool {
    unsafe { kill(pid as c_int, SIGTERM) == 0 }
}

pub fn current_pid() -> u32 {
    unsafe { getpid() as u32 }
}

// --- Tiny fixed-buffer formatting & parsing (zero std) ---

pub struct StackStr<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackStr<N> {
    pub fn new() -> Self {
        Self { buf: [0; N], len: 0 }
    }

    pub fn push_bytes(&mut self, s: &[u8]) {
        let max_write = N.saturating_sub(1).saturating_sub(self.len);
        let n = if s.len() < max_write { s.len() } else { max_write };
        if n > 0 {
            self.buf[self.len..self.len + n].copy_from_slice(&s[..n]);
            self.len += n;
        }
    }

    pub fn push_u32(&mut self, mut n: u32) {
        let mut tmp = [0u8; 10];
        let mut i = 0;
        if n == 0 {
            self.push_bytes(b"0");
            return;
        }
        while n > 0 {
            tmp[i] = b'0' + (n % 10) as u8;
            n /= 10;
            i += 1;
        }
        while i > 0 {
            i -= 1;
            self.push_bytes(&[tmp[i]]);
        }
    }

    pub fn push_f32_4(&mut self, v: f32) {
        let clamped = v.clamp(0.0, 1.0);
        let scaled = (clamped * 10000.0 + 0.5) as u32;
        let whole = scaled / 10000;
        let frac = scaled % 10000;
        self.push_u32(whole);
        self.push_bytes(b".");
        self.push_bytes(&[
            b'0' + ((frac / 1000) % 10) as u8,
            b'0' + ((frac / 100) % 10) as u8,
            b'0' + ((frac / 10) % 10) as u8,
            b'0' + (frac % 10) as u8,
        ]);
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    pub fn as_c_ptr(&mut self) -> *const c_char {
        self.buf[self.len] = 0;
        self.buf.as_ptr() as *const c_char
    }
}

pub fn parse_u32(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for &b in s {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add((b - b'0') as u32)?;
    }
    Some(acc)
}

pub fn parse_duration_secs(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    let mut num: u64 = 0;
    let mut saw_digit = false;
    let mut saw_any = false;
    for &b in s {
        if b.is_ascii_digit() {
            num = num.checked_mul(10)?.checked_add((b - b'0') as u64)?;
            saw_digit = true;
            saw_any = true;
        } else {
            if !saw_digit {
                return None;
            }
            let mult: u64 = match b.to_ascii_lowercase() {
                b's' => 1,
                b'm' => 60,
                b'h' => 3600,
                _ => return None,
            };
            total = total.checked_add(num.checked_mul(mult)?)?;
            num = 0;
            saw_digit = false;
        }
    }
    if !saw_any {
        return None;
    }
    if saw_digit {
        total = total.checked_add(num)?;
    }
    if total == 0 || total > 7 * 86400 {
        return None;
    }
    Some(total as u32)
}

pub fn parse_f32(s: &[u8]) -> Option<f32> {
    if s.is_empty() {
        return None;
    }
    let mut i = 0;
    let mut whole: f32 = 0.0;
    let mut saw_digit = false;
    while i < s.len() && s[i].is_ascii_digit() {
        whole = whole * 10.0 + (s[i] - b'0') as f32;
        saw_digit = true;
        i += 1;
    }
    let mut frac: f32 = 0.0;
    let mut scale: f32 = 0.1;
    if i < s.len() && s[i] == b'.' {
        i += 1;
        while i < s.len() && s[i].is_ascii_digit() {
            frac += (s[i] - b'0') as f32 * scale;
            scale *= 0.1;
            saw_digit = true;
            i += 1;
        }
    }
    if i != s.len() || !saw_digit {
        return None;
    }
    Some(whole + frac)
}

// --- DisplayServices Backlight Control ---

type CgMainDisplayIdFn = unsafe extern "C" fn() -> u32;
type DsGetBrightnessFn = unsafe extern "C" fn(u32, *mut f32) -> c_int;
type DsSetBrightnessFn = unsafe extern "C" fn(u32, f32) -> c_int;

pub struct Backlight {
    display_id: u32,
    get_fn: DsGetBrightnessFn,
    set_fn: DsSetBrightnessFn,
}

impl Backlight {
    pub fn open() -> Option<Self> {
        unsafe {
            let cg = dlopen(
                b"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics\0".as_ptr()
                    as *const c_char,
                RTLD_LAZY,
            );
            let ds = dlopen(
                b"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices\0"
                    .as_ptr() as *const c_char,
                RTLD_LAZY,
            );
            if cg.is_null() || ds.is_null() {
                return None;
            }
            let main_sym = dlsym(cg, b"CGMainDisplayID\0".as_ptr() as *const c_char);
            let get_sym = dlsym(ds, b"DisplayServicesGetBrightness\0".as_ptr() as *const c_char);
            let set_sym = dlsym(ds, b"DisplayServicesSetBrightness\0".as_ptr() as *const c_char);
            if main_sym.is_null() || get_sym.is_null() || set_sym.is_null() {
                return None;
            }
            let main_fn: CgMainDisplayIdFn = core::mem::transmute(main_sym);
            let get_fn: DsGetBrightnessFn = core::mem::transmute(get_sym);
            let set_fn: DsSetBrightnessFn = core::mem::transmute(set_sym);
            Some(Self {
                display_id: main_fn(),
                get_fn,
                set_fn,
            })
        }
    }

    pub fn get(&self) -> Option<f32> {
        let mut level: f32 = -1.0;
        let rc = unsafe { (self.get_fn)(self.display_id, &mut level) };
        if rc == 0 { Some(level) } else { None }
    }

    pub fn set(&self, level: f32) -> bool {
        let clamped = level.clamp(0.0, 1.0);
        unsafe { (self.set_fn)(self.display_id, clamped) == 0 }
    }
}

pub struct BacklightGuard {
    api: Option<Backlight>,
    saved: Option<f32>,
    target: Option<f32>,
    dimmed: bool,
    modified: bool,
}

impl BacklightGuard {
    pub fn new(target: Option<f32>) -> Self {
        let api = Backlight::open();
        let saved = api.as_ref().and_then(|b| b.get());
        let modified = match (&api, target) {
            (Some(b), Some(level)) => b.set(level),
            _ => false,
        };
        let dimmed = modified && target.is_some_and(|v| v <= 0.001);
        Self {
            api,
            saved,
            target,
            dimmed,
            modified,
        }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmed
    }

    pub fn saved_level(&self) -> Option<f32> {
        self.saved
    }

    pub fn apply_dim(&mut self) -> bool {
        if let (Some(api), Some(target)) = (&self.api, self.target) {
            if api.set(target) {
                self.modified = true;
                self.dimmed = target <= 0.001;
            }
        }
        self.dimmed
    }

    pub fn toggle(&mut self) -> bool {
        let Some(api) = &self.api else {
            return self.dimmed;
        };
        if self.dimmed {
            let restore = self.saved.filter(|&v| v > 0.05).unwrap_or(0.5);
            if api.set(restore) {
                self.dimmed = false;
                self.modified = true;
            }
        } else {
            let level = self.target.unwrap_or(0.0);
            if api.set(level) {
                self.dimmed = level <= 0.001;
                self.modified = true;
            }
        }
        self.dimmed
    }
}

impl Drop for BacklightGuard {
    fn drop(&mut self) {
        if self.modified {
            if let (Some(api), Some(saved)) = (&self.api, self.saved) {
                let _ = api.set(saved);
            }
        }
    }
}

// --- Process spawning helpers (zero std) ---

fn spawn_exec(path: *const c_char, argv: &[*const c_char], detach: bool, null_io: bool) -> c_int {
    let pid = unsafe { fork() };
    if pid < 0 {
        return -1;
    }
    if pid == 0 {
        unsafe {
            if detach {
                setsid();
            }
            if null_io {
                let fd = open(b"/dev/null\0".as_ptr() as *const c_char, 2); // O_RDWR = 2
                if fd >= 0 {
                    dup2(fd, 0);
                    dup2(fd, 1);
                    dup2(fd, 2);
                    if fd > 2 {
                        close(fd);
                    }
                }
            }
            execv(path, argv.as_ptr());
            _exit(127);
        }
    }
    pid
}

fn wait_child(pid: c_int) -> i32 {
    if pid <= 0 {
        return 1;
    }
    let mut status: c_int = 0;
    let rc = unsafe { waitpid(pid, &mut status, 0) };
    if rc < 0 {
        return 1;
    }
    if (status & 0x7f) == 0 {
        (status >> 8) & 0xff
    } else {
        1
    }
}

pub struct CaffeinateGuard {
    child_pid: c_int,
}

impl CaffeinateGuard {
    pub fn start(enabled: bool, ac_only: bool) -> Self {
        if !enabled {
            return Self { child_pid: -1 };
        }
        let mut pid_s = StackStr::<16>::new();
        pid_s.push_u32(current_pid());
        let path = b"/usr/bin/caffeinate\0".as_ptr() as *const c_char;
        let sleep_flag = if ac_only {
            b"-s\0".as_ptr() as *const c_char
        } else {
            b"-i\0".as_ptr() as *const c_char
        };
        let argv = [
            path,
            b"-d\0".as_ptr() as *const c_char,
            sleep_flag,
            b"-w\0".as_ptr() as *const c_char,
            pid_s.as_c_ptr(),
            ptr::null(),
        ];
        let child_pid = spawn_exec(path, &argv, false, true);
        Self { child_pid }
    }
}

impl Drop for CaffeinateGuard {
    fn drop(&mut self) {
        if self.child_pid > 0 {
            unsafe {
                kill(self.child_pid, SIGKILL);
                let mut status: c_int = 0;
                waitpid(self.child_pid, &mut status, 0);
            }
        }
    }
}

// --- State file (/tmp/bezier-screensaver.state) ---

#[derive(Default)]
pub struct SavedState {
    pub pid: Option<u32>,
    pub saved_brightness: Option<f32>,
    pub dim_target: Option<f32>,
}

impl SavedState {
    pub fn load() -> Option<Self> {
        let fd = unsafe { open(STATE_PATH_C.as_ptr() as *const c_char, O_RDONLY) };
        if fd < 0 {
            return None;
        }
        let mut buf = [0u8; 256];
        let n = unsafe { read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        unsafe { close(fd) };
        if n <= 0 {
            return None;
        }
        let data = &buf[..n as usize];
        let mut st = Self::default();
        for line in data.split(|&b| b == b'\n') {
            if let Some(pos) = line.iter().position(|&b| b == b'=') {
                let k = &line[..pos];
                let v = &line[pos + 1..];
                if k == b"pid" {
                    st.pid = parse_u32(v);
                } else if k == b"saved_brightness" {
                    st.saved_brightness = parse_f32(v);
                } else if k == b"dim_target" {
                    st.dim_target = parse_f32(v);
                }
            }
        }
        if let Some(pid) = st.pid {
            if process_alive(pid) {
                return Some(st);
            }
        }
        None
    }
}

pub struct StateGuard {
    pid: u32,
}

impl StateGuard {
    pub fn write(saved_brightness: Option<f32>, dim_target: Option<f32>) -> Self {
        let pid = current_pid();
        let mut s = StackStr::<256>::new();
        s.push_bytes(b"pid=");
        s.push_u32(pid);
        s.push_bytes(b"\n");
        if let Some(v) = saved_brightness {
            s.push_bytes(b"saved_brightness=");
            s.push_f32_4(v);
            s.push_bytes(b"\n");
        }
        if let Some(v) = dim_target {
            s.push_bytes(b"dim_target=");
            s.push_f32_4(v);
            s.push_bytes(b"\n");
        }
        let fd = unsafe {
            open(
                STATE_PATH_C.as_ptr() as *const c_char,
                O_WRONLY | O_CREAT | O_TRUNC,
                0o644 as c_int,
            )
        };
        if fd >= 0 {
            write_fd(fd, s.as_bytes());
            unsafe { close(fd) };
        }
        Self { pid }
    }
}

impl Drop for StateGuard {
    fn drop(&mut self) {
        if let Some(st) = SavedState::load() {
            if st.pid == Some(self.pid) {
                unsafe { unlink(STATE_PATH_C.as_ptr() as *const c_char) };
            }
        }
    }
}

pub struct InstanceLock {
    fd: c_int,
}

impl InstanceLock {
    /// Atomically acquires a process-exclusive advisory lock via `flock(LOCK_EX | LOCK_NB)`.
    /// `O_CLOEXEC` ensures child processes (like `caffeinate`) never inherit the lock.
    pub fn try_acquire() -> Option<Self> {
        Self::try_acquire_at(LOCK_PATH_C)
    }

    fn try_acquire_at(path_c: &[u8]) -> Option<Self> {
        let fd = unsafe {
            open(
                path_c.as_ptr() as *const c_char,
                O_RDWR | O_CREAT | O_CLOEXEC,
                0o644 as c_int,
            )
        };
        if fd < 0 {
            return None;
        }
        if unsafe { flock(fd, LOCK_EX | LOCK_NB) } != 0 {
            unsafe { close(fd) };
            return None;
        }
        Some(Self { fd })
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe { close(self.fd) };
        }
    }
}

pub fn activate_existing_if_running() -> bool {
    if let Some(st) = SavedState::load() {
        if let Some(pid) = st.pid {
            let _ = unsafe { bezier_activate_pid(pid as i32) };
            if let Some(dim) = st.dim_target {
                if let Some(api) = Backlight::open() {
                    let _ = api.set(dim);
                }
            }
            let mut msg = StackStr::<96>::new();
            msg.push_bytes(b"bezier already running (pid ");
            msg.push_u32(pid);
            msg.push_bytes(b"); brought to front\n");
            write_stdout(msg.as_bytes());
            return true;
        }
    }
    false
}

// --- Subcommands ---

pub fn start_detached(forward_argv: &[*const c_char]) -> i32 {
    if activate_existing_if_running() {
        return 0;
    }
    // Also probe the OS lock in case another instance is still starting up before writing state.
    if InstanceLock::try_acquire().is_none() {
        write_stdout(b"bezier already running\n");
        return 0;
    }

    let mut exe_buf = [0u8; 1024];
    let mut size = exe_buf.len() as u32;
    if unsafe { _NSGetExecutablePath(exe_buf.as_mut_ptr() as *mut c_char, &mut size) } != 0 {
        write_stderr(b"bezier: could not determine executable path\n");
        return 1;
    }

    let mut argv = [ptr::null::<c_char>(); 64];
    argv[0] = exe_buf.as_ptr() as *const c_char;
    let mut idx = 1;
    for &a in forward_argv {
        if idx + 1 >= argv.len() {
            break;
        }
        argv[idx] = a;
        idx += 1;
    }
    argv[idx] = ptr::null();

    let pid = spawn_exec(argv[0], &argv[..=idx], true, true);
    if pid > 0 {
        let mut msg = StackStr::<64>::new();
        msg.push_bytes(b"bezier started (pid ");
        msg.push_u32(pid as u32);
        msg.push_bytes(b")\n");
        write_stdout(msg.as_bytes());
        0
    } else {
        write_stderr(b"bezier: failed to start in background\n");
        1
    }
}

pub fn show_screensaver() -> i32 {
    let Some(st) = SavedState::load() else {
        write_stderr(b"bezier: not currently running (start it with `bezier start`)\n");
        return 1;
    };

    let ok = st
        .pid
        .is_some_and(|pid| unsafe { bezier_activate_pid(pid as i32) });

    if let Some(dim) = st.dim_target {
        if let Some(api) = Backlight::open() {
            let _ = api.set(dim);
        }
    }

    if ok { 0 } else { 1 }
}

pub fn stop_screensaver() -> i32 {
    let Some(st) = SavedState::load() else {
        write_stdout(b"bezier is not running\n");
        return 0;
    };
    let Some(pid) = st.pid else {
        return 0;
    };

    if !send_sigterm(pid) {
        write_stderr(b"bezier: failed to signal running process\n");
        return 1;
    }

    for _ in 0..30 {
        if !process_alive(pid) {
            return 0;
        }
        unsafe { usleep(50_000) };
    }

    write_stderr(b"bezier: process did not exit within 1.5s\n");
    1
}

pub fn set_note(text: Option<&[u8]>) -> i32 {
    match text {
        None | Some(b"") => {
            unsafe { unlink(NOTE_PATH_C.as_ptr() as *const c_char) };
            0
        }
        Some(bytes) => {
            let fd = unsafe {
                open(
                    NOTE_PATH_C.as_ptr() as *const c_char,
                    O_WRONLY | O_CREAT | O_TRUNC,
                    0o644 as c_int,
                )
            };
            if fd < 0 {
                write_stderr(b"bezier: failed to write note\n");
                return 1;
            }
            write_fd(fd, bytes);
            write_fd(fd, b"\n");
            unsafe { close(fd) };
            0
        }
    }
}

pub fn run_wrapped_command(cmd_argv: &[*const c_char], restore_brightness: bool) -> i32 {
    if cmd_argv.is_empty() {
        write_stderr(b"bezier run: missing command after `--`\n");
        return 2;
    }
    let state = SavedState::load();
    if restore_brightness {
        if let Some(api) = Backlight::open() {
            let level = state
                .as_ref()
                .and_then(|s| s.saved_brightness)
                .filter(|&v| v > 0.05)
                .unwrap_or(0.5);
            let _ = api.set(level);
        }
    }

    let mut argv = [ptr::null::<c_char>(); 64];
    let mut n = 0;
    for &p in cmd_argv {
        if n + 1 >= argv.len() {
            break;
        }
        argv[n] = p;
        n += 1;
    }
    argv[n] = ptr::null();

    let pid = unsafe { fork() };
    if pid < 0 {
        write_stderr(b"bezier run: fork failed\n");
        return 1;
    }
    if pid == 0 {
        unsafe {
            execvp(argv[0], argv.as_ptr());
            _exit(127);
        }
    }
    let code = wait_child(pid);
    if state.is_some() {
        let _ = show_screensaver();
    }
    code
}

pub fn open_app(
    app_c: *const c_char,
    app_bytes: &[u8],
    fullscreen: bool,
    restore_brightness: bool,
    wait: bool,
    extra_args: &[*const c_char],
) -> i32 {
    let state = SavedState::load();

    if restore_brightness {
        if let Some(api) = Backlight::open() {
            let level = state
                .as_ref()
                .and_then(|s| s.saved_brightness)
                .filter(|&v| v > 0.05)
                .unwrap_or(0.5);
            let _ = api.set(level);
        }
    }

    let path = b"/usr/bin/open\0".as_ptr() as *const c_char;
    let mut argv = [ptr::null::<c_char>(); 64];
    let mut idx = 0;
    argv[idx] = path;
    idx += 1;
    if wait {
        argv[idx] = b"-W\0".as_ptr() as *const c_char;
        idx += 1;
    }
    argv[idx] = b"-a\0".as_ptr() as *const c_char;
    idx += 1;
    argv[idx] = app_c;
    idx += 1;
    if !extra_args.is_empty() && idx + 2 < argv.len() {
        argv[idx] = b"--args\0".as_ptr() as *const c_char;
        idx += 1;
        for &a in extra_args {
            if idx + 1 >= argv.len() {
                break;
            }
            argv[idx] = a;
            idx += 1;
        }
    }
    argv[idx] = ptr::null();

    let child = spawn_exec(path, &argv[..=idx], false, false);
    if child < 0 {
        write_stderr(b"bezier: failed to invoke /usr/bin/open\n");
        return 1;
    }

    if wait {
        if fullscreen {
            ensure_app_fullscreen(app_bytes);
        }
        let code = wait_child(child);
        let _ = show_screensaver();
        code
    } else {
        let code = wait_child(child);
        if code == 0 && fullscreen {
            ensure_app_fullscreen(app_bytes);
        }
        code
    }
}

fn ensure_app_fullscreen(app_bytes: &[u8]) {
    let mut escaped = StackStr::<160>::new();
    for &b in app_bytes {
        if b == b'\\' || b == b'"' {
            escaped.push_bytes(b"\\");
        }
        escaped.push_bytes(&[b]);
    }
    let mut script = StackStr::<1024>::new();
    script.push_bytes(b"tell application \"");
    script.push_bytes(escaped.as_bytes());
    script.push_bytes(
        b"\" to activate\nrepeat 20 times\n delay 0.15\n tell application \"System Events\"\n  set matched to (every application process whose name is \"",
    );
    script.push_bytes(escaped.as_bytes());
    script.push_bytes(b"\" or displayed name is \"");
    script.push_bytes(escaped.as_bytes());
    script.push_bytes(
        b"\")\n  if (count of matched) > 0 then\n   set proc to item 1 of matched\n   if (count of windows of proc) > 0 then\n    try\n     set fs to value of attribute \"AXFullScreen\" of window 1 of proc\n     if fs is false then\n      set value of attribute \"AXFullScreen\" of window 1 of proc to true\n     end if\n    end try\n    exit repeat\n   end if\n  end if\n end tell\nend repeat\n",
    );

    unsafe { usleep(150_000) };
    let path = b"/usr/bin/osascript\0".as_ptr() as *const c_char;
    let argv = [
        path,
        b"-e\0".as_ptr() as *const c_char,
        script.as_c_ptr(),
        ptr::null(),
    ];
    let pid = spawn_exec(path, &argv, false, true);
    let _ = wait_child(pid);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_overnight_durations() {
        assert_eq!(parse_duration_secs(b"45s"), Some(45));
        assert_eq!(parse_duration_secs(b"30m"), Some(1800));
        assert_eq!(parse_duration_secs(b"8h"), Some(28800));
        assert_eq!(parse_duration_secs(b"1h30m"), Some(5400));
        assert_eq!(parse_duration_secs(b"120"), Some(120));
        assert_eq!(parse_duration_secs(b"0s"), None);
        assert_eq!(parse_duration_secs(b"bad"), None);
    }

    #[test]
    fn instance_lock_prevents_second_holder_until_dropped() {
        let path = b"/tmp/bezier-test-single-instance.lock\0";
        let first = InstanceLock::try_acquire_at(path);
        assert!(first.is_some(), "first lock acquisition must succeed");
        assert!(
            InstanceLock::try_acquire_at(path).is_none(),
            "second concurrent lock acquisition must fail"
        );
        drop(first);
        let after_drop = InstanceLock::try_acquire_at(path);
        assert!(after_drop.is_some(), "lock must be acquirable after drop");
        drop(after_drop);
        unsafe { unlink(path.as_ptr() as *const c_char) };
    }
}
