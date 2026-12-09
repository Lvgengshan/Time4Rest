//! Application-wide shared state.

use std::sync::{Mutex, MutexGuard};

use crate::{config::AppConfig, hotkey::ShortcutStatus, storage::Storage, timer::TimerEngine};

pub struct CoreState {
    pub config: AppConfig,
    pub engine: TimerEngine,
    pub storage: Storage,
    pub shortcut_status: ShortcutStatus,
}

pub struct AppState {
    core: Mutex<CoreState>,
}

impl AppState {
    pub fn new(
        config: AppConfig,
        engine: TimerEngine,
        storage: Storage,
        shortcut_status: ShortcutStatus,
    ) -> Self {
        Self {
            core: Mutex::new(CoreState {
                config,
                engine,
                storage,
                shortcut_status,
            }),
        }
    }

    /// Locks the core state, recovering from a poisoned mutex instead of
    /// propagating a panic to the UI.
    pub fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.core
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
