//! Interruption handling for the CLI binary (#1097): an interrupted export removes its
//! registered temporary files before the process goes, and the exit code stays
//! 128 + the signal, as the shell reports it. Without a handler the signal ends the
//! process before the export's own cleanup can run.

use std::sync::atomic::{AtomicI32, Ordering};

/// The signal that interrupted this process, once one has: the handler records it before
/// cleaning up, so a command that finishes at the same moment cannot exit with its own
/// code (or cut the cleanup short) instead of the signal's.
static INTERRUPTED: AtomicI32 = AtomicI32::new(0);

/// Removes an interrupted export's registered temporary files, then exits with
/// 128 + the signal.
fn interrupted(signal: i32) -> ! {
    INTERRUPTED.store(signal, Ordering::SeqCst);
    anicraft_engine::temp_files::cleanup_registered();
    std::process::exit(128 + signal);
}

/// Installs the interruption handler. The signals are registered inside the listener
/// thread on Unix: if the thread cannot start, nothing is registered and the signals
/// keep their default action.
#[cfg(unix)]
pub fn install() {
    let _ = std::thread::Builder::new().name("anicraft-signals".into()).spawn(|| {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP]) else { return };
        if let Some(signal) = signals.forever().next() {
            interrupted(signal);
        }
    });
}

#[cfg(windows)]
pub fn install() {
    let _ = ctrlc::set_handler(|| interrupted(2));
}

#[cfg(not(any(unix, windows)))]
pub fn install() {}

/// The code the process exits with after a command: its own, unless an interruption is
/// being handled, in which case the handler exits with the signal's code and the command
/// must not report its own over it.
fn exit_code(code: i32, interrupted: i32) -> Option<i32> {
    (interrupted == 0).then_some(code)
}

/// Exits after a command, waiting for the interruption handler when one is running.
pub fn finish(code: i32) -> ! {
    match exit_code(code, INTERRUPTED.load(Ordering::SeqCst)) {
        Some(code) => std::process::exit(code),
        None => loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_reports_its_own_code_only_without_an_interruption() {
        assert_eq!(exit_code(0, 0), Some(0));
        assert_eq!(exit_code(1, 0), Some(1));
        assert_eq!(exit_code(0, 2), None, "the handler's 130 stands");
        assert_eq!(exit_code(1, 15), None, "the handler's 143 stands");
    }

    /// Installing registers the handler without interrupting anything.
    #[cfg(unix)]
    #[test]
    fn installing_the_handler_interrupts_nothing() {
        install();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(INTERRUPTED.load(Ordering::SeqCst), 0);
    }
}
