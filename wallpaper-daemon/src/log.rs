//! `daemon.log`, recriado a cada execução.

use core_win32::config::beside_exe;
use std::{cell::RefCell, fs::File, io::Write};

thread_local! {
    static LOG: RefCell<Option<File>> = const { RefCell::new(None) };
}

pub fn start() {
    let file = beside_exe("daemon.log").and_then(File::create).ok();
    LOG.with_borrow_mut(|log| *log = file);
}

pub fn log(message: &str) {
    LOG.with_borrow_mut(|log| {
        if let Some(file) = log {
            let _ = writeln!(file, "{message}");
        }
    });
}
