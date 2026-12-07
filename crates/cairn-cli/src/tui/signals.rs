//! The signals that end the interface from outside.
//!
//! The terminal is in raw mode while the interface runs. A signal that
//! ends the process at once would leave the shell in raw mode, with the
//! mouse still captured. So the interface catches these signals, gives the
//! terminal back as it does when the person quits, and only then ends as
//! the signal asks.
//!
//! - SIGTERM comes from `kill`.
//! - SIGHUP comes when the terminal closes.
//! - SIGINT comes from `kill -INT`. Ctrl+C in raw mode is a key, not a
//!   signal, and the interface reads it as a key.

#[cfg(unix)]
mod unix {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use signal_hook::SigId;
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use signal_hook::flag;
    use signal_hook::low_level;

    /// The signals that end the interface.
    const END_SIGNALS: [i32; 3] = [SIGTERM, SIGHUP, SIGINT];
    /// The value of the flag while no signal came.
    const NONE: usize = 0;

    /// Catches the signals that end the interface while it is alive.
    pub struct EndSignals {
        /// The number of the last signal that came, or [`NONE`].
        received: Arc<AtomicUsize>,
        ids: Vec<SigId>,
    }

    impl EndSignals {
        /// Starts to catch the signals. A signal that the interface cannot
        /// catch keeps its default action.
        pub fn register() -> EndSignals {
            let received = Arc::new(AtomicUsize::new(NONE));
            let ids = END_SIGNALS
                .iter()
                .filter_map(|&signal| {
                    let value = usize::try_from(signal).ok()?;
                    flag::register_usize(signal, Arc::clone(&received), value).ok()
                })
                .collect();
            EndSignals { received, ids }
        }

        /// Returns the signal that came, if one came.
        pub fn received(&self) -> Option<i32> {
            match self.received.load(Ordering::SeqCst) {
                NONE => None,
                signal => i32::try_from(signal).ok(),
            }
        }

        /// Ends the process as the signal that came asks, after the
        /// interface gave the terminal back. Does nothing if no signal
        /// came. The shell then sees that the signal ended the program,
        /// as it would without the interface.
        pub fn end_as_asked(mut self) {
            let Some(signal) = self.received() else {
                return;
            };
            self.unregister();
            let _ = low_level::emulate_default_handler(signal);
        }

        fn unregister(&mut self) {
            for id in self.ids.drain(..) {
                low_level::unregister(id);
            }
        }

        /// Returns true if the interface catches every one of the signals.
        #[cfg(test)]
        pub fn catches_all(&self) -> bool {
            self.ids.len() == END_SIGNALS.len()
        }
    }

    impl Drop for EndSignals {
        fn drop(&mut self) {
            self.unregister();
        }
    }
}

#[cfg(unix)]
pub use unix::EndSignals;

/// Other systems have no such signals, so nothing ends the interface from
/// outside.
#[cfg(not(unix))]
pub struct EndSignals;

#[cfg(not(unix))]
impl EndSignals {
    pub fn register() -> EndSignals {
        EndSignals
    }

    pub fn received(&self) -> Option<i32> {
        None
    }

    pub fn end_as_asked(self) {}
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use signal_hook::consts::SIGTERM;

    #[test]
    fn a_signal_from_outside_is_caught_and_remembered() {
        let signals = EndSignals::register();
        // Without the handlers, the signal below would end the tests.
        assert!(signals.catches_all());
        assert_eq!(signals.received(), None);
        signal_hook::low_level::raise(SIGTERM).unwrap();
        assert_eq!(signals.received(), Some(SIGTERM));
    }
}
