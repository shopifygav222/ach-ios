//! If our Rust code panics, the message is kept and the next start shows it, once.
//!
//! It cannot catch: errors raised inside Apple's code (Objective-C exceptions), memory faults,
//! the app being ended by iOS (memory, time, a wrong signature), and crashes of the web page,
//! which lives in its own process.

use std::{backtrace::Backtrace, fs, panic, path::PathBuf, sync::OnceLock};

use objc2_foundation::NSHomeDirectory;

static NOTE: OnceLock<PathBuf> = OnceLock::new();

/// To be called first. The note goes into the app's own Library folder.
pub fn keep_notes() {
    let path = PathBuf::from(NSHomeDirectory().to_string()).join("Library/crash.txt");
    let _ = NOTE.set(path);
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if let Some(path) = NOTE.get() {
            // A note that nobody has seen yet is not written over: the first failure says more.
            if !path.exists() {
                let _ = fs::write(path, format!("{info}\n\n{}", Backtrace::force_capture()));
            }
        }
        usual(info);
    }));
}

/// The note of an earlier start, if there is one. It stays until `forget`.
pub fn note() -> Option<String> {
    fs::read_to_string(NOTE.get()?).ok()
}

pub fn forget() {
    if let Some(path) = NOTE.get() {
        let _ = fs::remove_file(path);
    }
}
