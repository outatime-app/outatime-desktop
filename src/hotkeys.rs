//! Global hotkeys: shortcuts that work whichever window has the focus.
//!
//! Windows delivers a hotkey to the thread that registered it, so a small thread of its own does
//! the registering and listening; the app polls it from the main thread. The thread sleeps in the
//! message loop and is woken by a thread message when it has a command, so it costs nothing idle.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use crate::shortcut::Action;

/// A hotkey to register: what it does, Windows modifier flags and virtual-key code.
pub type Binding = (Action, u32, u32);

enum Cmd {
    /// Replace the registered hotkeys by these.
    Set(Vec<Binding>),
    /// Is this combination free? Answered by trying to register it, then letting go again.
    Probe(u32, u32, Sender<bool>),
    /// Release everything and end the thread.
    Stop,
}

pub struct Hotkeys {
    cmd: Sender<Cmd>,
    fired: Receiver<Action>,
    /// Id of the listening thread (0 until it runs), so a command can wake it.
    thread: Arc<AtomicU32>,
}

impl Hotkeys {
    pub fn start() -> Hotkeys {
        let (cmd, cmd_rx) = channel();
        let (fired_tx, fired) = channel();
        let thread = Arc::new(AtomicU32::new(0));
        let id = thread.clone();
        if let Err(e) = std::thread::Builder::new().name("hotkeys".into()).spawn(move || listen(cmd_rx, fired_tx, id)) {
            tracing::warn!("hotkey thread did not start: {e}");
        }
        Hotkeys { cmd, fired, thread }
    }

    /// Hands a command to the thread and wakes it.
    fn send(&self, cmd: Cmd) -> bool {
        let sent = self.cmd.send(cmd).is_ok();
        wake(self.thread.load(Ordering::SeqCst));
        sent
    }

    /// Register exactly these hotkeys (an empty list releases them all).
    pub fn set(&self, bindings: Vec<Binding>) {
        self.send(Cmd::Set(bindings));
    }

    /// Whether another app already holds a combination (flags and virtual-key code). When in
    /// doubt, say it is free.
    pub fn is_free(&self, flags: u32, vk: u32) -> bool {
        let (tx, rx) = channel();
        if !self.send(Cmd::Probe(flags, vk, tx)) {
            return true;
        }
        rx.recv_timeout(std::time::Duration::from_millis(500)).unwrap_or(true)
    }

    /// Hotkeys pressed since the last call.
    pub fn pressed(&self) -> Vec<Action> {
        self.fired.try_iter().collect()
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.send(Cmd::Stop);
    }
}

/// Wakes the thread with this id out of its wait for messages.
#[cfg(windows)]
fn wake(thread: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
    if thread != 0 {
        // SAFETY: plain call; the message carries no pointers, and a thread that is gone just fails.
        unsafe { PostThreadMessageW(thread, WM_APP, 0, 0) };
    }
}

#[cfg(not(windows))]
fn wake(_thread: u32) {}

/// Hotkey id used only while testing a combination.
#[cfg(windows)]
const PROBE_ID: i32 = 100;

/// The keys held down right now (read from the keyboard state, whichever window has the focus).
#[cfg(windows)]
pub fn held_keys() -> crate::shortcut::Held {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = |vk: u32| {
        // SAFETY: plain call reading the keyboard state.
        (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
    };
    crate::shortcut::Held {
        ctrl: down(0x11),
        alt: down(0x12),
        shift: down(0x10),
        win: down(0x5B) || down(0x5C),
        key: crate::shortcut::catalog().iter().find(|(_, vk)| down(*vk)).map(|(n, _)| n.clone()),
    }
}

#[cfg(not(windows))]
pub fn held_keys() -> crate::shortcut::Held {
    crate::shortcut::Held::default()
}

#[cfg(windows)]
fn listen(cmd: Receiver<Cmd>, fired: Sender<Action>, thread: Arc<AtomicU32>) {
    use std::sync::mpsc::TryRecvError;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_USER};

    let mut registered: Vec<i32> = Vec::new();
    let release = |registered: &mut Vec<i32>| {
        for id in registered.drain(..) {
            // SAFETY: a thread hotkey (no window) registered below by this same thread.
            unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
        }
    };
    // SAFETY: MSG is plain data, so all zeroes is a valid value.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // Looking at the queue creates it; only then can other threads post to this one.
    // SAFETY: `msg` is a valid, writable MSG; a null window reads this thread's own queue.
    unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE) };
    // SAFETY: plain call.
    thread.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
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
                Ok(Cmd::Probe(mods, vk, reply)) => {
                    // SAFETY: as above; the id is not one of the actions' ids.
                    let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), PROBE_ID, mods | MOD_NOREPEAT, vk) } != 0;
                    if ok {
                        // SAFETY: registered just above by this thread.
                        unsafe { UnregisterHotKey(std::ptr::null_mut(), PROBE_ID) };
                    }
                    let _ = reply.send(ok);
                }
                Ok(Cmd::Stop) => {
                    release(&mut registered);
                    return;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    release(&mut registered);
                    return;
                }
            }
        }
        // Sleep until a hotkey is pressed or a command wakes the thread.
        // SAFETY: `msg` is a valid, writable MSG; a null window reads this thread's own queue.
        let got = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if got <= 0 {
            release(&mut registered);
            return;
        }
        if msg.message == WM_HOTKEY {
            if let Some(action) = Action::from_id(msg.wParam as i32) {
                let _ = fired.send(action);
            }
        }
    }
}

#[cfg(not(windows))]
fn listen(_cmd: Receiver<Cmd>, _fired: Sender<Action>, _thread: Arc<AtomicU32>) {}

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

    /// Holds Ctrl+Alt+J down for real and checks the keyboard state sees exactly that.
    #[test]
    #[ignore]
    fn held_keys_see_a_real_combination() {
        let press = |vk: u16, up: bool| {
            // SAFETY: plain call that injects one key event.
            unsafe { keybd_event(vk as u8, 0, if up { KEYEVENTF_KEYUP } else { 0 }, 0) };
        };
        press(VK_CONTROL, false);
        press(VK_MENU, false);
        press(b'J' as u16, false);
        std::thread::sleep(Duration::from_millis(100));
        let held = held_keys();
        press(b'J' as u16, true);
        press(VK_MENU, true);
        press(VK_CONTROL, true);
        assert_eq!((held.ctrl, held.alt, held.shift, held.win, held.key.as_deref()), (true, true, false, false, Some("J")));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(held_keys(), crate::shortcut::Held::default());
    }
}
