#![windows_subsystem = "windows"]
mod board;
#[cfg(test)]
mod board_tests;
mod desktop_selection;
mod draw;
mod icons;
mod import;
mod shell;
mod startup;
mod storage;
mod surface;
use board::{Pt, Ui, R};
use shell::Hosts;
use std::{
    cell::RefCell,
    mem::zeroed,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use surface::Surface;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const REORDER: u32 = WM_APP + 1;
const PICK: u32 = WM_APP + 2;
const RESET: u32 = WM_APP + 3;
const HELP: u32 = WM_APP + 4;
const DUMP: u32 = WM_APP + 5;
const INPUT_CLASS: *const u16 = w!("PapanInput");
const CANVAS_CLASS: *const u16 = w!("PapanBoard");
struct App {
    input: HWND,
    canvas: HWND,
    host: Option<Hosts>,
    desktop: desktop_selection::DesktopSelection,
    ui: Ui,
    surf: Surface,
    dirty: bool,
    valid: bool,
    scan: Instant,
    surrogate: Option<u16>,
    diag: Option<PathBuf>,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
// Modal dialogs and user32 calls can re-enter the window procedure.
fn access<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| {
        let mut g = a.try_borrow_mut().ok()?;
        g.as_mut().map(f)
    })
}
impl App {
    unsafe fn refresh(&mut self, shape: bool) {
        self.dirty = true;
        if self.host.is_some() && shape {
            shell::shape(self.input, &self.ui, self.valid)
        }
        InvalidateRect(self.canvas, null(), 0);
    }
    unsafe fn order(&self) {
        if self.valid {
            if let Some(host) = self.host {
                shell::order(self.input, host.icons)
            }
        }
    }
    fn render(&mut self) {
        if self.dirty {
            draw::render(&mut self.surf, &self.ui);
            self.dirty = false;
        }
    }
    unsafe fn dump(&mut self) {
        if let Some(path) = self.diag.clone() {
            self.render();
            self.surf.dump(&path.join("papan.png"));
            let mut rect: RECT = zeroed();
            GetWindowRect(self.input, &mut rect);
            let meta=format!("canvas={} input={} focus={} active={} host={:?} rect={},{},{},{} tools={:?} cells={} edit={} objects={} saved={}",
 self.canvas as usize,self.input as usize,GetFocus()==self.input,GetForegroundWindow()==self.input,self.host,
 rect.left,rect.top,rect.right,rect.bottom,self.ui.tools,self.ui.blocked.len(),self.ui.editing(),self.ui.b.items.len(),self.ui.failure.is_none());
            let meta = format!(
                "{meta} choosing={} selected={:?} icons={:?} windows={} band={:?}",
                self.ui.choosing,
                self.ui.selected.items,
                self.ui.selected.tools,
                self.ui.b.windows_wallpaper,
                self.ui.band
            );
            let meta = format!(
                "{meta} native={} mirrored={} history={:?}",
                self.desktop.available(),
                self.desktop.mirrored,
                self.ui.history_available()
            );
            let _ = std::fs::write(path.join("status.txt"), meta);
        }
    }
}
unsafe fn show_message(msg: &str) {
    let text: Vec<u16> = msg.encode_utf16().chain(Some(0)).collect();
    MessageBoxW(
        null_mut(),
        text.as_ptr(),
        w!("Papan"),
        MB_OK | MB_ICONINFORMATION,
    );
}
fn coord(l: LPARAM) -> Pt {
    (l as i16 as i32, (l >> 16) as i16 as i32)
}
unsafe fn create_board(host: Hosts, width: i32, height: i32) -> HWND {
    let mut o = POINT { x: 0, y: 0 };
    ScreenToClient(host.wall, &mut o);
    CreateWindowExW(
        WS_EX_NOACTIVATE,
        CANVAS_CLASS,
        w!("Papan"),
        WS_CHILD | WS_CLIPSIBLINGS,
        o.x,
        o.y,
        width,
        height,
        host.wall,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    )
}
unsafe fn check_shell() {
    let Some(host) = access(|a| a.host).flatten() else {
        return;
    };
    if IsWindowVisible(host.wall) == 0
        || IsWindowVisible(host.icons) == 0
        || IsWindow(host.list) == 0
        || access(|a| IsWindow(a.canvas) == 0).unwrap_or(true)
    {
        access(|a| {
            if a.valid {
                a.valid = false;
                a.desktop.clear(a.input);
                a.desktop = Default::default();
                shell::shape(a.input, &a.ui, false);
                a.ui.cancel_pointer();
                a.ui.end_edit(false);
                a.ui.stop_modes();
            }
        });
        if let Some(next) = shell::hosts() {
            if let Some(cells) = shell::grid(next) {
                let board = create_board(
                    next,
                    GetSystemMetrics(SM_CXSCREEN),
                    GetSystemMetrics(SM_CYSCREEN),
                );
                if !board.is_null() {
                    access(|a| {
                        if IsWindow(a.canvas) != 0 && a.canvas != board {
                            DestroyWindow(a.canvas);
                        }
                        a.canvas = board;
                        a.surf.invalidate_wallpaper();
                        a.host = Some(next);
                        a.desktop = desktop_selection::DesktopSelection::watch(next.list);
                        a.ui.icons = cells;
                        a.valid = true;
                        a.ui.work = shell::work();
                        a.ui.arrange();
                        a.refresh(true);
                    });
                    ShowWindow(board, SW_SHOWNOACTIVATE);
                    UpdateWindow(board);
                }
            }
        }
        return;
    }
    let must_scan = access(|a| a.scan.elapsed() >= Duration::from_millis(1600) && !a.ui.dragging())
        .unwrap_or(false);
    if !must_scan {
        return;
    }
    access(|a| a.scan = Instant::now());
    let grid = shell::grid(host);
    let area = shell::work();
    access(|a| {
        if a.ui.dragging() {
            return;
        }
        let valid = grid.is_some();
        if a.valid != valid || grid.as_ref().is_some_and(|g| g != &a.ui.icons) || area != a.ui.work
        {
            if let Some(cells) = grid {
                a.ui.icons = cells;
            }
            a.valid = valid;
            a.ui.work = area;
            a.ui.arrange();
            a.refresh(true);
        }
    });
}
unsafe fn key_down(h: HWND, v: u32) {
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    if ctrl && v == 86 && access(|a| !a.ui.editing() && !a.ui.dragging()).unwrap_or(false) {
        let data = import::paste_image(h);
        access(|a| {
            match data {
                Ok(Some(bytes)) => {
                    a.ui.brush = false;
                    if let Err(e) = a.ui.add_picture(bytes) {
                        a.ui.toast(e)
                    }
                }
                Ok(None) => {
                    a.ui.toast("Salin gambar dahulu atau klik Teks untuk menempel tulisan.")
                }
                Err(e) => a.ui.toast(e),
            }
            a.refresh(true);
        });
        return;
    }
    let text = if ctrl && v == 86 && access(|a| a.ui.editing()).unwrap_or(false) {
        import::paste_text(h)
    } else {
        None
    };
    if v == 27 && GetCapture() == h {
        ReleaseCapture();
    }
    access(|a| {
        let u = &mut a.ui;
        if v == 27 {
            u.cancel_pointer();
            u.end_edit(true);
            u.stop_modes()
        } else if u.dragging() {
            return;
        } else if u.editing() {
            match v {
                13 if shift => u.insert("\n"),
                13 => u.end_edit(false),
                86 if ctrl => {
                    if let Some(t) = text {
                        u.insert(&t)
                    }
                }
                65 if ctrl => u.edit_key(65),
                8 | 35 | 36 | 37 | 39 | 46 => u.edit_key(v),
                _ => return,
            }
        } else if ctrl && v == 65 {
            u.select_all(shift)
        } else if ctrl && v == 90 {
            u.undo(shift)
        } else if ctrl && v == 89 {
            u.undo(true)
        } else if v == 46 {
            u.delete()
        } else {
            return;
        }
        a.refresh(true);
    });
}
unsafe fn char_input(ch: u16) {
    if ch < 32 || ch == 127 {
        return;
    }
    access(|a| {
        if !a.ui.editing() {
            return;
        }
        if (0xd800..=0xdbff).contains(&ch) {
            a.surrogate = Some(ch);
            return;
        }
        let s = if let Some(first) = a.surrogate.take() {
            String::from_utf16_lossy(&[first, ch])
        } else {
            String::from_utf16_lossy(&[ch])
        };
        a.ui.insert(&s);
        a.refresh(true);
    });
}
unsafe fn context_menu(h: HWND, point: Pt) {
    let Some(state) = access(|a| {
        a.ui.prepare_menu(point);
        a.refresh(true);
        shell::MenuState {
            portable: a.host.is_some() && a.diag.is_none(),
            history: a.ui.history_available(),
            selected: a.ui.selected.items.len(),
            windows: a.ui.b.windows_wallpaper,
        }
    }) else {
        return;
    };
    let cmd = shell::panel(h, state);
    match cmd {
        1 | 2 | 9..=12 => {
            SetFocus(h);
            access(|a| {
                let action = match cmd {
                    1 => 1,
                    2 => 4,
                    9 => 5,
                    10 => 6,
                    11 => 7,
                    12 => 8,
                    _ => unreachable!(),
                };
                a.ui.action(action);
                a.refresh(true);
            });
        }
        3 => {
            PostMessageW(h, PICK, 0, 0);
        }
        4 => {
            PostMessageW(h, RESET, 0, 0);
        }
        5 => {
            PostMessageW(h, HELP, 0, 0);
        }
        6 => {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
        8 => {
            SetFocus(h);
            access(|a| {
                a.ui.select_all(true);
                a.refresh(true);
            });
        }
        7 => {
            let msg = match startup::toggle() {
                Ok(true) => "Mulai otomatis aktif".into(),
                Ok(false) => "Mulai otomatis nonaktif".into(),
                Err(e) => e,
            };
            access(|a| {
                a.ui.toast(msg);
                a.refresh(false);
            });
        }
        _ => {}
    }
}
unsafe extern "system" fn wnd(h: HWND, m: u32, wparam: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() {
                access(|a| {
                    if a.canvas == h {
                        a.render();
                        a.surf.blit_rect(dc, ps.rcPaint)
                    }
                });
            }
            EndPaint(h, &ps);
            return 0;
        }
        WM_MOUSEACTIVATE => return MA_ACTIVATE as _,
        WM_ACTIVATE => {
            if wparam & 0xffff != 0 {
                PostMessageW(h, REORDER, 0, 0);
            }
        }
        REORDER => {
            access(|a| a.order());
            return 0;
        }
        WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
            let cursor = access(|a| {
                if a.ui.brush {
                    IDC_CROSS
                } else if a.ui.editing() {
                    IDC_IBEAM
                } else {
                    IDC_ARROW
                }
            })
            .unwrap_or(IDC_ARROW);
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if !access(|a| a.valid && h == a.input).unwrap_or(false) {
                return 0;
            }
            SetFocus(h);
            SetCapture(h);
            access(|a| {
                a.ui.down(
                    coord(l),
                    m == WM_LBUTTONDBLCLK,
                    wparam & 8 != 0,
                    wparam & 4 != 0,
                );
                a.refresh(false);
                a.order()
            });
            return 0;
        }
        WM_MOUSEMOVE => {
            if wparam & 1 != 0 {
                access(|a| {
                    if a.ui.dragging() {
                        a.ui.motion(coord(l));
                        a.refresh(false)
                    }
                });
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let pick = access(|a| {
                let pick = a.ui.up(coord(l));
                a.refresh(true);
                pick
            })
            .unwrap_or(false);
            if GetCapture() == h {
                ReleaseCapture();
            }
            if pick {
                PostMessageW(h, PICK, 0, 0);
            }
            access(|a| a.order());
            return 0;
        }
        WM_RBUTTONDOWN => {
            SetFocus(h);
            return 0;
        }
        WM_RBUTTONUP => {
            context_menu(h, coord(l));
            return 0;
        }
        WM_KEYDOWN => {
            key_down(h, wparam as u32);
            return 0;
        }
        WM_CHAR => {
            char_input(wparam as u16);
            return 0;
        }
        WM_CAPTURECHANGED => {
            access(|a| {
                if a.ui.dragging() {
                    a.ui.cancel_pointer();
                    a.refresh(true)
                }
            });
            return 0;
        }
        WM_SETFOCUS => {
            access(|a| {
                if h == a.input && a.desktop.mirrored {
                    a.desktop.clear(h);
                    a.ui.notice = None;
                    a.refresh(true);
                }
            });
            return 0;
        }
        WM_KILLFOCUS => {
            access(|a| {
                if a.input != h {
                    return;
                }
                a.ui.cancel_pointer();
                a.ui.end_edit(false);
                a.ui.stop_modes();
                a.surrogate = None;
                a.refresh(true);
            });
            if GetCapture() == h {
                ReleaseCapture();
            }
            return 0;
        }
        desktop_selection::FINISH => {
            desktop_selection::finish((wparam as i32, l as i32));
            return 0;
        }
        WM_TIMER if wparam == desktop_selection::SAMPLE => {
            access(|a| a.sample_desktop(None));
            return 0;
        }
        WM_TIMER if wparam == 1 => {
            check_shell();
            access(|a| {
                a.clear_if_inactive();
                if a.ui.tick() {
                    a.refresh(false)
                }
                if !a.ui.dragging() {
                    a.order()
                }
            });
            return 0;
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
            access(|a| {
                a.surf.invalidate_wallpaper();
                if a.ui.b.windows_wallpaper {
                    a.refresh(false);
                }
            });
        }
        WM_DISPLAYCHANGE => {
            access(|a| {
                if a.host.is_some() {
                    a.valid = false;
                    shell::shape(a.input, &a.ui, false);
                    PostMessageW(a.input, WM_CLOSE, 0, 0);
                }
            });
        }
        PICK => {
            let res = import::pick(h);
            access(|a| {
                if let Err(e) = res.and_then(|data| {
                    if let Some(bytes) = data {
                        a.ui.add_picture(bytes)
                    } else {
                        Ok(())
                    }
                }) {
                    a.ui.toast(e)
                }
                a.refresh(true);
                a.order()
            });
            return 0;
        }
        RESET => {
            access(|a| {
                a.ui.reset();
                a.refresh(true)
            });
            return 0;
        }
        HELP => {
            show_message("Seret dari desktop kosong untuk memilih ikon Windows dan elemen Papan. Untuk memilih hanya isi Papan, klik Pilih dahulu. Esc mengembalikan mode desktop.\nShift+seret dalam mode Pilih hanya menandai coretan. Seret salah satu objek terpilih untuk memindahkan grup.\n\nKlik kanan objek atau ikon Papan untuk membuat daftar, menambah gambar, mengurungkan, mengulangi, menghapus pilihan atau mengganti latar.\nJika ikon Windows ikut terpilih, gunakan Hapus dari Papan di menu klik kanan objek. Tombol Delete saat desktop aktif berlaku untuk file Windows.\n\nKlik Teks untuk mengetik. Enter menyimpan, Shift+Enter membuat baris baru. Klik Kuas lalu seret untuk menggambar.");
            return 0;
        }
        DUMP => {
            access(|a| a.dump());
            return 0;
        }
        WM_QUERYENDSESSION | WM_ENDSESSION => {
            access(|a| {
                a.ui.cancel_pointer();
                a.ui.end_edit(false);
                a.ui.commit();
            });
            return 1;
        }
        WM_CLOSE => {
            let failed = access(|a| {
                a.ui.cancel_pointer();
                a.ui.end_edit(false);
                !a.ui.commit()
            })
            .unwrap_or(false);
            if failed&&MessageBoxW(null_mut(),w!("Perubahan terakhir gagal disimpan. Tetap keluar dan abaikan perubahan tersebut?"),w!("Papan"),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)!=IDYES{return 0}
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wparam, l)
}
unsafe fn create_class(name: *const u16, module: HINSTANCE) -> Result<(), String> {
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd),
        hInstance: module,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: name,
        hIcon: LoadIconW(module, 1 as _),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(format!("Registrasi jendela gagal ({})", GetLastError()));
    }
    Ok(())
}
unsafe fn launch(folder: &Path, preview: bool, diag: bool, args: &[String]) -> Result<(), String> {
    let has = |s: &str| args.iter().any(|a| a == s);
    let existing = FindWindowW(INPUT_CLASS, null());
    if !existing.is_null() {
        if has("--login") {
            return Ok(());
        }
        let msg = if has("--exit") {
            WM_CLOSE
        } else if has("--reset-layout") {
            RESET
        } else if has("--dump") && diag {
            DUMP
        } else {
            HELP
        };
        PostMessageW(existing, msg, 0, 0);
        return Ok(());
    }
    if has("--exit") || (has("--dump") && !diag) {
        return Ok(());
    }
    let mutex = CreateMutexW(null(), 0, w!("Local\\PapanWhiteboard_G_01"));
    if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    let instance = GetModuleHandleW(null());
    create_class(INPUT_CLASS, instance)?;
    create_class(CANVAS_CLASS, instance)?;
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let mut host = None;
    let mut initial_grid = None;
    if !preview {
        let retries = if has("--login") { 48 } else { 14 };
        for attempt in 0..=retries {
            host = shell::hosts();
            initial_grid = host.and_then(|h| shell::grid(h));
            if initial_grid.is_some() || attempt == retries {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    if !preview && host.is_none() {
        return Err("Lapisan wallpaper Windows belum tersedia. Buka Papan.exe --preview untuk mode jendela.".into());
    }
    let (width, height, work, grid) = if host.is_some() {
        let cells = initial_grid
            .ok_or("Posisi ikon desktop belum terbaca. Coba jalankan ulang saat Explorer siap.")?;
        (sw, sh, shell::work(), cells)
    } else {
        let w = (sw - 100).min(1250);
        let h = (sh - 146).min(740);
        (w, h, R(0, 0, w, h), (76, 101, vec![]))
    };
    let mut ui = Ui::open(folder, work, grid)?;
    if has("--reset-layout") {
        ui.reset();
    }
    let surf = Surface::new(width, height)?;
    let (canvas, input) = if let Some(host) = host {
        let board = create_board(host, width, height);
        if board.is_null() {
            return Err(format!("Kanvas gagal dibuat ({})", GetLastError()));
        }
        let target = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            INPUT_CLASS,
            w!("Papan • Desktop"),
            WS_POPUP,
            0,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        (board, target)
    } else {
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        AdjustWindowRect(&mut r, style, 0);
        let win = CreateWindowExW(
            0,
            INPUT_CLASS,
            w!("Papan  •  Mode jendela"),
            style,
            (sw - width) / 2,
            (sh - height) / 2 - 30,
            r.right - r.left,
            r.bottom - r.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        (win, win)
    };
    if input.is_null() {
        return Err(format!("Jendela input gagal dibuat ({})", GetLastError()));
    }
    APP.with(|slot| {
        *slot.borrow_mut() = Some(App {
            input,
            canvas,
            host,
            desktop: host
                .map(|h| desktop_selection::DesktopSelection::watch(h.list))
                .unwrap_or_default(),
            ui,
            surf,
            dirty: true,
            valid: true,
            scan: Instant::now(),
            surrogate: None,
            diag: if diag { Some(folder.into()) } else { None },
        })
    });
    access(|a| {
        a.render();
        a.refresh(true);
    });
    ShowWindow(canvas, if preview { SW_SHOW } else { SW_SHOWNOACTIVATE });
    UpdateWindow(canvas);
    access(|a| {
        a.order();
        a.dump()
    });
    SetTimer(input, 1, 350, None);
    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    KillTimer(input, 1);
    KillTimer(input, desktop_selection::SAMPLE);
    // Explorer may have replaced the original canvas since launch. Retire the
    // current child and erase its last frame before releasing its parent.
    let app = APP.with(|s| s.borrow_mut().take());
    if let Some(mut app) = app {
        ShowWindow(input, SW_HIDE);
        if let Some(host) = app.host {
            if IsWindow(app.canvas) != 0 && GetParent(app.canvas) == host.wall {
                let dc = GetDC(app.canvas);
                if !dc.is_null() {
                    app.surf.restore_wallpaper(dc);
                    GdiFlush();
                    ReleaseDC(app.canvas, dc);
                }
                ShowWindow(app.canvas, SW_HIDE);
                DestroyWindow(app.canvas);
            }
            shell::repaint(host);
        }
        DestroyWindow(input);
    }
    CloseHandle(mutex);
    Ok(())
}
const HELP_TEXT: &str = "Papan 0.3.0 - whiteboard desktop Windows.\n\nOpsi:\n  --preview         Buka papan dalam jendela biasa (tanpa lapisan desktop).\n  --exit            Tutup Papan yang sedang berjalan.\n  --reset-layout    Pulihkan posisi ikon alat dan rapikan objek yang tertutup.\n  --diagnostic      Gunakan folder TestData dan simpan diagnostik saat startup gagal.\n  --dump            Hanya bersama --diagnostic: simpan tangkapan layar papan ke folder TestData.\n  --help            Tampilkan bantuan ini.\n";
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        unsafe { show_message(HELP_TEXT) };
        return;
    }
    let preview = args.iter().any(|a| a == "--preview");
    let diag = args.iter().any(|a| a == "--diagnostic");
    let Some(base) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    else {
        unsafe { show_message("Tidak dapat menentukan lokasi Papan.exe.") };
        return;
    };
    let dir = base.join(if diag { "TestData" } else { "Data" });
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        if let Err(e) = launch(&dir, preview, diag, &args) {
            if diag {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join("error.txt"), e);
            } else {
                show_message(&e)
            }
        }
        if hr >= 0 {
            CoUninitialize()
        }
    }
}
