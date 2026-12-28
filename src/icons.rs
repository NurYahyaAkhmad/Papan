//! Read the desktop through Explorer's public IFolderView interface, on the caller's COM STA.
//! See https://devblogs.microsoft.com/oldnewthing/20130318-00/?p=4933/
use std::{ffi::c_void, ptr::null_mut};

type Ptr = *mut c_void;
type Hr = i32;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const fn guid(id: u128) -> Guid {
    Guid(
        (id >> 96) as u32,
        (id >> 80) as u16,
        (id >> 64) as u16,
        (id as u64).to_be_bytes(),
    )
}
const SHELL_WINDOWS: Guid = guid(0x9ba05972_f6a8_11cf_a442_00a0c90a8f39);
const I_SHELL_WINDOWS: Guid = guid(0x85cb6900_4d95_11cf_960c_0080c7f4ee85);
const I_SERVICE_PROVIDER: Guid = guid(0x6d5140c1_7436_11ce_8034_00aa006009fa);
const TOP_LEVEL_BROWSER: Guid = guid(0x4c96be40_915c_11cf_99d3_00aa004ae837);
const I_SHELL_BROWSER: Guid = guid(0x000214e2_0000_0000_c000_000000000046);
const I_FOLDER_VIEW: Guid = guid(0xcde725b0_ccc9_4519_917e_325d72fab4ce);

#[link(name = "ole32")]
extern "system" {
    fn CoCreateInstance(clsid: &Guid, outer: Ptr, ctx: u32, iid: &Guid, out: *mut Ptr) -> Hr;
    fn CoTaskMemFree(p: Ptr);
}

// VARIANT with VT_EMPTY or VT_I4 = 0 (CSIDL_DESKTOP), never containing an owning pointer.
#[repr(C)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

// Only the prefixes we use, in Win32 SDK vtable order. Unused slots are pointer-sized.
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(Ptr, &Guid, *mut Ptr) -> Hr,
    _add_ref: usize,
    release: unsafe extern "system" fn(Ptr) -> u32,
}
#[repr(C)]
struct ShellWindows {
    _before_find: [usize; 15],
    find_window_sw: unsafe extern "system" fn(
        Ptr,
        *mut Variant,
        *mut Variant,
        i32,
        *mut i32,
        i32,
        *mut Ptr,
    ) -> Hr,
}
#[repr(C)]
struct ServiceProvider {
    _unknown: [usize; 3],
    query_service: unsafe extern "system" fn(Ptr, &Guid, &Guid, *mut Ptr) -> Hr,
}
#[repr(C)]
struct ShellBrowser {
    _before_view: [usize; 15],
    active_view: unsafe extern "system" fn(Ptr, *mut Ptr) -> Hr,
}
#[repr(C)]
struct FolderView {
    _before_item: [usize; 6],
    item: unsafe extern "system" fn(Ptr, i32, *mut Ptr) -> Hr,
    count: unsafe extern "system" fn(Ptr, u32, *mut i32) -> Hr,
    _before_position: [usize; 3],
    position: unsafe extern "system" fn(Ptr, Ptr, *mut Point) -> Hr,
    spacing: unsafe extern "system" fn(Ptr, *mut Point) -> Hr,
}

struct Com(Ptr);
impl Com {
    fn from_out(f: impl FnOnce(*mut Ptr) -> Hr) -> Option<Self> {
        let mut p = null_mut();
        let hr = f(&mut p);
        if p.is_null() || hr < 0 {
            None
        } else {
            Some(Self(p))
        }
    }
    unsafe fn vtable<T>(&self) -> &T {
        unsafe { &**self.0.cast::<*const T>() }
    }
    fn query(&self, iid: &Guid) -> Option<Self> {
        Self::from_out(|out| unsafe { (self.vtable::<Unknown>().query)(self.0, iid, out) })
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            (self.vtable::<Unknown>().release)(self.0);
        }
    }
}

/// Returns cell width, cell height and the icon origins in folder view coordinates.
/// A partial read is unsafe for hit-testing, so discard the entire sample on failure.
pub type IconOrigins = (i32, i32, Vec<(i32, i32)>);
pub fn read() -> Option<IconOrigins> {
    const CLSCTX_LOCAL_SERVER: u32 = 4;
    const SWC_DESKTOP: i32 = 8;
    const SWFO_NEEDDISPATCH: i32 = 1;
    const SVGIO_ALLVIEW: u32 = 2;
    unsafe {
        let windows = Com::from_out(|out| {
            CoCreateInstance(
                &SHELL_WINDOWS,
                null_mut(),
                CLSCTX_LOCAL_SERVER,
                &I_SHELL_WINDOWS,
                out,
            )
        })?;
        let mut loc = Variant {
            vt: 3,
            reserved: [0; 3],
            data: [0; 2],
        };
        let mut root = Variant {
            vt: 0,
            reserved: [0; 3],
            data: [0; 2],
        };
        let mut hwnd = 0;
        let desktop = Com::from_out(|out| {
            (windows.vtable::<ShellWindows>().find_window_sw)(
                windows.0,
                &mut loc,
                &mut root,
                SWC_DESKTOP,
                &mut hwnd,
                SWFO_NEEDDISPATCH,
                out,
            )
        })?;
        let provider = desktop.query(&I_SERVICE_PROVIDER)?;
        let browser = Com::from_out(|out| {
            (provider.vtable::<ServiceProvider>().query_service)(
                provider.0,
                &TOP_LEVEL_BROWSER,
                &I_SHELL_BROWSER,
                out,
            )
        })?;
        let view =
            Com::from_out(|out| (browser.vtable::<ShellBrowser>().active_view)(browser.0, out))?;
        let folder = view.query(&I_FOLDER_VIEW)?;
        let api = folder.vtable::<FolderView>();
        let mut cell = Point::default();
        let mut count = 0;
        if (api.spacing)(folder.0, &mut cell) != 0
            || cell.x <= 0
            || cell.y <= 0
            || (api.count)(folder.0, SVGIO_ALLVIEW, &mut count) != 0
            || !(0..=65536).contains(&count)
        {
            return None;
        }

        let mut positions = Vec::with_capacity(count as usize);
        for i in 0..count {
            let mut pidl = null_mut();
            let mut pt = Point::default();
            if (api.item)(folder.0, i, &mut pidl) != 0 || pidl.is_null() {
                return None;
            }
            let hr = (api.position)(folder.0, pidl, &mut pt);
            CoTaskMemFree(pidl);
            if hr != 0 {
                return None;
            }
            positions.push((pt.x, pt.y));
        }
        let mut after = 0;
        if (api.count)(folder.0, SVGIO_ALLVIEW, &mut after) != 0 || after != count {
            return None;
        }
        Some((cell.x, cell.y, positions))
    }
}
