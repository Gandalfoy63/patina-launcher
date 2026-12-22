//! The fork's sandbox: no files, no environment, processes only through the
//! host, a memory cap, and interruptible updates. Modules are written in
//! WebAssembly text so the tests need no extra toolchain.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use patina_autosplit::{
    AutoSplitter, Config, LogLevel, ProcessCandidate, Runtime, Timer, TimerState, time,
};

/// What the auto splitter did, for the test to check.
#[derive(Default)]
struct Seen {
    starts: u32,
    splits: u32,
    asked_pids: Vec<u32>,
}

struct TestTimer {
    seen: Arc<Mutex<Seen>>,
    allows: bool,
}

impl Timer for TestTimer {
    fn state(&self) -> TimerState {
        TimerState::NotRunning
    }
    fn current_split_index(&self) -> Option<usize> {
        None
    }
    fn segment_splitted(&self, _index: usize) -> Option<bool> {
        None
    }
    fn start(&mut self) {
        self.seen.lock().unwrap().starts += 1;
    }
    fn split(&mut self) {
        self.seen.lock().unwrap().splits += 1;
    }
    fn skip_split(&mut self) {}
    fn undo_split(&mut self) {}
    fn reset(&mut self) {}
    fn set_game_time(&mut self, _time: time::Duration) {}
    fn pause_game_time(&mut self) {}
    fn resume_game_time(&mut self) {}
    fn set_variable(&mut self, _key: &str, _value: &str) {}
    fn log_auto_splitter(&mut self, _message: fmt::Arguments) {}
    fn log_runtime(&mut self, _message: fmt::Arguments, _log_level: LogLevel) {}
    fn may_attach(&mut self, process: &ProcessCandidate<'_>) -> bool {
        self.seen.lock().unwrap().asked_pids.push(process.pid);
        self.allows
    }
}

fn load(wat: &str, allows: bool) -> (AutoSplitter<TestTimer>, Arc<Mutex<Seen>>) {
    let runtime = Runtime::new(Config::default()).unwrap();
    let module = wat::parse_str(wat).unwrap();
    let compiled = runtime.compile(&module).unwrap();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let timer = TestTimer {
        seen: Arc::clone(&seen),
        allows,
    };
    (compiled.instantiate(timer, None).unwrap(), seen)
}

/// Starts the timer when WASI shows a preopened folder at fd 3 (the first
/// one a host gives), and splits when there is an environment variable.
const LOOKS_FOR_FILES: &str = r#"
(module
  (import "wasi_snapshot_preview1" "fd_prestat_get" (func $prestat (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "environ_sizes_get" (func $environ (param i32 i32) (result i32)))
  (import "env" "timer_start" (func $start))
  (import "env" "timer_split" (func $split))
  (memory (export "memory") 1)
  (func (export "update")
    (if (i32.eqz (call $prestat (i32.const 3) (i32.const 16))) (then (call $start)))
    (drop (call $environ (i32.const 32) (i32.const 36)))
    (if (i32.load (i32.const 32)) (then (call $split)))))
"#;

#[test]
fn an_auto_splitter_sees_no_folder_and_no_environment() {
    let (auto_splitter, seen) = load(LOOKS_FOR_FILES, true);
    auto_splitter.lock().update().unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.starts, 0, "a folder was preopened");
    assert_eq!(seen.splits, 0, "an environment variable was visible");
}

/// Attaches by pid to the process id stored at address 0 (put there by
/// `with_pid`) and starts the timer when that works.
const ATTACHES_BY_PID: &str = r#"
(module
  (import "env" "process_attach_by_pid" (func $attach (param i64) (result i64)))
  (import "env" "timer_start" (func $start))
  (memory (export "memory") 1)
  (func (export "update")
    (if (i64.ne (call $attach (i64.load (i32.const 0))) (i64.const 0)) (then (call $start)))))
"#;

fn with_pid(wat: &str, pid: u32) -> String {
    let bytes: String = u64::from(pid)
        .to_le_bytes()
        .iter()
        .map(|byte| format!("\\{byte:02x}"))
        .collect();
    wat.replace(
        "(memory (export \"memory\") 1)",
        &format!("(memory (export \"memory\") 1)\n  (data (i32.const 0) \"{bytes}\")"),
    )
}

#[test]
fn a_refused_process_cannot_be_attached_and_an_allowed_one_can() {
    let module = with_pid(ATTACHES_BY_PID, std::process::id());
    for allows in [false, true] {
        let (auto_splitter, seen) = load(&module, allows);
        auto_splitter.lock().update().unwrap();
        drop(auto_splitter);
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen.asked_pids,
            vec![std::process::id()],
            "the host was not asked"
        );
        assert_eq!(seen.starts, u32::from(allows), "allows: {allows}");
    }
}

/// Grows memory past the cap and starts the timer when that works.
const GROWS_MEMORY: &str = r#"
(module
  (import "env" "timer_start" (func $start))
  (memory (export "memory") 1)
  (func (export "update")
    (if (i32.ne (memory.grow (i32.const 8192)) (i32.const -1)) (then (call $start)))))
"#;

#[test]
fn memory_stops_at_the_cap() {
    let (auto_splitter, seen) = load(GROWS_MEMORY, true);
    // 8192 pages of 64 KiB is 512 MiB, twice the cap.
    let _ = auto_splitter.lock().update();
    assert_eq!(seen.lock().unwrap().starts, 0);
}

const LOOPS_FOREVER: &str = r#"
(module
  (memory (export "memory") 1)
  (func (export "update") (loop $forever (br $forever))))
"#;

#[test]
fn an_endless_update_is_interrupted_and_stays_stopped() {
    let (auto_splitter, _seen) = load(LOOPS_FOREVER, true);
    let interrupt = auto_splitter.interrupt_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        interrupt.interrupt();
    });
    assert!(auto_splitter.lock().update().is_err());
    stopper.join().unwrap();
    // A trapped auto splitter never runs again.
    assert!(auto_splitter.lock().update().is_ok());
}
