//! Settings changes: each one is saved to the config file and reported on failure.

use std::time::Duration;

use super::*;

impl App {
    pub fn lightweight(&self) -> bool {
        self.cfg.lightweight
    }

    pub fn set_lightweight(&mut self, enabled: bool) -> bool {
        let previous = self.cfg.lightweight;
        if self.update_config(|cfg| cfg.lightweight = enabled) && enabled != previous {
            crate::log::info(if enabled {
                "lightweight mode on"
            } else {
                "lightweight mode off"
            });
        }
        self.cfg.lightweight
    }

    pub fn leave_lightweight(&mut self) -> bool {
        if !self.cfg.lightweight {
            return false;
        }
        self.cfg.lightweight = false;
        crate::log::info("lightweight mode off");
        self.persist_config();
        true
    }

    pub fn set_logging(&mut self, enabled: bool) -> bool {
        let previous = self.cfg.logging;
        if self.update_config(|cfg| cfg.logging = enabled) && enabled != previous {
            if enabled {
                crate::log::set_enabled(true);
                crate::log::info("logging on");
            } else {
                crate::log::info("logging off");
                crate::log::set_enabled(false);
            }
        }
        self.cfg.logging
    }

    /// Saves the config; reports a failure and returns `false`.
    pub(super) fn persist_config(&self) -> bool {
        match config::save(&self.dir, &self.cfg) {
            Ok(()) => true,
            Err(err) => {
                crate::notify::error(&err);
                false
            }
        }
    }

    /// Applies `change` and saves the config, rolling the change back when the save fails.
    pub(super) fn update_config(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        let previous = self.cfg.clone();
        change(&mut self.cfg);
        let saved = self.persist_config();
        if !saved {
            self.cfg = previous;
        }
        saved
    }

    pub(super) fn autostart_enabled(&self) -> bool {
        self.autostart
            .as_ref()
            .and_then(|launcher| launcher.is_enabled().ok())
            .unwrap_or(false)
    }

    pub(super) fn set_poll_seconds(&mut self, value: u64) -> Outcome {
        if self.update_config(|cfg| cfg.poll_seconds = value) {
            let _ = self
                .commands
                .send(PollCommand::SetInterval(Duration::from_secs(value)));
        }
        Outcome::State
    }

    pub(super) fn set_theme(&mut self, value: crate::config::Theme) -> Outcome {
        self.update_config(|cfg| cfg.theme = value);
        Outcome::State
    }

    pub(super) fn apply_autostart(&self, enabled: bool) {
        let Some(launcher) = self.autostart.as_ref() else {
            crate::notify::show("autostart is not available");
            crate::log::warn("autostart is not available");
            return;
        };
        let result = if enabled {
            launcher.enable()
        } else {
            launcher.disable()
        };
        if let Err(err) = result {
            crate::log::error(format!("autostart: {err}"));
            crate::notify::show(&err.to_string());
        }
    }

    pub(super) fn reset_default_server(&mut self) -> Outcome {
        self.update_config(|cfg| cfg.default_server = login::CLOUD.to_string());
        Outcome::State
    }
}
