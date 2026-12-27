use crate::{import, storage::Store, surface::Surface};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};
use tiny_skia::Pixmap;
mod selection;
pub use selection::Selection;

pub type Pt = (i32, i32);
pub type Cells = (i32, i32, Vec<Pt>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct R(pub i32, pub i32, pub i32, pub i32);
impl R {
    pub fn has(&self, (a, b): Pt) -> bool {
        let Self(x, y, w, h) = *self;
        a >= x && a < x + w && b >= y && b < y + h
    }
    pub fn overlaps(&self, Self(a, b, c, d): Self) -> bool {
        let Self(x, y, w, h) = *self;
        x < a + c && x + w > a && y < b + d && y + h > b
    }
    pub fn inset(self, t: i32) -> Self {
        let Self(x, y, w, h) = self;
        Self(x + t, y + t, w - 2 * t, h - 2 * t)
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Task {
    pub label: String,
    pub done: bool,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Kind {
    Note(String),
    List {
        title: String,
        rows: Vec<Task>,
    },
    Photo {
        id: i64,
        w: i32,
        h: i32,
    },
    Ink {
        pts: Vec<Pt>,
        width: i32,
        color: u32,
        w: i32,
        h: i32,
    },
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Item {
    pub x: i32,
    pub y: i32,
    pub k: Kind,
}
pub const SWATCH: i32 = 30;
pub const CARD: i32 = 380;
pub const ROW: i32 = 43;
pub const TOP: i32 = 60;
pub const COLORS: [u32; 4] = [0x1757b6, 0x173447, 0x007554, 0xb73e31];
pub const LABELS: [&str; 3] = ["Pilih", "Teks", "Kuas"];
pub const N_TOOLS: usize = LABELS.len();
// Existing boards keep all their stored slots, including the six menu commands.
const SAVED_SLOTS: usize = 9;
impl Item {
    pub fn area(&self) -> R {
        let (w, h) = match &self.k {
            Kind::List { rows, .. } => (CARD, TOP + rows.len() as i32 * ROW + 56),
            Kind::Note(t) => {
                let longest = t
                    .split('\n')
                    .map(|s| s.chars().count() as i32)
                    .max()
                    .unwrap_or(0);
                (
                    (longest * 16 + 24).clamp(150, 730),
                    t.split('\n').count() as i32 * 34 + 16,
                )
            }
            Kind::Photo { w, h, .. } | Kind::Ink { w, h, .. } => (*w, *h),
        };
        R(self.x, self.y, w, h)
    }
    fn clamp(&mut self, R(x, y, w, h): R) {
        let R(_, _, iw, ih) = self.area();
        self.x = self.x.clamp(x + 4, (x + w - iw - 4).max(x + 4));
        self.y = self.y.clamp(y + 4, (y + h - ih - 4).max(y + 4))
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Board {
    pub items: Vec<Item>,
    #[serde(deserialize_with = "read_layout")]
    pub layout: [Option<Pt>; SAVED_SLOTS],
    #[serde(default)]
    pub windows_wallpaper: bool,
    pub color: usize,
    pub width: i32,
}
// The original layout stored eight slots. Preserve their exact order on upgrade.
fn read_layout<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<[Option<Pt>; SAVED_SLOTS], D::Error> {
    let saved = Vec::<Option<Pt>>::deserialize(d)?;
    if !(8..=SAVED_SLOTS).contains(&saved.len()) {
        return Err(serde::de::Error::custom("versi tata letak tidak dikenal"));
    }
    let mut layout = [None; SAVED_SLOTS];
    layout[..saved.len()].copy_from_slice(&saved);
    Ok(layout)
}
impl Board {
    fn new(R(x, y, w, h): R) -> Self {
        Self {
            items: vec![Item {
                x: x + (w * 21 / 100).max(245),
                y: y + h / 5,
                k: Kind::List {
                    title: "Hari ini".into(),
                    rows: vec![],
                },
            }],
            layout: [None; SAVED_SLOTS],
            windows_wallpaper: false,
            color: 0,
            width: 5,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Text,
    Title,
    Row(usize),
}
pub struct Edit {
    pub i: usize,
    pub key: Field,
    pub at: usize,
    pub select_all: bool,
    orig: Board,
}
#[derive(Clone, Copy, Debug)]
enum Hit {
    Tool(usize),
    Object(usize),
    Size(usize),
    Palette(usize),
    Canvas,
}
struct Gesture {
    hit: Hit,
    from: Pt,
    prev: Board,
    moved: bool,
    double: bool,
    tools: [R; N_TOOLS],
    before: Selection,
    ctrl: bool,
    ink_only: bool,
}
pub struct Ui {
    pub b: Board,
    pub work: R,
    pub icons: Cells,
    pub tools: [R; N_TOOLS],
    pub blocked: Vec<R>,
    pub selected: Selection,
    pub choosing: bool,
    pub band: Option<R>,
    pub edit: Option<Edit>,
    pub brush: bool,
    pub trail: Vec<Pt>,
    pub cache: HashMap<i64, Pixmap>,
    pub notice: Option<(String, Instant)>,
    pub failure: Option<String>,
    db: Store,
    undo: Vec<Board>,
    redo: Vec<Board>,
    drag: Option<Gesture>,
    dirty: Option<Instant>,
    last: Instant,
}
pub fn icon_cells((sx, sy, points): &Cells) -> Vec<R> {
    let mut out = vec![];
    let margin = (*sx - 48).max(0) / 2;
    for &(a, b) in points {
        out.push(R(a - margin, b - 2, *sx, *sy))
    }
    out
}
fn near(p: Pt, q: Pt) -> i64 {
    let dx = (p.0 - q.0) as i64;
    let dy = (p.1 - q.1) as i64;
    dx * dx + dy * dy
}
fn point_hits(p: Pt, a: Pt, b: Pt, t: i32) -> bool {
    let (u, v) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let f =
        (((p.0 - a.0) as f32 * u + (p.1 - a.1) as f32 * v) / (u * u + v * v).max(1.)).clamp(0., 1.);
    near(
        p,
        (a.0 + (u * f).round() as i32, a.1 + (v * f).round() as i32),
    ) <= (t * t) as _
}
impl Ui {
    pub fn open(path: &Path, work: R, icons: Cells) -> Result<Self, String> {
        let db = Store::open(path)?;
        let mut b: Board = match db.load()? {
            Some(j) => {
                serde_json::from_str(&j).map_err(|e| format!("Data tidak dapat dimuat. {e}"))?
            }
            None => Board::new(work),
        };
        let mut cache = HashMap::new();
        for a in &mut b.items {
            a.clamp(work);
            if let Kind::Photo { id, .. } = a.k {
                if let Ok(im) = db.image(id).and_then(|bytes| import::decode(&bytes)) {
                    cache.insert(id, Surface::prepare(&im));
                }
            }
        }
        let mut s = Self {
            b,
            work,
            icons,
            tools: [R(0, 0, 0, 0); N_TOOLS],
            blocked: vec![],
            selected: Selection::default(),
            choosing: false,
            band: None,
            edit: None,
            brush: false,
            trail: vec![],
            cache,
            notice: None,
            failure: None,
            db,
            undo: vec![],
            redo: vec![],
            drag: None,
            dirty: None,
            last: Instant::now(),
        };
        s.arrange();
        Ok(s)
    }
    pub fn arrange(&mut self) {
        let (dx, dy, _) = &self.icons;
        let (dx, dy) = ((*dx).clamp(56, 260), (*dy).clamp(72, 290));
        self.blocked = icon_cells(&self.icons);
        let R(l, t, w, h) = self.work;
        let mut free = vec![];
        for col in 0..(w / dx) {
            for row in 0..(h / dy) {
                let r = R(l + col * dx + 2, t + row * dy + 2, dx - 4, dy.min(81) - 2);
                if !self.blocked.iter().any(|b| r.overlaps(*b)) {
                    free.push(r)
                }
            }
        }
        // Keep the tools together in the first available column.
        if let Some(column) = free
            .iter()
            .find(|r| {
                r.1 == t + 2
                    && (0..N_TOOLS as i32).all(|row| {
                        free.iter()
                            .any(|cell| cell.0 == r.0 && cell.1 == r.1 + row * dy)
                    })
            })
            .map(|t| t.0)
        {
            free.sort_by_key(|t| t.0 != column);
        }
        let mut ids: [usize; N_TOOLS] = std::array::from_fn(|i| i);
        ids.sort_by_key(|i| self.b.layout[*i].is_none());
        for i in ids {
            let idx = if let Some(p) = self.b.layout[i] {
                free.iter()
                    .enumerate()
                    .min_by_key(|(_, r)| near((r.0, r.1), p))
                    .map(|(j, _)| j)
                    .unwrap_or(0)
            } else {
                0
            };
            self.tools[i] = if free.is_empty() {
                R(0, 0, 0, 0)
            } else {
                free.remove(idx)
            }
        }
    }
    pub fn toast(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), Instant::now()))
    }
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn commit(&mut self) -> bool {
        let result = serde_json::to_string(&self.b)
            .map_err(|e| e.to_string())
            .and_then(|j| self.db.save(&j));
        self.last = Instant::now();
        match result {
            Ok(()) => {
                self.dirty = None;
                self.failure = None;
                true
            }
            Err(e) => {
                self.failure = Some(format!("Belum tersimpan. {e}"));
                self.dirty = Some(Instant::now());
                false
            }
        }
    }
    pub fn tick(&mut self) -> bool {
        let mut draw = false;
        if self
            .notice
            .as_ref()
            .is_some_and(|t| t.1.elapsed().as_secs() >= 3)
        {
            self.notice = None;
            draw = true
        }
        if self.dirty.is_some_and(|t| {
            t.elapsed() >= Duration::from_millis(300) || self.last.elapsed().as_secs() >= 2
        }) && self.drag.is_none()
            && (self.failure.is_none() || self.last.elapsed().as_secs() >= 5)
        {
            let err = self.failure.is_some();
            if !self.commit() || err {
                draw = true
            }
        }
        draw
    }
    fn record(&mut self, prev: Board) {
        if self.b == prev {
            return;
        }
        self.undo.push(prev);
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.commit();
    }
    pub fn undo(&mut self, redo: bool) {
        self.end_edit(false);
        self.notice = None;
        self.brush = false;
        self.selected.clear();
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(mut old) = src.pop() {
            old.windows_wallpaper = self.b.windows_wallpaper;
            dst.push(std::mem::replace(&mut self.b, old));
            self.arrange();
            self.commit();
        } else {
            self.toast(if redo {
                "Belum ada yang bisa diulangi"
            } else {
                "Belum ada yang bisa diurungkan"
            })
        }
    }
    pub fn reset(&mut self) {
        self.cancel_pointer();
        self.end_edit(false);
        let prev = self.b.clone();
        self.b.layout[..N_TOOLS].fill(None);
        self.stop_modes();
        self.arrange();
        for a in &mut self.b.items {
            a.clamp(self.work);
            if self
                .blocked
                .iter()
                .chain(&self.tools)
                .any(|c| c.has((a.x + 5, a.y + 5)))
            {
                a.x = self.work.0 + self.work.2 / 3;
                a.clamp(self.work)
            }
        }
        self.record(prev);
        self.toast("Posisi ikon alat dipulihkan")
    }
    pub fn delete(&mut self) {
        if self.edit.is_some() {
            return;
        }
        if !self.selected.items.is_empty() {
            let removed = self.selected.items.len();
            let prev = self.b.clone();
            let mut i = 0;
            self.b.items.retain(|_| {
                let keep = !self.selected.items.contains(&i);
                i += 1;
                keep
            });
            self.selected.clear();
            self.notice = None;
            if removed > 1 {
                self.toast(format!(
                    "{removed} objek dihapus  ·  Ctrl+Z untuk mengembalikan"
                ));
            }
            self.record(prev)
        } else if !self.selected.tools.is_empty() {
            self.toast("Ikon alat bisa dipindah, tetapi tidak bisa dihapus")
        } else {
            self.toast("Pilih objek di papan dahulu")
        }
    }
    pub fn palette(&self) -> R {
        let R(l, t, sw, sh) = self.work;
        let w = 6 * SWATCH;
        let mut r = R(l + (sw - w) / 2, t + sh - 46, w, 34);
        // Stay on the center line. Move just above any overlapping icon.
        loop {
            let Some(y) = self
                .blocked
                .iter()
                .chain(&self.tools)
                .filter(|cell| cell.overlaps(r))
                .map(|cell| cell.1)
                .min()
            else {
                break;
            };
            if y - 40 < t {
                break;
            }
            r.1 = y - 40;
        }
        r
    }
    pub fn areas(&self) -> Vec<R> {
        if self.choosing || self.brush || self.placing() {
            return vec![self.work];
        }
        let mut areas = self.tools.to_vec();
        for (i, a) in self.b.items.iter().enumerate() {
            if let Kind::Ink { pts, width, .. } = &a.k {
                let t = (*width / 2 + 6).max(7);
                let mut last = pts.first().copied().unwrap_or_default();
                for &pt in pts {
                    if near(last, pt) < 25 && pt != *pts.last().unwrap() {
                        continue;
                    }
                    let n = ((pt.0 - last.0).abs().max((pt.1 - last.1).abs()) / t).max(1);
                    for j in 0..=n {
                        areas.push(R(
                            a.x + last.0 + (pt.0 - last.0) * j / n - t,
                            a.y + last.1 + (pt.1 - last.1) * j / n - t,
                            2 * t + 1,
                            2 * t + 1,
                        ))
                    }
                    last = pt;
                }
            } else {
                let mut r = a.area();
                if self.selected.only(i) && matches!(a.k, Kind::Photo { .. }) {
                    r = r.inset(-6)
                }
                areas.push(r)
            }
        }
        areas
    }
    fn hit(&self, p: Pt) -> Hit {
        if self.brush {
            let palette = self.palette();
            if palette.has(p) {
                return Hit::Palette(((p.0 - palette.0) / SWATCH) as _);
            }
        }
        for (i, r) in self.tools.iter().enumerate() {
            if r.has(p) {
                return Hit::Tool(i);
            }
        }
        if !self.brush {
            for list in [true, false] {
                for (i, a) in self.b.items.iter().enumerate().rev() {
                    if matches!(a.k, Kind::List { .. }) != list {
                        continue;
                    }
                    let R(x, y, w, h) = a.area();
                    if matches!(a.k, Kind::Photo { .. })
                        && self.selected.only(i)
                        && R(x + w - 17, y + h - 17, 23, 23).has(p)
                    {
                        return Hit::Size(i);
                    }
                    if let Kind::Ink { pts, width, .. } = &a.k {
                        let q = (p.0 - x, p.1 - y);
                        if pts
                            .windows(2)
                            .any(|v| point_hits(q, v[0], v[1], *width / 2 + 7))
                            || pts.first().is_some_and(|pt| near(*pt, q) < 90)
                        {
                            return Hit::Object(i);
                        }
                    } else if a.area().has(p) {
                        return Hit::Object(i);
                    }
                }
            }
        }
        Hit::Canvas
    }
    fn vacant(&self, w: i32, h: i32) -> Pt {
        let R(x, y, sw, sh) = self.work;
        for row in (y + sh / 5..(y + sh - h - 5)).step_by(56) {
            for col in [0.23, 0.48, 0.70, 0.35, 0.14] {
                let a = (x + (sw as f32 * col) as i32)
                    .min(x + sw - w - 12)
                    .max(x + 6);
                let r = R(a, row, w, h).inset(-8);
                if !self
                    .blocked
                    .iter()
                    .chain(self.tools.iter())
                    .any(|t| r.overlaps(*t))
                    && !self.b.items.iter().any(|o| {
                        let mut b = o.area();
                        if matches!(o.k, Kind::List { .. }) {
                            b.3 = b.3.max(450)
                        }
                        b.overlaps(r)
                    })
                {
                    return (a, row);
                }
            }
        }
        (x + sw / 3, y + sh / 3)
    }
    pub fn add_picture(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        let img = import::decode(&bytes)?;
        let id = self.db.put_image(&bytes)?;
        let scale = (440. / img.width() as f32)
            .min(340. / img.height() as f32)
            .min(1.);
        let w = (scale * img.width() as f32).round().max(8.) as i32;
        let h = (scale * img.height() as f32).round().max(8.) as i32;
        self.cache.insert(id, Surface::prepare(&img));
        let prev = self.b.clone();
        let (x, y) = self.vacant(w, h);
        self.stop_modes();
        self.selected.one(self.b.items.len());
        self.b.items.push(Item {
            x,
            y,
            k: Kind::Photo { id, w, h },
        });
        self.record(prev);
        Ok(())
    }
    pub fn active_text(&self) -> Option<&str> {
        let e = self.edit.as_ref()?;
        match (&self.b.items.get(e.i)?.k, e.key) {
            (Kind::Note(s), _) => Some(s),
            (Kind::List { title, .. }, Field::Title) => Some(title),
            (Kind::List { rows, .. }, Field::Row(j)) => Some(&rows.get(j)?.label),
            _ => None,
        }
    }
    pub fn placing(&self) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|e| e.key == Field::Text && e.orig.items.len() == e.i)
            && self.active_text() == Some("")
    }
    fn start_edit(&mut self, i: usize, key: Field, orig: Board) {
        self.stop_modes();
        self.selected.one(i);
        self.edit = Some(Edit {
            i,
            key,
            at: 0,
            select_all: false,
            orig,
        });
        let n = self.active_text().unwrap_or("").len();
        self.edit.as_mut().unwrap().at = n;
    }
    pub fn end_edit(&mut self, cancel: bool) {
        let Some(e) = self.edit.take() else { return };
        if cancel {
            self.b = e.orig;
            self.selected.clear();
            self.commit();
            return;
        }
        let mut remove = false;
        match &mut self.b.items[e.i].k {
            Kind::Note(t) => remove = t.trim().is_empty(),
            Kind::List { title, rows } => {
                if title.trim().is_empty() {
                    *title = "Tugas".into()
                }
                if let Field::Row(j) = e.key {
                    if rows[j].label.trim().is_empty() {
                        rows.remove(j);
                    }
                }
            }
            _ => {}
        }
        if remove {
            self.b.items.remove(e.i);
            self.selected.clear();
        }
        let same = self.b == e.orig;
        self.record(e.orig);
        if same {
            self.commit();
        }
    }
    pub fn edit_key(&mut self, key: u32) {
        let Some(s) = self.active_text() else { return };
        let e = self.edit.as_ref().unwrap();
        let (p, all) = (e.at, e.select_all);
        let l = s[..p].char_indices().next_back().map_or(0, |a| a.0);
        let r = s[p..].chars().next().map_or(p, |a| p + a.len_utf8());
        let end = s.len();
        let ed = self.edit.as_mut().unwrap();
        if key == 65 {
            ed.select_all = true;
            return;
        }
        if all && (key == 8 || key == 46) {
            self.insert("");
            return;
        }
        ed.select_all = false;
        match key {
            37 => ed.at = if all { 0 } else { l },
            39 => ed.at = if all { end } else { r },
            36 => ed.at = 0,
            35 => ed.at = end,
            8 | 46 => {
                let range = if key == 8 { l..p } else { p..r };
                ed.at = range.start;
                if let Some(st) = self.get_mut_text() {
                    st.replace_range(range, "");
                }
                self.dirty = Some(Instant::now())
            }
            _ => {}
        }
    }
    fn get_mut_text(&mut self) -> Option<&mut String> {
        let e = self.edit.as_ref()?;
        match (&mut self.b.items[e.i].k, e.key) {
            (Kind::Note(s), _) => Some(s),
            (Kind::List { title, .. }, Field::Title) => Some(title),
            (Kind::List { rows, .. }, Field::Row(j)) => Some(&mut rows[j].label),
            _ => None,
        }
    }
    pub fn insert(&mut self, s: &str) {
        let Some(e) = self.edit.as_ref() else { return };
        let (i, p, all, field) = (e.i, e.at, e.select_all, e.key);
        let mut current = if all {
            String::new()
        } else {
            self.active_text().unwrap_or("").to_string()
        };
        let p = if all { 0 } else { p };
        let value = s.replace('\r', "").replace('\t', "    ");
        let value = if field == Field::Text {
            value
        } else {
            value.replace('\n', " ")
        };
        current.insert_str(p, &value);
        let max_lines = ((self.work.3 - 50) / 34).clamp(1, 22) as usize;
        if current.split('\n').count() > max_lines
            || current
                .split('\n')
                .any(|line| line.chars().count() > if field == Field::Text { 54 } else { 46 })
        {
            self.toast("Batas baris tercapai. Gunakan Shift+Enter atau catatan baru.");
            return;
        }
        *self.get_mut_text().unwrap() = current;
        self.edit.as_mut().unwrap().at = p + value.len();
        self.edit.as_mut().unwrap().select_all = false;
        self.b.items[i].clamp(self.work);
        self.dirty = Some(Instant::now());
    }
    pub fn prepare_menu(&mut self, p: Pt) {
        self.cancel_pointer();
        self.end_edit(false);
        self.brush = false;
        self.notice = None;
        // Keep a multi-selection if the pointer is over a member or a tool.
        if let Hit::Object(i) | Hit::Size(i) = self.hit(p) {
            if !self.selected.items.contains(&i) {
                self.selected.one(i);
            }
        }
    }
    pub fn history_available(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }
    pub fn action(&mut self, i: usize) -> bool {
        let old_brush = self.brush;
        self.brush = false;
        match i {
            0 => {
                self.selected.clear();
                self.choosing = !self.choosing;
                self.notice = None;
            }
            1 => {
                let prev = self.b.clone();
                let (x, y) = self.vacant(396, 54);
                let id = self.b.items.len();
                self.b.items.push(Item {
                    x,
                    y,
                    k: Kind::Note(String::new()),
                });
                self.start_edit(id, Field::Text, prev)
            }
            2 => {
                self.brush = !old_brush;
                self.selected.clear();
                self.choosing = false;
            }
            3 => return true,
            4 => {
                let prev = self.b.clone();
                let (x, y) = self.vacant(CARD, 195);
                let id = self.b.items.len();
                self.b.items.push(Item {
                    x,
                    y,
                    k: Kind::List {
                        title: "Daftar baru".into(),
                        rows: vec![],
                    },
                });
                self.start_edit(id, Field::Title, prev);
                self.edit.as_mut().unwrap().select_all = true
            }
            5 => self.undo(false),
            6 => self.undo(true),
            7 => self.delete(),
            8 => {
                self.b.windows_wallpaper = !self.b.windows_wallpaper;
                self.commit();
                self.toast(if self.b.windows_wallpaper {
                    "Latar Windows"
                } else {
                    "Latar Papan"
                });
            }
            _ => {}
        }
        false
    }
    pub fn down(&mut self, p: Pt, double: bool, ctrl: bool, shift: bool) {
        self.cancel_pointer();
        self.notice = None;
        if self.placing() && matches!(self.hit(p), Hit::Canvas) {
            let id = self.edit.as_ref().unwrap().i;
            let a = &mut self.b.items[id];
            a.x = p.0;
            a.y = p.1;
            a.clamp(self.work);
            return;
        }
        self.end_edit(false);
        let ink_only = self.choosing && shift;
        let hit = if ink_only { Hit::Canvas } else { self.hit(p) };
        let before = self.selected.clone();
        match hit {
            Hit::Object(i) if !ctrl && !self.selected.items.contains(&i) => self.selected.one(i),
            Hit::Canvas if self.brush => self.trail = vec![p],
            Hit::Canvas if !ctrl => self.selected.clear(),
            _ => {}
        }
        self.drag = Some(Gesture {
            hit,
            from: p,
            prev: self.b.clone(),
            moved: false,
            double,
            tools: self.tools,
            before,
            ctrl,
            ink_only,
        });
    }
    pub fn motion(&mut self, p: Pt) {
        let Some(mut g) = self.drag.take() else {
            return;
        };
        if !g.moved && near(g.from, p) < 16 {
            self.drag = Some(g);
            return;
        }
        let (dx, dy) = (p.0 - g.from.0, p.1 - g.from.1);
        match g.hit {
            Hit::Tool(_) | Hit::Object(_) => {
                if !g.moved {
                    let selected = match g.hit {
                        Hit::Tool(i) => self.selected.tools.contains(&i),
                        Hit::Object(i) => self.selected.items.contains(&i),
                        _ => false,
                    };
                    if !selected {
                        if !g.ctrl {
                            self.selected.clear();
                        }
                        self.selected.toggle(g.hit);
                    }
                }
                self.move_group(&g, (dx, dy), false);
            }
            Hit::Canvas if self.choosing => {
                let r = R::between(g.from, p);
                self.band = Some(r);
                self.selected = if g.ctrl && !g.ink_only {
                    g.before.clone()
                } else {
                    Selection::default()
                };
                self.selected.extend(&self.b, &self.tools, r, g.ink_only);
            }
            Hit::Size(i) => {
                if let Kind::Photo { w, h, .. } = g.prev.items[i].k {
                    let scale = ((w + dx) as f32 / w as f32)
                        .max(24. / w as f32)
                        .min((self.work.2 - 8) as f32 / w as f32)
                        .min((self.work.3 - 8) as f32 / h as f32);
                    let a = &mut self.b.items[i];
                    if let Kind::Photo { w: tw, h: th, .. } = &mut a.k {
                        *tw = (w as f32 * scale).round().max(1.) as _;
                        *th = (h as f32 * scale).round().max(1.) as _;
                    }
                    a.clamp(self.work)
                }
            }
            Hit::Canvas if self.brush => {
                if self.work.has(p) && near(*self.trail.last().unwrap_or(&p), p) >= 4 {
                    self.trail.push(p)
                }
            }
            _ => {}
        }
        g.moved = true;
        self.drag = Some(g);
    }
    pub fn cancel_pointer(&mut self) {
        if let Some(g) = self.drag.take() {
            self.b = g.prev;
            self.selected = g.before;
            self.band = None;
            self.trail.clear();
            self.arrange()
        }
    }
    pub fn up(&mut self, p: Pt) -> bool {
        self.motion(p);
        let Some(g) = self.drag.take() else {
            return false;
        };
        self.band = None;
        match g.hit {
            Hit::Tool(_) | Hit::Object(_) | Hit::Size(_) if g.ctrl && !g.moved => {
                self.selected.toggle(g.hit);
            }
            Hit::Tool(i) if !g.moved => return self.action(i),
            Hit::Tool(_) | Hit::Object(_) if g.moved => {
                self.move_group(&g, (p.0 - g.from.0, p.1 - g.from.1), true);
            }
            Hit::Object(i) if !g.moved => {
                let multi = self.selected.count() > 1;
                self.selected.one(i);
                if multi && !g.double {
                    return false;
                }
                let a = &mut self.b.items[i];
                let (x, y) = (p.0 - a.x, p.1 - a.y);
                let mut field = None;
                match &mut a.k {
                    Kind::Note(_) if g.double => field = Some(Field::Text),
                    Kind::List { rows, .. } => {
                        if y < TOP {
                            if g.double {
                                field = Some(Field::Title)
                            }
                        } else {
                            let index = ((y - TOP) / ROW) as usize;
                            if index < rows.len() {
                                if x < 53 {
                                    rows[index].done = !rows[index].done
                                } else if g.double {
                                    field = Some(Field::Row(index))
                                }
                            } else if x < 185 {
                                if TOP + (rows.len() as i32 + 1) * ROW + 65 <= self.work.3 {
                                    field = Some(Field::Row(rows.len()));
                                    rows.push(Task {
                                        label: "".into(),
                                        done: false,
                                    });
                                    a.clamp(self.work);
                                } else {
                                    self.toast("Daftar penuh. Buat daftar baru.")
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if let Some(key) = field {
                    self.start_edit(i, key, g.prev);
                    return false;
                }
            }
            Hit::Canvas if self.brush && !self.trail.is_empty() => {
                let mut pts = std::mem::take(&mut self.trail);
                let mut x = pts[0].0;
                let mut y = pts[0].1;
                let (mut right, mut bottom) = (x, y);
                for &(a, b) in &pts {
                    x = x.min(a);
                    y = y.min(b);
                    right = right.max(a);
                    bottom = bottom.max(b)
                }
                for pt in &mut pts {
                    pt.0 -= x;
                    pt.1 -= y
                }
                self.b.items.push(Item {
                    x,
                    y,
                    k: Kind::Ink {
                        pts,
                        width: self.b.width,
                        color: COLORS[self.b.color],
                        w: right - x + 1,
                        h: bottom - y + 1,
                    },
                })
            }
            Hit::Palette(i) => {
                if i < 4 {
                    self.b.color = i
                } else {
                    self.b.width = if i == 4 { 3 } else { 9 }
                }
            }
            _ => {}
        }
        self.record(g.prev);
        false
    }
}
