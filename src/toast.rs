//! The countdown the small notes near the tray share (`sync_alert`, `support`).
//!
//! The bar runs down over `show_for`, waits while the mouse is over the note, and the note hides
//! itself at zero.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use crate::platform;

const STEP: Duration = Duration::from_millis(100);

pub struct Countdown {
    tick: Rc<Timer>,
    /// Milliseconds the note has been on screen with the mouse away from it.
    shown_ms: Rc<Cell<u32>>,
    show_for: Duration,
}

impl Countdown {
    pub fn new(show_for: Duration) -> Countdown {
        Countdown { tick: Rc::new(Timer::default()), shown_ms: Rc::new(Cell::new(0)), show_for }
    }

    /// Start (or restart) the bar for a note that is shown; `set_progress` draws it, 1 down to 0.
    pub fn start<T: ComponentHandle + 'static>(&self, toast: &T, set_progress: fn(&T, f32)) {
        self.shown_ms.set(0);
        set_progress(toast, 1.0);
        let weak = toast.as_weak();
        let tick = Rc::downgrade(&self.tick);
        let shown_ms = self.shown_ms.clone();
        let show_for = self.show_for;
        self.tick.start(TimerMode::Repeated, STEP, move || {
            let (Some(toast), Some(tick)) = (weak.upgrade(), tick.upgrade()) else { return };
            if !toast.window().is_visible() {
                tick.stop();
                return;
            }
            if !platform::cursor_over(toast.window()) {
                shown_ms.set(shown_ms.get() + STEP.as_millis() as u32);
            }
            let left = 1.0 - shown_ms.get() as f32 / show_for.as_millis() as f32;
            set_progress(&toast, left.max(0.0));
            if left <= 0.0 {
                tick.stop();
                let _ = toast.hide();
            }
        });
    }

    /// Stop the bar (the note was closed some other way).
    pub fn stop(&self) {
        self.tick.stop();
    }
}
