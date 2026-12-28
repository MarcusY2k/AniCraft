//! `anicraft-cli`: AniCraft without a window. See the library crate for the commands.

use std::sync::atomic::{AtomicI32, Ordering};

/// The signal that interrupted this process, once one has: the handler records it before
/// cleaning up, so a command that finishes at the same moment cannot exit with its own
/// code (or cut the cleanup short) instead of the signal's.
static INTERRUPTED: AtomicI32 = AtomicI32::new(0);

/// Removes an interrupted export's registered temporary files, then exits with
/// 128 + the signal, as the shell reports it.
fn interrupted(signal: i32) -> ! {
    INTERRUPTED.store(signal, Ordering::SeqCst);
    anicraft_engine::temp_files::cleanup_registered();
    std::process::exit(128 + signal);
}

/// An interrupted export removes its hidden temporary file before the process goes
/// (#1097). Without a handler the signal ends the process before the export's own
/// cleanup can run.
#[cfg(unix)]
fn remove_temp_files_on_signal() {
    // The signals are registered inside the thread: if the thread cannot start, no
    // registration exists and the signals keep their default action.
    let _ = std::thread::Builder::new().name("anicraft-signals".into()).spawn(|| {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP]) else { return };
        if let Some(signal) = signals.forever().next() {
            interrupted(signal);
        }
    });
}

#[cfg(windows)]
fn remove_temp_files_on_signal() {
    let _ = ctrlc::set_handler(|| interrupted(2));
}

#[cfg(not(any(unix, windows)))]
fn remove_temp_files_on_signal() {}

fn main() {
    remove_temp_files_on_signal();
    // `args_os`, not `args`: a non-Unicode argument must reach clap, not panic before anything is printed.
    let code = anicraft_cli::run(std::env::args_os().skip(1), &mut std::io::stdout(), &mut std::io::stderr());
    if INTERRUPTED.load(Ordering::SeqCst) != 0 {
        // The handler is cleaning up and exits with the signal's code; wait for it
        // rather than reporting this command's code over the interruption.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }
    std::process::exit(code);
}
