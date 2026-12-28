//! CPU back buffer. Opaque BGRA DIB, B/R swapped when calling tiny-skia.
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use tiny_skia::{
    FillRule, FilterQuality, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint,
    Stroke, Transform,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{RECT, SIZE},
        Graphics::Gdi::*,
    },
};

pub struct Surface {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    base_font: HFONT,
    bits: *mut u8,
    fonts: HashMap<(i32, bool), HFONT>,
    bg: Vec<u8>,
    windows_bg: Option<Vec<u8>>,
    icons: Vec<Pixmap>,
}
fn pixmap(img: &image::RgbaImage) -> Pixmap {
    let mut p = Pixmap::new(img.width(), img.height()).unwrap();
    for (a, b) in img
        .as_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(p.data_mut().as_chunks_mut::<4>().0.iter_mut())
    {
        for j in 0..3 {
            b[j] = (a[2 - j] as u16 * a[3] as u16 / 255) as u8
        }
        b[3] = a[3]
    }
    p
}
fn paint(rgb: u32, alpha: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8, alpha);
    p
}
fn rounded(x: i32, y: i32, w: i32, h: i32, r: i32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2).min(h / 2) as f32;
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let mut a = PathBuilder::new();
    a.move_to(x + r, y);
    a.line_to(x + w - r, y);
    a.quad_to(x + w, y, x + w, y + r);
    a.line_to(x + w, y + h - r);
    a.quad_to(x + w, y + h, x + w - r, y + h);
    a.line_to(x + r, y + h);
    a.quad_to(x, y + h, x, y + h - r);
    a.line_to(x, y + r);
    a.quad_to(x, y, x + r, y);
    a.close();
    a.finish()
}
impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Self, String> {
        if !(320..=8192).contains(&w) || !(240..=8192).contains(&h) || w * h > 34000000 {
            return Err("Resolusi di luar batas Papan.".into());
        }
        let src = image::load_from_memory(include_bytes!("../assets/background.png"))
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let mut bg = if (w, h) == (1920, 1080) {
            src
        } else {
            image::imageops::resize(&src, w as _, h as _, image::imageops::FilterType::Triangle)
        }
        .into_raw();
        for a in bg.as_chunks_mut::<4>().0.iter_mut() {
            a.swap(0, 2);
            a[3] = 255
        }
        macro_rules! icon {
            ($name:literal) => {
                pixmap(
                    &image::load_from_memory(include_bytes!(concat!("../assets/", $name, ".png")))
                        .unwrap()
                        .to_rgba8(),
                )
            };
        }
        let icons = vec![icon!("pick"), icon!("type"), icon!("brush")];
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            let bi = &mut info.bmiHeader;
            bi.biSize = size_of::<BITMAPINFOHEADER>() as _;
            bi.biWidth = w;
            bi.biHeight = -h;
            bi.biPlanes = 1;
            bi.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dc.is_null() || bmp.is_null() {
                DeleteDC(dc);
                DeleteObject(bmp);
                return Err("Gagal membuat buffer layar.".into());
            }
            let old = SelectObject(dc, bmp);
            let base_font = GetCurrentObject(dc, OBJ_FONT as _);
            SetBkMode(dc, TRANSPARENT as _);
            Ok(Self {
                w,
                h,
                dc,
                bmp,
                old,
                bits: bits.cast(),
                base_font,
                fonts: HashMap::new(),
                bg,
                windows_bg: None,
                icons,
            })
        }
    }
    fn canvas(&mut self) -> PixmapMut<'_> {
        unsafe {
            GdiFlush();
            PixmapMut::from_bytes(
                std::slice::from_raw_parts_mut(self.bits, self.bg.len()),
                self.w as _,
                self.h as _,
            )
            .unwrap()
        }
    }
    pub fn invalidate_wallpaper(&mut self) {
        self.windows_bg = None;
    }
    // Ask Windows for the wallpaper only. Never capture the screen or other windows.
    pub fn begin(&mut self, windows: bool) -> bool {
        unsafe {
            GdiFlush();
            if !windows {
                self.invalidate_wallpaper();
            } else if self.windows_bg.is_none() && PaintDesktop(self.dc) != 0 {
                GdiFlush();
                let data = std::slice::from_raw_parts_mut(self.bits, self.bg.len());
                for p in data.as_chunks_mut::<4>().0.iter_mut() {
                    p[3] = 255;
                }
                self.windows_bg = Some(data.to_vec());
                return true;
            }
            let src = self.windows_bg.as_ref().unwrap_or(&self.bg);
            std::ptr::copy_nonoverlapping(src.as_ptr(), self.bits, src.len());
            !windows || self.windows_bg.is_some()
        }
    }
    pub fn restore_wallpaper(&mut self, dc: HDC) {
        self.invalidate_wallpaper();
        if self.begin(true) {
            self.blit(dc);
        } else {
            unsafe {
                PaintDesktop(dc);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, a: u8) {
        if w <= 0 || h <= 0 {
            return;
        }
        if r == 0 {
            if let Some(t) = tiny_skia::Rect::from_xywh(x as _, y as _, w as _, h as _) {
                self.canvas()
                    .fill_rect(t, &paint(c, a), Transform::identity(), None)
            }
        } else if let Some(p) = rounded(x, y, w, h, r) {
            self.canvas().fill_path(
                &p,
                &paint(c, a),
                FillRule::Winding,
                Transform::identity(),
                None,
            )
        }
    }
    pub fn line(&mut self, pts: &[(i32, i32)], width: f32, c: u32) {
        let Some(&(x, y)) = pts.first() else { return };
        let mut b = PathBuilder::new();
        b.move_to(x as _, y as _);
        if pts.len() == 1 {
            b.line_to(x as f32 + 0.1, y as _)
        }
        for &(x, y) in &pts[1..] {
            b.line_to(x as _, y as _)
        }
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        if let Some(p) = b.finish() {
            self.canvas()
                .stroke_path(&p, &paint(c, 255), &stroke, Transform::identity(), None)
        }
    }
    fn font(&mut self, size: i32, bold: bool) {
        unsafe {
            let f = *self.fonts.entry((size, bold)).or_insert_with(|| {
                CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    if bold { 600 } else { 400 },
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as _,
                    0,
                    0,
                    CLEARTYPE_QUALITY as _,
                    0,
                    w!("Segoe UI"),
                )
            });
            SelectObject(self.dc, f);
        }
    }
    pub fn measure(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        self.font(size, bold);
        let u: Vec<_> = s.encode_utf16().collect();
        unsafe {
            let mut dim: SIZE = zeroed();
            GetTextExtentPoint32W(self.dc, u.as_ptr(), u.len() as _, &mut dim);
            dim.cx
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        size: i32,
        bold: bool,
        c: u32,
        center: bool,
    ) {
        if s.is_empty() {
            return;
        }
        self.font(size, bold);
        let u: Vec<_> = s.encode_utf16().collect();
        let mut r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            SetTextColor(self.dc, ((c & 255) << 16) | (c & 0xff00) | (c >> 16));
            DrawTextW(
                self.dc,
                u.as_ptr(),
                u.len() as _,
                &mut r,
                DT_NOPREFIX
                    | DT_SINGLELINE
                    | DT_END_ELLIPSIS
                    | DT_VCENTER
                    | if center { DT_CENTER } else { 0 },
            );
        }
    }
    pub fn icon(&mut self, i: usize, x: i32, y: i32, size: i32) {
        let p = &self.icons[i];
        let t = Transform::from_scale(
            size as f32 / p.width() as f32,
            size as f32 / p.height() as f32,
        )
        .post_translate(x as _, y as _);
        unsafe {
            GdiFlush();
            let mut canvas = PixmapMut::from_bytes(
                std::slice::from_raw_parts_mut(self.bits, self.bg.len()),
                self.w as _,
                self.h as _,
            )
            .unwrap();
            canvas.draw_pixmap(
                0,
                0,
                p.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..Default::default()
                },
                t,
                None,
            );
        }
    }
    pub fn photo(&mut self, img: &Pixmap, x: i32, y: i32, w: i32, h: i32) {
        let t = Transform::from_scale(
            w as f32 / img.width() as f32,
            h as f32 / img.height() as f32,
        )
        .post_translate(x as _, y as _);
        self.canvas().draw_pixmap(
            0,
            0,
            img.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            t,
            None,
        )
    }
    pub fn prepare(img: &image::RgbaImage) -> Pixmap {
        pixmap(img)
    }
    pub fn glass(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // Downsample the canvas behind this card only and apply three separable box filters.
        let (sw, sh) = (self.w, self.h);
        let (gw, gh) = ((w / 5 + 14) as usize, (h / 5 + 14) as usize);
        let mut small = Pixmap::new(gw as _, gh as _).unwrap();
        let mut tmp = vec![0u8; gw * gh * 4];
        let dst = small.data_mut();
        let mut canvas = self.canvas();
        let src = canvas.data_mut();
        for j in 0..gh {
            for i in 0..gw {
                let px = (x - 30 + i as i32 * 5).clamp(0, sw - 1);
                let py = (y - 30 + j as i32 * 5).clamp(0, sh - 1);
                let k = ((py * sw + px) * 4) as usize;
                let m = (j * gw + i) * 4;
                dst[m..m + 3].copy_from_slice(&src[k..k + 3]);
                dst[m + 3] = 255
            }
        }
        for _ in 0..3 {
            for j in 0..gh {
                for i in 2..gw - 2 {
                    for c in 0..4 {
                        let k = (j * gw + i) * 4 + c;
                        tmp[k] = ((dst[k - 8] as u16
                            + dst[k - 4] as u16
                            + dst[k] as u16
                            + dst[k + 4] as u16
                            + dst[k + 8] as u16)
                            / 5) as u8;
                    }
                }
            }
            for j in 2..gh - 2 {
                for i in 2..gw - 2 {
                    for c in 0..4 {
                        let k = (j * gw + i) * 4 + c;
                        let n = gw * 4;
                        dst[k] = ((tmp[k - 2 * n] as u16
                            + tmp[k - n] as u16
                            + tmp[k] as u16
                            + tmp[k + n] as u16
                            + tmp[k + 2 * n] as u16)
                            / 5) as u8;
                    }
                }
            }
        }
        for d in (1..=6).rev() {
            self.rect(x - d, y - d + 4, w + 2 * d, h + 2 * d, 20 + d, 0x12365a, 4)
        }
        if let Some(p) = rounded(x, y, w, h, 18) {
            let pat = Paint {
                shader: tiny_skia::Pattern::new(
                    small.as_ref(),
                    tiny_skia::SpreadMode::Pad,
                    FilterQuality::Bilinear,
                    1.,
                    Transform::from_scale(5., 5.).post_translate((x - 30) as _, (y - 30) as _),
                ),
                ..Default::default()
            };
            self.canvas()
                .fill_path(&p, &pat, FillRule::Winding, Transform::identity(), None);
            self.rect(x, y, w, h, 18, 0xffffff, 160);
            self.canvas().stroke_path(
                &p,
                &paint(0xffffff, 192),
                &Stroke {
                    width: 1.2,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            )
        }
    }
    pub fn blit(&self, dc: HDC) {
        unsafe {
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        }
    }
    pub fn blit_rect(&self, dc: HDC, r: RECT) {
        let x = r.left.clamp(0, self.w);
        let y = r.top.clamp(0, self.h);
        let w = (r.right - r.left).clamp(0, self.w - x);
        let h = (r.bottom - r.top).clamp(0, self.h - y);
        if w > 0 && h > 0 {
            unsafe {
                BitBlt(dc, x, y, w, h, self.dc, x, y, SRCCOPY);
            }
        }
    }
    pub fn dump(&mut self, path: &std::path::Path) {
        let mut data = self.canvas().data_mut().to_vec();
        for px in data.as_chunks_mut::<4>().0.iter_mut() {
            px.swap(0, 2);
            px[3] = 255
        }
        image::save_buffer(
            path,
            &data,
            self.w as _,
            self.h as _,
            image::ColorType::Rgba8,
        )
        .unwrap()
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.base_font);
            SelectObject(self.dc, self.old);
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
