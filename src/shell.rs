//! Win32 desktop composition. Only Papan's own windows are moved or painted.
//! Explorer owns its desktop workers, icons and wallpaper settings.
use crate::board::{Cells, Ui, R};
use std::{
    cell::Cell,
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};
#[derive(Clone, Copy, Debug)]
pub struct Hosts {
    pub icons: HWND,
    pub wall: HWND,
    pub list: HWND,
}
unsafe fn pid(hwnd: HWND) -> u32 {
    let mut v = 0;
    GetWindowThreadProcessId(hwnd, &mut v);
    v
}
unsafe fn shell_size(h: HWND) -> bool {
    let mut rect: RECT = zeroed();
    GetWindowRect(h, &mut rect) != 0
        && rect.left <= 0
        && rect.top <= 0
        && rect.right >= GetSystemMetrics(SM_CXSCREEN)
        && rect.bottom >= GetSystemMetrics(SM_CYSCREEN)
}
thread_local! {
    static LAST_REQUEST: Cell<Option<(u32, Instant)>> = const { Cell::new(None) };
}
pub unsafe fn hosts() -> Option<Hosts> {
    if let Some(h) = find_hosts() {
        return Some(h);
    }
    // After login or an Explorer restart the icon view may still live directly
    // under Progman. Request its own wallpaper worker, then rediscover BOTH
    // surfaces; never attach to the icon view or assume the request succeeded.
    let prog = GetShellWindow();
    if prog.is_null()
        || prog != FindWindowW(w!("Progman"), null())
        || !shell_size(prog)
        || IsWindowVisible(prog) == 0
        || FindWindowExW(prog, null_mut(), w!("SHELLDLL_DefView"), null()).is_null()
    {
        return None;
    }
    let owner = pid(prog);
    if owner == 0
        || LAST_REQUEST.with(|v| {
            v.get()
                .is_some_and(|(p, t)| p == owner && t.elapsed() < Duration::from_secs(3))
        })
    {
        return None;
    }
    LAST_REQUEST.with(|v| v.set(Some((owner, Instant::now()))));
    // Undocumented Explorer request used by desktop wallpaper clients on Win10.
    // An unresponsive shell must not indefinitely block launch or recovery.
    let mut result = 0;
    SendMessageTimeoutW(
        prog,
        0x052c,
        0x0d,
        1,
        SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
        800,
        &mut result,
    );
    find_hosts()
}
unsafe fn find_hosts() -> Option<Hosts> {
    let prog = GetShellWindow();
    if prog.is_null() {
        return None;
    }
    let proc = pid(prog);
    let mut scan = null_mut();
    for _ in 0..256 {
        scan = FindWindowExW(null_mut(), scan, w!("WorkerW"), null());
        if scan.is_null() {
            break;
        }
        if IsWindowVisible(scan) == 0 || pid(scan) != proc || !shell_size(scan) {
            continue;
        }
        let v = FindWindowExW(scan, null_mut(), w!("SHELLDLL_DefView"), null());
        if v.is_null() {
            continue;
        }
        let list = FindWindowExW(v, null_mut(), w!("SysListView32"), null());
        if list.is_null() {
            continue;
        }
        let mut wall = scan;
        for _ in 0..64 {
            wall = FindWindowExW(null_mut(), wall, w!("WorkerW"), null());
            if wall.is_null() {
                break;
            }
            if pid(wall) == proc
                && IsWindowVisible(wall) != 0
                && shell_size(wall)
                && FindWindowExW(wall, null_mut(), w!("SHELLDLL_DefView"), null()).is_null()
            {
                return Some(Hosts {
                    icons: scan,
                    wall,
                    list,
                });
            }
        }
    }
    None
}
pub unsafe fn grid(host: Hosts) -> Option<Cells> {
    if IsWindowVisible(host.list) == 0 {
        return Some((76, 101, vec![]));
    }
    let (dx, dy, mut points) = crate::icons::read()?;
    let mut o = POINT { x: 0, y: 0 };
    if ClientToScreen(host.list, &mut o) == 0 {
        return None;
    }
    for xy in &mut points {
        xy.0 += o.x;
        xy.1 += o.y
    }
    Some((dx, dy, points))
}
pub unsafe fn work() -> R {
    let mut r: RECT = zeroed();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) == 0 {
        return R(
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN) - 50,
        );
    }
    R(r.left, r.top, r.right - r.left, r.bottom - r.top)
}
// Keep the pixel-free input target directly above the desktop, below ordinary apps.
// SWP_NOACTIVATE is crucial after Win+D and after the user activates the input target.
pub unsafe fn order(input: HWND, host: HWND) {
    if host.is_null() || IsWindow(host) == 0 {
        return;
    }
    let prev = GetWindow(host, GW_HWNDPREV);
    if prev == input && IsWindowVisible(input) != 0 && IsIconic(input) == 0 {
        return;
    }
    if IsIconic(input) != 0 {
        ShowWindow(input, SW_SHOWNOACTIVATE);
    }
    let after = if prev.is_null() || GetWindowLongW(prev, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
        HWND_TOP
    } else if prev == input {
        HWND_BOTTOM
    } else {
        prev
    };
    let flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
    // An elevated/system window preceding WorkerW can yield ERROR_ACCESS_DENIED.
    // Let Windows place this process at the bottom of its own application band.
    if SetWindowPos(input, after, 0, 0, 0, 0, flags) == 0
        && SetWindowPos(input, HWND_BOTTOM, 0, 0, 0, 0, flags) == 0
    {
        ShowWindow(input, SW_HIDE);
    }
}
unsafe fn combine(region: HRGN, R(x, y, w, h): R, op: i32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let a = CreateRectRgn(x, y, x + w, y + h);
    if !a.is_null() {
        CombineRgn(region, region, a, op);
        DeleteObject(a);
    }
}
pub unsafe fn shape(input: HWND, u: &Ui, allow: bool) {
    let h = CreateRectRgn(0, 0, 0, 0);
    if h.is_null() {
        ShowWindow(input, SW_HIDE);
        return;
    }
    if allow {
        for r in u.areas() {
            combine(h, r, RGN_OR)
        }
        combine(h, u.work, RGN_AND);
        for &r in &u.blocked {
            combine(h, r, RGN_DIFF)
        }
    }
    if SetWindowRgn(input, h, 0) == 0 {
        DeleteObject(h);
        ShowWindow(input, SW_HIDE);
    }
}
pub unsafe fn repaint(host: Hosts) {
    let shell = GetShellWindow();
    if shell.is_null() {
        return;
    }
    for hwnd in [host.wall, host.icons] {
        if IsWindow(hwnd) != 0 && pid(hwnd) == pid(shell) {
            RedrawWindow(
                hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }
}
pub struct MenuState {
    pub portable: bool,
    pub history: (bool, bool),
    pub selected: usize,
    pub windows: bool,
}
pub unsafe fn panel(owner: HWND, state: MenuState) -> i32 {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    AppendMenuW(menu, MF_STRING, 1, w!("Catatan baru"));
    AppendMenuW(menu, MF_STRING, 2, w!("Daftar baru"));
    AppendMenuW(menu, MF_STRING, 3, w!("Tambah gambar…"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let enabled = |yes| {
        if yes {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        }
    };
    AppendMenuW(menu, enabled(state.history.0), 9, w!("Urungkan\tCtrl+Z"));
    AppendMenuW(menu, enabled(state.history.1), 10, w!("Ulangi\tCtrl+Y"));
    let delete = if state.selected > 1 {
        format!("Hapus {} objek dari Papan\tDelete", state.selected)
    } else {
        "Hapus dari Papan\tDelete".to_string()
    };
    let caption: Vec<u16> = delete.encode_utf16().chain(Some(0)).collect();
    AppendMenuW(menu, enabled(state.selected > 0), 11, caption.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, 8, w!("Pilih semua coretan"));
    AppendMenuW(menu, MF_STRING, 4, w!("Rapikan ikon alat"));
    AppendMenuW(
        menu,
        MF_STRING,
        12,
        if state.windows {
            w!("Latar · Gunakan latar Papan")
        } else {
            w!("Latar · Gunakan wallpaper Windows")
        },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    if state.portable {
        AppendMenuW(
            menu,
            MF_STRING
                | if crate::startup::enabled().unwrap_or(false) {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            7,
            w!("Mulai saat masuk Windows"),
        );
    }
    AppendMenuW(menu, MF_STRING, 5, w!("Cara pakai"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, 6, w!("Keluar dari Papan"));
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        owner,
        null(),
    );
    DestroyMenu(menu);
    command
}
