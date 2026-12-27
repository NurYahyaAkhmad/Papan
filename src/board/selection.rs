use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub items: BTreeSet<usize>,
    pub tools: BTreeSet<usize>,
}

impl Selection {
    pub fn clear(&mut self) {
        self.items.clear();
        self.tools.clear();
    }
    pub(super) fn one(&mut self, i: usize) {
        self.clear();
        self.items.insert(i);
    }
    pub fn count(&self) -> usize {
        self.items.len() + self.tools.len()
    }
    pub fn only(&self, i: usize) -> bool {
        self.count() == 1 && self.items.contains(&i)
    }
    pub(super) fn toggle(&mut self, hit: Hit) {
        let (set, i) = match hit {
            Hit::Tool(i) => (&mut self.tools, i),
            Hit::Size(i) | Hit::Object(i) => (&mut self.items, i),
            _ => return,
        };
        if !set.remove(&i) {
            set.insert(i);
        }
    }
    pub(crate) fn extend(&mut self, b: &Board, tools: &[R], r: R, ink_only: bool) {
        self.items.extend(
            b.items
                .iter()
                .enumerate()
                .filter(|(_, a)| !ink_only || matches!(a.k, Kind::Ink { .. }))
                .filter_map(|(i, a)| a.intersects(r).then_some(i)),
        );
        if ink_only {
            return;
        }
        self.tools.extend(
            tools
                .iter()
                .enumerate()
                .filter_map(|(i, t)| (t.2 > 0 && t.overlaps(r)).then_some(i)),
        );
    }
}

impl R {
    pub(crate) fn between((x, y): Pt, (a, b): Pt) -> R {
        R(x.min(a), y.min(b), (x - a).abs() + 1, (y - b).abs() + 1)
    }
    fn moved(self, (dx, dy): Pt) -> Self {
        R(self.0 + dx, self.1 + dy, self.2, self.3)
    }
    // Clip the segment to both axes. A long line can cross a box with both ends outside.
    fn crosses(self, (x, y): Pt, (a, b): Pt) -> bool {
        let mut enter = 0.0f64;
        let mut exit = 1.0f64;
        for (start, end, lo, len) in [(x, a, self.0, self.2), (y, b, self.1, self.3)] {
            if start == end {
                if start < lo || start >= lo + len {
                    return false;
                }
                continue;
            }
            let t0 = (lo - start) as f64 / (end - start) as f64;
            let t1 = (lo + len - 1 - start) as f64 / (end - start) as f64;
            enter = enter.max(t0.min(t1));
            exit = exit.min(t0.max(t1));
            if enter > exit {
                return false;
            }
        }
        true
    }
}
impl Item {
    fn intersects(&self, r: R) -> bool {
        if let Kind::Ink { pts, width, .. } = &self.k {
            let pad = (*width + 1) / 2;
            if !self.area().inset(-pad).overlaps(r) {
                return false;
            }
            let local = r.inset(-pad).moved((-self.x, -self.y));
            return pts.first().is_some_and(|&p| local.has(p))
                || pts.windows(2).any(|v| local.crosses(v[0], v[1]));
        }
        self.area().overlaps(r)
    }
}
impl Ui {
    pub fn stop_modes(&mut self) {
        self.choosing = false;
        self.brush = false;
        self.band = None;
        self.selected.clear();
    }
    pub fn select_all(&mut self, ink_only: bool) {
        if self.editing() || self.dragging() {
            return;
        }
        self.stop_modes();
        self.choosing = true;
        self.selected.items.extend(
            self.b
                .items
                .iter()
                .enumerate()
                .filter_map(|(i, a)| (!ink_only || matches!(a.k, Kind::Ink { .. })).then_some(i)),
        );
        if ink_only {
            self.toast(match self.selected.count() {
                0 => "Belum ada coretan".into(),
                n => {
                    format!("{n} coretan dipilih  ·  Klik kanan untuk menghapus atau tekan Delete")
                }
            });
        }
    }
    // Apply one delta to the entire group. Clamp once so edge drags never crush gaps.
    pub(super) fn move_group(&mut self, g: &Gesture, (mut dx, mut dy): Pt, snap: bool) {
        let R(l, t, w, h) = self.work;
        let (mut minx, mut miny, mut maxx, mut maxy) = (-w, -h, w, h);
        for r in self
            .selected
            .items
            .iter()
            .map(|&i| g.prev.items[i].area().inset(-4))
            .chain(self.selected.tools.iter().map(|&i| g.tools[i]))
        {
            minx = minx.max((l - r.0).min(0));
            miny = miny.max((t - r.1).min(0));
            maxx = maxx.min((l + w - r.0 - r.2).max(0));
            maxy = maxy.min((t + h - r.1 - r.3).max(0));
        }
        dx = dx.clamp(minx, maxx);
        dy = dy.clamp(miny, maxy);
        if snap && !self.selected.tools.is_empty() {
            let grid = |d: i32, step: i32| (d as f32 / step as f32).round() as i32 * step;
            dx = grid(dx, self.icons.0.clamp(56, 260));
            dy = grid(dy, self.icons.1.clamp(72, 290));
            if !(minx..=maxx).contains(&dx)
                || !(miny..=maxy).contains(&dy)
                || self.selected.tools.iter().any(|&i| {
                    let dest = g.tools[i].moved((dx, dy));
                    self.blocked.iter().any(|cell| cell.overlaps(dest))
                        || g.tools
                            .iter()
                            .enumerate()
                            .any(|(j, r)| !self.selected.tools.contains(&j) && dest.overlaps(*r))
                })
            {
                (dx, dy) = (0, 0);
                self.toast("Posisi terhalang. Geser ke area kosong.");
            }
        }
        for &i in &self.selected.items {
            self.b.items[i].x = g.prev.items[i].x + dx;
            self.b.items[i].y = g.prev.items[i].y + dy;
        }
        for &i in &self.selected.tools {
            self.tools[i] = g.tools[i].moved((dx, dy));
        }
        if snap && !self.selected.tools.is_empty() && (dx, dy) != (0, 0) {
            for (slot, r) in self.b.layout.iter_mut().zip(self.tools) {
                *slot = (r.2 > 0).then_some((r.0, r.1));
            }
        }
    }
}
