use crate::{board::*, surface::Surface};
const INK: u32 = 0x102b42;
const BLUE: u32 = 0x12569c;
fn outline(s: &mut Surface, R(x, y, w, h): R, c: u32) {
    for (a, b, dx, dy) in [
        (x, y, w, 1),
        (x, y, 1, h),
        (x, y + h, w, 1),
        (x + w, y, 1, h),
    ] {
        s.rect(a, b, dx, dy, 0, c, 200)
    }
}
#[allow(clippy::too_many_arguments)]
fn label(
    s: &mut Surface,
    t: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px: i32,
    bold: bool,
    color: u32,
    edit: Option<(usize, bool)>,
    hint: &str,
) {
    let mut size = px;
    while size > 14 && s.measure(t, size, bold) > w - 5 {
        size -= 1
    }
    if let Some((at, all)) = edit {
        s.rect(x - 4, y, w + 8, h, 5, 0xffffff, 170);
        s.rect(x - 3, y + h - 1, w + 6, 2, 1, BLUE, 240);
        if all {
            s.rect(x, y + 2, w, h - 4, 2, 0x95cefb, 217)
        }
        let pos = at.min(t.len());
        let mut start = 0;
        while start < pos && s.measure(&t[start..pos], size, bold) > w - 7 {
            start += t[start..].chars().next().unwrap().len_utf8()
        }
        let cursor = s.measure(&t[start..pos], size, bold);
        if t.is_empty() {
            s.text(hint, x + 5, y, w - 8, h, px.min(19), false, 0x435e74, false)
        } else {
            s.text(&t[start..], x, y, w, h, size, bold, color, false)
        }
        if !all {
            s.rect(x + cursor, y + 4, 2, h - 8, 0, BLUE, 255)
        }
    } else {
        s.text(t, x, y, w, h, size, bold, color, false)
    }
}
fn ink(s: &mut Surface, path: &[Pt], width: i32, color: u32, wallpaper: bool, selected: bool) {
    if selected {
        s.line(path, width as f32 + 7., 0x158bfa);
    }
    if wallpaper || selected {
        s.line(path, width as f32 + 2., 0xeaf6ff);
    }
    s.line(path, width as f32, color);
}
pub fn render(s: &mut Surface, u: &Ui) {
    let loaded = s.begin(u.b.windows_wallpaper);
    let windows = loaded && u.b.windows_wallpaper;
    for lists in [false, true] {
        for (i, obj) in u.b.items.iter().enumerate() {
            if matches!(obj.k, Kind::List { .. }) != lists {
                continue;
            }
            let r = obj.area();
            let R(x, y, w, h) = r;
            let sel = u.selected.items.contains(&i);
            let editing = |k: Field| {
                u.edit
                    .as_ref()
                    .filter(|e| e.i == i && e.key == k)
                    .map(|e| (e.at, e.select_all))
            };
            match &obj.k {
                Kind::Photo { id, .. } => {
                    s.rect(x - 5, y - 4, w + 10, h + 14, 4, 0x253f5b, 28);
                    s.rect(x - 4, y - 5, w + 8, h + 10, 4, 0xfffffc, 255);
                    if let Some(img) = u.cache.get(id) {
                        s.photo(img, x, y, w, h)
                    } else {
                        s.text("Gambar tidak tersedia", x, y, w, h, 16, false, INK, true)
                    }
                    if u.selected.only(i) {
                        s.rect(x + w - 11, y + h - 11, 17, 17, 3, BLUE, 255)
                    }
                }
                Kind::Note(t) => {
                    let mut offset = 0;
                    for (j, line) in t.split('\n').enumerate() {
                        let edit = editing(Field::Text).and_then(|(p, all)| {
                            if p >= offset && p <= offset + line.len() {
                                Some((p - offset, all))
                            } else if all {
                                Some((0, true))
                            } else {
                                None
                            }
                        });
                        let light = windows && edit.is_none();
                        if light {
                            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (-1, 1), (1, 1), (0, 2)] {
                                label(
                                    s,
                                    line,
                                    x + 9 + dx,
                                    y + 7 + j as i32 * 34 + dy,
                                    w - 18,
                                    33,
                                    24,
                                    true,
                                    INK,
                                    None,
                                    "",
                                );
                            }
                        }
                        label(
                            s,
                            line,
                            x + 9,
                            y + 7 + j as i32 * 34,
                            w - 18,
                            33,
                            24,
                            true,
                            if light { 0xffffff } else { INK },
                            edit,
                            "Tulis di sini…",
                        );
                        offset += line.len() + 1;
                    }
                }
                Kind::Ink {
                    pts, width, color, ..
                } => {
                    let path: Vec<_> = pts.iter().map(|(a, b)| (x + a, y + b)).collect();
                    ink(s, &path, *width, *color, windows, sel)
                }
                Kind::List { title, rows } => {
                    s.glass(x, y, w, h);
                    label(
                        s,
                        title,
                        x + 22,
                        y + 13,
                        w - 135,
                        36,
                        24,
                        true,
                        INK,
                        editing(Field::Title),
                        "Judul daftar",
                    );
                    let count = rows.iter().filter(|t| t.done).count();
                    if !rows.is_empty() {
                        s.text(
                            &format!("{count} / {}", rows.len()),
                            x + w - 103,
                            y + 16,
                            58,
                            31,
                            15,
                            false,
                            0x38566f,
                            true,
                        )
                    }
                    for v in 0..3 {
                        for z in 0..2 {
                            s.rect(x + w - 31 + z * 7, y + 24 + v * 7, 3, 3, 2, 0x375266, 165)
                        }
                    }
                    for (j, task) in rows.iter().enumerate() {
                        let top = y + TOP + j as i32 * ROW;
                        let cx = x + 22;
                        let cy = top + 12;
                        if task.done {
                            s.rect(cx, cy, 20, 20, 5, 0x1568aa, 255);
                            s.line(
                                &[(cx + 5, cy + 10), (cx + 9, cy + 14), (cx + 16, cy + 6)],
                                2.4,
                                0xffffff,
                            )
                        } else {
                            s.rect(cx, cy, 20, 20, 5, 0x587997, 230);
                            s.rect(cx + 1, cy + 1, 18, 18, 4, 0xeef8fe, 255)
                        }
                        let fmt = editing(Field::Row(j));
                        let c = if task.done { 0x415c70 } else { INK };
                        label(
                            s,
                            &task.label,
                            x + 56,
                            top + 4,
                            w - 78,
                            35,
                            18,
                            false,
                            c,
                            fmt,
                            "Tulis tugas…",
                        );
                        if task.done && fmt.is_none() {
                            let len = s.measure(&task.label, 18, false).min(w - 78);
                            s.rect(x + 56, top + 22, len, 1, 0, c, 230)
                        }
                        s.rect(x + 21, top + ROW - 1, w - 42, 1, 0, 0x193f62, 44);
                    }
                    let yb = y + h - 54;
                    if rows.is_empty() {
                        s.rect(x + 20, yb - 1, w - 40, 1, 0, 0x254665, 39)
                    }
                    s.rect(x + 23, yb + 23, 14, 2, 0, BLUE, 255);
                    s.rect(x + 29, yb + 17, 2, 14, 0, BLUE, 255);
                    s.text(
                        "Tambah tugas",
                        x + 47,
                        yb + 4,
                        145,
                        39,
                        17,
                        true,
                        BLUE,
                        false,
                    );
                }
            }
            if sel && u.edit.is_none() && !matches!(obj.k, Kind::Ink { .. }) {
                outline(s, r.inset(-5), 0xeaf6ff);
                outline(s, r.inset(-4), 0x167ad9)
            }
        }
        if !lists && !u.trail.is_empty() {
            ink(s, &u.trail, u.b.width, COLORS[u.b.color], windows, false);
        }
    }
    for (i, &r) in u.tools.iter().enumerate() {
        let R(x, y, w, h) = r;
        if w < 20 {
            continue;
        }
        let active = (i == 0 && u.choosing) || (i == 2 && u.brush) || (i == 1 && u.editing());
        if u.selected.tools.contains(&i) {
            s.rect(x, y, w, h, 3, 0x228ffb, 135);
            outline(s, r, 0xb8e0ff);
            outline(s, r.inset(1), 0x0768c6);
        } else if active {
            s.rect(x, y, w, h, 3, 0x72b9ff, 102);
            outline(s, r, 0x4185b6);
            s.rect(x + w / 2 - 11, y + h - 5, 22, 3, 2, 0x0072d9, 255)
        }
        let size = (w - 8).min(48);
        s.icon(i, x + (w - size) / 2, y, size);
        if windows {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (0, 2)] {
                s.text(
                    LABELS[i],
                    x + dx,
                    y + size + 1 + dy,
                    w,
                    22,
                    13,
                    false,
                    0x14223a,
                    true,
                );
            }
            s.text(LABELS[i], x, y + size + 1, w, 22, 13, false, 0xffffff, true);
        } else {
            s.text(LABELS[i], x, y + size + 2, w, 22, 13, false, 0xffffff, true);
            s.text(LABELS[i], x, y + size + 1, w, 22, 13, false, 0x0e2236, true);
        }
    }
    if u.brush {
        let R(x, y, w, h) = u.palette();
        let cy = y + h / 2;
        s.rect(x, y, w, h, h / 2, 0xffffff, 66);
        s.rect(x + 4 * SWATCH, cy - 8, 1, 16, 0, INK, 90);
        for j in 0..6 {
            let cx = x + SWATCH / 2 + j * SWATCH;
            let active = (j < 4 && j as usize == u.b.color)
                || (j == 4 && u.b.width == 3)
                || (j == 5 && u.b.width == 9);
            if active {
                s.rect(cx - 12, cy - 12, 24, 24, 12, INK, 207);
                s.rect(cx - 10, cy - 10, 20, 20, 10, 0xffffff, 255);
            }
            let (d, c) = if j < 4 {
                (16, COLORS[j as usize])
            } else {
                (if j == 4 { 6 } else { 12 }, INK)
            };
            let r = d / 2;
            if !active {
                s.rect(cx - r - 1, cy - r - 1, d + 2, d + 2, r + 1, 0xffffff, 210);
            }
            s.rect(cx - r, cy - r, d, d, r, c, 255);
        }
    }
    if let Some(r @ R(x, y, w, h)) = u.band {
        s.rect(x, y, w, h, 0, 0x1685fc, 40);
        outline(s, r, 0x0679eb);
    }
    let count = u.selected.count();
    let hint = if !loaded {
        Some("Latar Windows belum tersedia. Klik Latar untuk beralih.".to_string())
    } else if u.choosing && !u.dragging() {
        Some(if count == 0 {
            "Seret dari area kosong  ·  Shift + seret khusus coretan  ·  Esc selesai".into()
        } else if u.selected.items.is_empty() {
            format!("{count} ikon dipilih  ·  Seret untuk memindahkan  ·  Esc selesai")
        } else {
            format!(
                "{count} dipilih  ·  Seret untuk memindahkan  ·  Delete hapus isi  ·  Esc selesai"
            )
        })
    } else {
        None
    };
    if let Some(txt) = u
        .failure
        .as_ref()
        .or_else(|| u.notice.as_ref().map(|(s, _)| s))
        .or(hint.as_ref())
    {
        let R(x, y, w, h) = u.work;
        let len = (s.measure(txt, 16, false) + 50).min(w - 20);
        let left = x + (w - len) / 2;
        let top = if u.brush {
            u.palette().1 - 54
        } else {
            y + h - 73
        };
        s.rect(left, top, len, 46, 12, INK, 240);
        s.text(txt, left + 10, top, len - 20, 46, 16, false, 0xffffff, true)
    }
}
