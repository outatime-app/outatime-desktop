//! Global hotkeys: shortcuts that work whichever window has the focus.
//!
//! Windows delivers a hotkey to the thread that registered it, so a small thread of its own does
//! the registering and listening; the app polls it from the main thread.

use std::sync::mpsc::{channel, Receiver, Sender};

use crate::shortcut::Action;

/// A hotkey to register: what it does, Windows modifier flags and virtual-key code.
pub type Binding = (Action, u32, u32);

enum Cmd {
    /// Replace the registered hotkeys by these.
    Set(Vec<Binding>),
}

pub struct Hotkeys {
    cmd: Sender<Cmd>,
    fired: Receiver<Action>,
}

impl Hotkeys {
    pub fn start() -> Hotkeys {
        let (cmd, cmd_rx) = channel();
        let (fired_tx, fired) = channel();
        if let Err(e) = std::thread::Builder::new().name("hotkeys".into()).spawn(move || listen(cmd_rx, fired_tx)) {
            tracing::warn!("hotkey thread did not start: {e}");
        }
        Hotkeys { cmd, fired }
    }

    /// Register exactly these hotkeys (an empty list releases them all).
    pub fn set(&self, bindings: Vec<Binding>) {
        let _ = self.cmd.send(Cmd::Set(bindings));
    }

    /// Hotkeys pressed since the last call.
    pub fn pressed(&self) -> Vec<Action> {
        self.fired.try_iter().collect()
    }
}

#[cfg(windows)]
fn listen(cmd: Receiver<Cmd>, fired: Sender<Action>) {
    use std::sync::mpsc::TryRecvError;
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};

    let mut registered: Vec<i32> = Vec::new();
    let release = |registered: &mut Vec<i32>| {
        for id in registered.drain(..) {
            // SAFETY: a thread hotkey (no window) registered below by this same thread.
            unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
        }
    };
    loop {
        loop {
            match cmd.try_recv() {
                Ok(Cmd::Set(list)) => {
                    release(&mut registered);
                    for (action, mods, vk) in list {
                        // SAFETY: plain call; a null window makes it a hotkey of this thread.
                        let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), action.id(), mods | MOD_NOREPEAT, vk) };
                        if ok != 0 {
                            registered.push(action.id());
                        } else {
                            tracing::warn!("shortcut for {action:?} is taken by another app");
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    release(&mut registered);
                    return;
                }
            }
        }
        // SAFETY: MSG is plain data, so all zeroes is a valid value.
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        // SAFETY: `msg` is a valid, writable MSG; a null window reads this thread's own queue.
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) } != 0 {
            if let Some(action) = Action::from_id(msg.wParam as i32) {
                let _ = fired.send(action);
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(not(windows))]
fn listen(_cmd: Receiver<Cmd>, _fired: Sender<Action>) {}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_F8, VK_MENU};

    /// Presses Ctrl+Alt+F8 for real, so it needs an interactive desktop: run with `--ignored`.
    #[test]
    #[ignore]
    fn a_registered_hotkey_reaches_the_app() {
        let keys = Hotkeys::start();
        keys.set(vec![(Action::Snooze, 0x3, VK_F8 as u32)]);
        std::thread::sleep(Duration::from_millis(300));
        let press = |vk: u16, up: bool| {
            // SAFETY: plain call that injects one key event.
            unsafe { keybd_event(vk as u8, 0, if up { KEYEVENTF_KEYUP } else { 0 }, 0) };
        };
        press(VK_CONTROL, false);
        press(VK_MENU, false);
        press(VK_F8, false);
        press(VK_F8, true);
        press(VK_MENU, true);
        press(VK_CONTROL, true);
        let start = Instant::now();
        let mut got = Vec::new();
        while got.is_empty() && start.elapsed() < Duration::from_secs(2) {
            got = keys.pressed();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(got, vec![Action::Snooze]);
        // Released again: the same keys now reach nobody.
        keys.set(Vec::new());
        std::thread::sleep(Duration::from_millis(300));
        press(VK_CONTROL, false);
        press(VK_MENU, false);
        press(VK_F8, false);
        press(VK_F8, true);
        press(VK_MENU, true);
        press(VK_CONTROL, true);
        std::thread::sleep(Duration::from_millis(400));
        assert!(keys.pressed().is_empty());
    }
}
