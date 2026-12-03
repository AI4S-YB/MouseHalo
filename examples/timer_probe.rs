//! Scheduling-only microbenchmark. Build/run with:
//! cargo run --release --example timer_probe -- --csv
//! cargo run --release --example timer_probe -- --json
//!
//! No window, drawing, cursor query, or input injection. The WM_TIMER cases use
//! SetTimer(NULL) + GetMessageW, so they test the app's low-priority timer-message
//! mechanism without its window procedure. The 8 ms and 2 ms waitable cases use
//! an auto-reset HIGH_RESOLUTION timer and MsgWaitForMultipleObjectsEx.
//!
//! shortrun-v2: four methods, five interleaved repeats each (20 rounds), rotating
//! order each repeat. Adds high-resolution 2 ms to the shortrun-v1 methods.
//! First wake is a baseline; discard five intervals, then keep 64 intervals.
//! Reporting occurs after all rounds. Each round has a 5 s timeout. No global
//! timer-resolution change, priority change, fallback timer, or busy spinning.
//! Record OS version, hardware, power mode and competing machine load separately.
//! Results are scheduler intervals, not visual FPS or end-to-end input latency.

use std::fmt::Write as _;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CancelWaitableTimer, CreateWaitableTimerExW,
    SYNCHRONIZATION_SYNCHRONIZE, SetWaitableTimerEx, TIMER_MODIFY_STATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, KillTimer, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SetTimer, USER_TIMER_MINIMUM, WM_QUIT, WM_TIMER,
};

const PROTOCOL: &str = "shortrun-v2";
const REPEATS: usize = 5;
const WARMUP: usize = 5;
const SAMPLES: usize = 64;
const TIMEOUT_MS: u32 = 5_000;

#[derive(Clone, Copy)]
enum Method {
    Wm17,
    Wm8,
    HighResolution8,
    HighResolution2,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Wm17 => "wm_timer_requested_17ms",
            Self::Wm8 => "wm_timer_requested_8ms",
            Self::HighResolution8 => "high_resolution_waitable_8ms",
            Self::HighResolution2 => "high_resolution_waitable_2ms",
        }
    }

    fn requested(self) -> u32 {
        match self {
            Self::Wm17 => 17,
            Self::Wm8 | Self::HighResolution8 => 8,
            Self::HighResolution2 => 2,
        }
    }

    fn effective(self) -> u32 {
        match self {
            Self::Wm17 | Self::Wm8 => self.requested().max(USER_TIMER_MINIMUM),
            Self::HighResolution8 | Self::HighResolution2 => self.requested(),
        }
    }
}

struct Round {
    sequence: usize,
    repeat: usize,
    method: Method,
    previous: Option<Instant>,
    warmup: usize,
    wakes: usize,
    intervals: Vec<Duration>,
    other_messages: usize,
    timeouts: usize,
    error: Option<String>,
    wall: Duration,
}

impl Round {
    fn tick(&mut self, now: Instant) -> bool {
        self.wakes += 1;
        if let Some(previous) = self.previous.replace(now) {
            if self.warmup < WARMUP {
                self.warmup += 1;
            } else {
                self.intervals.push(now.duration_since(previous));
            }
        }
        self.intervals.len() == SAMPLES
    }

    fn timeout(&mut self) -> String {
        self.timeouts += 1;
        format!("round exceeded {TIMEOUT_MS} ms")
    }

    fn fields(&self) -> Vec<(&'static str, String)> {
        let mut fields = vec![
            ("protocol", PROTOCOL.to_owned()),
            ("sequence", self.sequence.to_string()),
            ("repeat", self.repeat.to_string()),
            ("method", self.method.name().to_owned()),
            ("requested_ms", self.method.requested().to_string()),
            ("effective_ms", self.method.effective().to_string()),
            ("count", self.intervals.len().to_string()),
            ("warmup_intervals", self.warmup.to_string()),
            ("wake_count", self.wakes.to_string()),
        ];
        let names = [
            "median_ms",
            "p95_ms",
            "min_ms",
            "max_ms",
            "total_ms",
            "total_error_ms",
            "total_abs_error_ms",
            "requested_total_error_ms",
        ];
        let mut values = vec![String::new(); names.len()];
        if !self.intervals.is_empty() {
            let mut samples: Vec<f64> = self.intervals.iter().map(ms).collect();
            let count = samples.len();
            let total: f64 = samples.iter().sum();
            let nominal = f64::from(self.method.effective());
            let absolute_error: f64 = samples.iter().map(|v| (v - nominal).abs()).sum();
            samples.sort_unstable_by(f64::total_cmp);
            let median = if count % 2 == 0 {
                (samples[count / 2 - 1] + samples[count / 2]) / 2.0
            } else {
                samples[count / 2]
            };
            // Nearest rank: ceil(0.95 * count), converted to a zero-based index.
            let p95 = samples[(95 * count).div_ceil(100) - 1];
            values = [
                median,
                p95,
                samples[0],
                samples[count - 1],
                total,
                total - count as f64 * nominal,
                absolute_error,
                total - count as f64 * f64::from(self.method.requested()),
            ]
            .map(|value| format!("{value:.6}"))
            .to_vec();
        }
        fields.extend(names.into_iter().zip(values));
        fields.extend([
            ("round_wall_ms", format!("{:.6}", ms(&self.wall))),
            ("other_messages", self.other_messages.to_string()),
            ("errors", usize::from(self.error.is_some()).to_string()),
            ("timeouts", self.timeouts.to_string()),
            ("error", self.error.clone().unwrap_or_default()),
        ]);
        fields
    }
}

struct MessageTimer(usize);

impl MessageTimer {
    fn new(interval: u32) -> Result<Self, String> {
        // NULL HWND creates a thread timer; a zero ID asks Windows for a new ID.
        let id = unsafe { SetTimer(null_mut(), 0, interval, None) };
        if id == 0 {
            Err(last_error("SetTimer"))
        } else {
            Ok(Self(id))
        }
    }
}

impl Drop for MessageTimer {
    fn drop(&mut self) {
        unsafe { KillTimer(null_mut(), self.0) };
    }
}

struct WaitableTimer(HANDLE);

impl Drop for WaitableTimer {
    fn drop(&mut self) {
        unsafe {
            CancelWaitableTimer(self.0);
            CloseHandle(self.0);
        }
    }
}

fn measure_wm(round: &mut Round) -> Result<(), String> {
    let timer = MessageTimer::new(round.method.requested())?;
    // Bounds a blocking GetMessageW; watchdog wakes are never counted as samples.
    let watchdog = MessageTimer::new(TIMEOUT_MS)?;
    let start = Instant::now();
    let limit = Duration::from_millis(u64::from(TIMEOUT_MS));
    let mut message: MSG = unsafe { zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        let now = Instant::now();
        if result == -1 {
            return Err(last_error("GetMessageW"));
        }
        if result == 0 {
            return Err("WM_QUIT before the round finished".into());
        }
        if now.duration_since(start) >= limit
            || (message.message == WM_TIMER && message.wParam == watchdog.0)
        {
            return Err(round.timeout());
        }
        if message.message == WM_TIMER && message.wParam == timer.0 {
            if round.tick(now) {
                return Ok(());
            }
        } else {
            round.other_messages += 1;
        }
    }
}

fn measure_waitable(round: &mut Round) -> Result<(), String> {
    let handle = unsafe {
        CreateWaitableTimerExW(
            null(),
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
        )
    };
    if handle.is_null() {
        // A fallback would silently change the method being compared.
        return Err(last_error("CreateWaitableTimerExW(HIGH_RESOLUTION)"));
    }
    let timer = WaitableTimer(handle);
    let period = round.method.requested();
    let due = -(i64::from(period) * 10_000); // Relative due time, 100 ns units.
    if unsafe { SetWaitableTimerEx(timer.0, &due, period as i32, None, null(), null(), 0) } == 0 {
        return Err(last_error("SetWaitableTimerEx"));
    }
    let start = Instant::now();
    let limit = Duration::from_millis(u64::from(TIMEOUT_MS));
    loop {
        let remaining = match limit.checked_sub(start.elapsed()) {
            Some(value) if !value.is_zero() => value,
            _ => return Err(round.timeout()),
        };
        let timeout = remaining.as_micros().div_ceil(1_000) as u32;
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(1, &timer.0, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        let now = Instant::now();
        if result == WAIT_FAILED {
            return Err(last_error("MsgWaitForMultipleObjectsEx"));
        }
        if result == WAIT_TIMEOUT || now.duration_since(start) >= limit {
            return Err(round.timeout());
        }
        if result == WAIT_OBJECT_0 {
            if round.tick(now) {
                return Ok(());
            }
        } else if result == WAIT_OBJECT_0 + 1 {
            let mut message: MSG = unsafe { zeroed() };
            while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if message.message == WM_QUIT {
                    return Err("WM_QUIT before the round finished".into());
                }
                round.other_messages += 1;
            }
        } else {
            return Err(format!("unexpected wait result: {result}"));
        }
    }
}

fn run_round(sequence: usize, repeat: usize, method: Method) -> Round {
    // KillTimer does not remove already-queued messages, and IDs may be reused.
    let mut message: MSG = unsafe { zeroed() };
    while unsafe { PeekMessageW(&mut message, null_mut(), WM_TIMER, WM_TIMER, PM_REMOVE) } != 0 {}
    let mut round = Round {
        sequence,
        repeat,
        method,
        previous: None,
        warmup: 0,
        wakes: 0,
        intervals: Vec::with_capacity(SAMPLES),
        other_messages: 0,
        timeouts: 0,
        error: None,
        wall: Duration::ZERO,
    };
    let started = Instant::now();
    let result = match method {
        Method::Wm17 | Method::Wm8 => measure_wm(&mut round),
        Method::HighResolution8 | Method::HighResolution2 => measure_waitable(&mut round),
    };
    round.wall = started.elapsed();
    round.error = result.err();
    if round.error.is_none()
        && (round.intervals.len() != SAMPLES
            || round.warmup != WARMUP
            || round.wakes != 1 + WARMUP + SAMPLES)
    {
        round.error = Some("sample/warmup/wake count validation failed".into());
    }
    round
}

fn ms(duration: &Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn last_error(operation: &str) -> String {
    format!("{operation}: {}", std::io::Error::last_os_error())
}

fn json_text(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c.is_control() => {
                write!(&mut output, "\\u{:04x}", c as u32).unwrap();
            }
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn report(rounds: &[Round], wall: Duration, json: bool) {
    if json {
        println!("{{");
        println!("  \"protocol\": {},", json_text(PROTOCOL));
        println!("  \"scope\": \"scheduler intervals only; no visual FPS or input latency\",");
        println!("  \"wm_timer_backend\": \"SetTimer(NULL) + GetMessageW; no window\",");
        println!(
            "  \"build\": \"release\", \"os\": {}, \"arch\": {},",
            json_text(std::env::consts::OS),
            json_text(std::env::consts::ARCH)
        );
        println!("  \"repeats_per_method\": {REPEATS}, \"samples_per_round\": {SAMPLES},");
        println!("  \"p95_definition\": \"nearest rank: ceil(0.95 * count)\",");
        println!("  \"total_error_definition\": \"sum(interval_ms) - count * effective_ms\",");
        println!("  \"total_abs_error_definition\": \"sum(abs(interval_ms - effective_ms))\",");
        println!(
            "  \"requested_total_error_definition\": \"sum(interval_ms) - count * requested_ms\","
        );
        println!("  \"wall_ms\": {:.6},", ms(&wall));
        println!(
            "  \"total_errors\": {}, \"total_timeouts\": {},",
            rounds.iter().filter(|r| r.error.is_some()).count(),
            rounds.iter().map(|r| r.timeouts).sum::<usize>()
        );
        println!("  \"rounds\": [");
    } else {
        println!(
            "{}",
            rounds[0]
                .fields()
                .iter()
                .map(|(key, _)| *key)
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    for (index, round) in rounds.iter().enumerate() {
        let fields = round.fields();
        if json {
            let fields: Vec<String> = fields
                .into_iter()
                .map(|(key, value)| {
                    let value = if matches!(key, "protocol" | "method" | "error") {
                        json_text(&value)
                    } else if value.is_empty() {
                        "null".to_owned()
                    } else {
                        value
                    };
                    format!("{}: {value}", json_text(key))
                })
                .collect();
            println!(
                "    {{{}}}{}",
                fields.join(", "),
                if index + 1 == rounds.len() { "" } else { "," }
            );
        } else {
            let fields: Vec<String> = fields
                .into_iter()
                .map(|(_, value)| format!("\"{}\"", value.replace('"', "\"\"")))
                .collect();
            println!("{}", fields.join(","));
        }
    }
    if json {
        println!("  ]\n}}");
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let json = match arguments.as_slice() {
        [] => false,
        [arg] if arg == "--csv" => false,
        [arg] if arg == "--json" => true,
        [arg] if arg == "--help" => {
            println!("cargo run --release --example timer_probe -- [--csv|--json]");
            println!("20 interleaved rounds; 5 warmup intervals + 64 samples each.");
            println!("WM_TIMER 17/8 ms and high-resolution waitable timers 8/2 ms.");
            println!("No windows, drawing, cursor reads, or mouse input. No FPS claim.");
            return;
        }
        _ => {
            eprintln!("Expected --csv (default), --json, or --help.");
            std::process::exit(2);
        }
    };
    if cfg!(debug_assertions) {
        eprintln!("Use --release: debug results are not accepted for this comparison.");
        std::process::exit(2);
    }
    eprintln!("{PROTOCOL}: scheduler-only, five interleaved repeats per method.");
    eprintln!("WM_TIMER 8 ms requests have a nominal minimum of {USER_TIMER_MINIMUM} ms.");
    eprintln!("Record OS version, hardware, power mode and competing load separately.");
    let methods = [
        Method::Wm17,
        Method::Wm8,
        Method::HighResolution8,
        Method::HighResolution2,
    ];
    let mut rounds = Vec::with_capacity(REPEATS * methods.len());
    let started = Instant::now();
    for repeat in 0..REPEATS {
        for offset in 0..methods.len() {
            let method = methods[(repeat + offset) % methods.len()];
            rounds.push(run_round(rounds.len() + 1, repeat + 1, method));
        }
    }
    let wall = started.elapsed();
    report(&rounds, wall, json);
    let errors = rounds.iter().filter(|round| round.error.is_some()).count();
    let timeouts: usize = rounds.iter().map(|round| round.timeouts).sum();
    eprintln!(
        "Finished {} rounds in {:.3} s; errors={errors}, timeouts={timeouts}. No visual verdict.",
        rounds.len(),
        wall.as_secs_f64()
    );
    if errors != 0 {
        std::process::exit(1);
    }
}
