//! Mirror Explorer's existing selection rectangle. No input injection or shell
//! selection writes. The WinEvent subscription is scoped to the desktop list's
//! own process and thread. We sample the cursor only during its left drag.
use crate::{
    access,
    board::{Pt, Selection, Ui, R},
    App,
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    UI::{
        Accessibility::*, Controls::LVM_GETSELECTEDCOUNT, Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub const SAMPLE: usize = 2;
pub const FINISH: u32 = WM_APP + 6;
struct Sweep {
    origin: Pt,
    base: Selection,
    ink_only: bool,
    captured: bool,
}

#[derive(Default)]
pub struct DesktopSelection {
    handle: HWINEVENTHOOK,
    list: HWND,
    sweep: Option<Sweep>,
    pub mirrored: bool,
}

impl Drop for DesktopSelection {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                UnhookWinEvent(self.handle);
            }
        }
    }
}

impl DesktopSelection {
    pub unsafe fn watch(list: HWND) -> Self {
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(list, &mut pid);
        if thread == 0 || pid == 0 {
            return Self::default();
        }
        let handle = SetWinEventHook(
            EVENT_SYSTEM_CAPTURESTART,
            EVENT_SYSTEM_CAPTUREEND,
            null_mut(),
            Some(capture),
            pid,
            thread,
            WINEVENT_OUTOFCONTEXT,
        );
        Self {
            handle,
            list,
            sweep: None,
            mirrored: false,
        }
    }
    pub unsafe fn clear(&mut self, input: HWND) {
        if self.sweep.take().is_some() {
            KillTimer(input, SAMPLE);
        }
        self.mirrored = false;
    }
    pub fn available(&self) -> bool {
        !self.handle.is_null()
    }
}

fn eligible(u: &Ui) -> bool {
    !u.brush && !u.choosing && !u.dragging() && !u.editing()
}

unsafe fn pressed() -> bool {
    let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    GetAsyncKeyState(key as i32) < 0
}
unsafe fn cursor() -> Option<Pt> {
    let mut pt = POINT { x: 0, y: 0 };
    (GetCursorPos(&mut pt) != 0).then_some((pt.x, pt.y))
}

// A single click can cause multiple capture transfers on the same list.
// Preserve the first origin and only commit at the final button release.
unsafe extern "system" fn capture(
    h: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _obj: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    access(|a| {
        if a.desktop.handle != h || a.desktop.list != hwnd || !a.valid || !eligible(&a.ui) {
            return;
        }
        if event == EVENT_SYSTEM_CAPTURESTART && pressed() {
            if let Some(s) = a.desktop.sweep.as_mut() {
                s.captured = true;
                return;
            }
            let Some(origin) = cursor() else { return };
            let ink_only = GetAsyncKeyState(VK_SHIFT as i32) < 0;
            let add = !ink_only && GetAsyncKeyState(VK_CONTROL as i32) < 0;
            let base = if add {
                a.ui.selected.clone()
            } else {
                Selection::default()
            };
            if !add && a.desktop.mirrored {
                a.ui.selected.clear();
                a.ui.notice = None;
                a.desktop.mirrored = false;
                a.refresh(true);
            }
            if !a.ui.work.has(origin) || a.ui.blocked.iter().any(|r| r.has(origin)) {
                return;
            }
            a.desktop.sweep = Some(Sweep {
                origin,
                base,
                ink_only,
                captured: true,
            });
            SetTimer(a.input, SAMPLE, 40, None);
        } else if event == EVENT_SYSTEM_CAPTUREEND {
            let Some(s) = a.desktop.sweep.as_mut() else {
                return;
            };
            s.captured = false;
            if !pressed() {
                if let Some(p) = cursor() {
                    PostMessageW(a.input, FINISH, p.0 as usize, p.1 as isize);
                }
            }
        }
    });
}

fn in_desktop(a: &App, foreground: HWND) -> bool {
    a.valid && a.host.is_some_and(|h| foreground == h.icons) && eligible(&a.ui)
}
impl App {
    // Leave the operating system in charge of the actual desktop and all its files.
    pub unsafe fn sample_desktop(&mut self, end: Option<Pt>) -> bool {
        let Some(s) = self.desktop.sweep.as_ref() else {
            KillTimer(self.input, SAMPLE);
            return false;
        };
        if end.is_some() && s.captured {
            return false;
        }
        let cancel =
            !in_desktop(self, GetForegroundWindow()) || (end.is_none() && !s.captured && pressed());
        if !cancel && end.is_none() && !pressed() {
            // Button-up can race the last notification. Use the same finish path.
            if let Some(p) = cursor() {
                self.desktop.sweep.as_mut().unwrap().captured = false;
                PostMessageW(self.input, FINISH, p.0 as usize, p.1 as isize);
            } else {
                self.desktop.clear(self.input);
            }
            return false;
        }
        let point = end.or_else(|| cursor());
        let mut next = s.base.clone();
        if let Some(pt) = point.filter(|_| !cancel) {
            let r = R::between(s.origin, pt);
            if r.2 > 4 || r.3 > 4 {
                next.extend(&self.ui.b, &self.ui.tools, r, s.ink_only);
            }
        }
        let done = cancel || end.is_some();
        if done {
            self.desktop.clear(self.input);
        }
        if next != self.ui.selected {
            self.ui.selected = next;
            self.ui.notice = None;
            self.refresh(done);
        } else if done && self.ui.selected.count() > 0 {
            self.refresh(true);
        }
        self.desktop.mirrored = !cancel && self.ui.selected.count() > 0;
        done && self.desktop.mirrored
    }
    pub unsafe fn clear_if_inactive(&mut self) {
        if self.desktop.mirrored
            && self.desktop.sweep.is_none()
            && !in_desktop(self, GetForegroundWindow())
        {
            self.desktop.mirrored = false;
            self.ui.selected.clear();
            self.ui.notice = None;
            self.refresh(true);
        }
    }
}

pub unsafe fn finish(p: Pt) {
    let Some((input, host)) = access(|a| {
        if a.sample_desktop(Some(p)) {
            a.host.map(|h| (a.input, h))
        } else {
            None
        }
    })
    .flatten() else {
        return;
    };
    let mut count = 0usize;
    let known = SendMessageTimeoutW(
        host.list,
        LVM_GETSELECTEDCOUNT,
        0,
        0,
        SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
        60,
        &mut count,
    ) != 0;
    if GetForegroundWindow() != host.icons {
        return;
    }
    // Only a board-only selection can take keyboard focus. Do not steal a
    // selection of real files from Explorer, or assume Windows granted focus.
    if known && count == 0 && SetForegroundWindow(input) != 0 && GetForegroundWindow() == input {
        SetFocus(input);
        access(|a| {
            a.desktop.mirrored = false;
            a.order();
        });
        return;
    }
    access(|a| {
        if !a.desktop.mirrored {
            return;
        }
        let n = a.ui.selected.count();
        if known && count == 0 {
            a.ui.toast(format!(
                "{n} dipilih di Papan  ·  Seret atau klik kanan pada pilihan"
            ));
        } else {
            a.ui.toast("Delete berlaku di Windows  ·  Klik kanan objek untuk menghapus dari Papan");
        }
        a.refresh(false);
    });
}
