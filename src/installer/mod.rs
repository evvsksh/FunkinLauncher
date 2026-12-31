mod extract;
mod install;
mod verify;

pub use extract::clean_leftovers;
pub use install::install;
pub use verify::{Kind, Program, find_programs, kind_of, tail};

use anyhow::{Result, ensure};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

// statuses
pub const DOWNLOADING: u8 = 1;
pub const VERIFYING: u8 = 2;
pub const EXTRACTING: u8 = 3;

#[derive(Default)]
pub struct Progress {
    pub phase: AtomicU8,
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancelled: AtomicBool,
}

impl Progress {
    pub(super) fn check(&self) -> Result<()> {
        ensure!(!self.cancelled.load(Relaxed), "cancelled");
        Ok(())
    }
}
