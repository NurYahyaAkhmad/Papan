//! Uji logika papan tanpa mengirim input ke desktop pengguna.
use crate::board::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

struct TestBoard(PathBuf);

impl TestBoard {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("papan-ui-{}-{stamp}-{seq}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn open(&self) -> Ui {
        let points = (0..14)
            .map(|i| (14 + (i / 10) * 76, 2 + (i % 10) * 101))
            .collect();
        Ui::open(&self.0, R(0, 0, 1920, 1040), (76, 101, points)).unwrap()
    }

    fn reopen(&self, ui: Ui) -> Ui {
        assert!(ui.failure.is_none(), "{:?}", ui.failure);
        let before = ui.b.clone();
        drop(ui);
        let restored = self.open();
        assert_eq!(restored.b, before);
        restored
    }
}

impl Drop for TestBoard {
    fn drop(&mut self) {
        // Hanya berkas SQLite milik direktori unik yang dibuat pengujian ini.
        let snapshots = self.0.join("backups");
        if let Ok(entries) = fs::read_dir(&snapshots) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("papan-") && name.ends_with(".sqlite3") {
                    let _ = fs::remove_file(entry.path());
                }
            }
            let _ = fs::remove_dir(&snapshots);
        }
        for file in ["papan.sqlite3", "papan.sqlite3-journal"] {
            let _ = fs::remove_file(self.0.join(file));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn center(R(x, y, w, h): R) -> Pt {
    (x + w / 2, y + h / 2)
}

#[test]
fn compact_palette_stays_bottom_center_and_selects_six_columns() {
    let db = TestBoard::new();
    let mut ui = db.open();
    tool(&mut ui, 2);
    for brush in [
        R(78, 103, 72, 79),
        R(1826, 911, 72, 79),
        R(154, 911, 72, 79),
    ] {
        ui.tools[2] = brush;
        let r @ R(x, y, w, h) = ui.palette();
        assert_eq!((w, h), (180, 34));
        assert_eq!((x + w / 2, y + h), (960, 1028));
        assert!(ui.work.has((x, y)) && ui.work.has((x + w - 1, y + h - 1)));
        assert!(!ui.blocked.iter().chain(&ui.tools).any(|c| r.overlaps(*c)));
        for i in 0..6 {
            click(&mut ui, (x + i * 30 + 15, y + 17));
            if i < 4 {
                assert_eq!(ui.b.color, i as usize)
            } else {
                assert_eq!(ui.b.width, if i == 4 { 3 } else { 9 })
            }
        }
        assert_eq!(ui.b.items.len(), 1);
    }
}

fn click(ui: &mut Ui, p: Pt) {
    ui.down(p, false, false, false);
    assert!(!ui.up(p));
}

fn tool(ui: &mut Ui, index: usize) {
    let p = center(ui.tools[index]);
    click(ui, p);
}

fn drag(ui: &mut Ui, from: Pt, to: Pt) {
    ui.down(from, false, false, false);
    assert!(ui.dragging());
    ui.motion(to);
    assert!(!ui.up(to));
    assert!(!ui.dragging());
}

#[test]
fn note_can_be_placed_edited_deleted_and_restored() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let original = ui.b.clone();
    tool(&mut ui, 1);
    assert!(ui.placing());
    click(&mut ui, (1000, 400));
    ui.insert("Selayar 360°📌");
    ui.edit_key(8); // Backspace menghapus satu karakter Unicode.
    assert_eq!(ui.active_text(), Some("Selayar 360°"));
    ui.insert("\r\nFoto pantai");
    ui.end_edit(false);
    let note = ui.b.items.last().unwrap();
    assert_eq!((note.x, note.y), (1000, 400));
    assert_eq!(note.k, Kind::Note("Selayar 360°\nFoto pantai".into()));
    let p = center(note.area());
    ui.down(p, true, false, false);
    assert!(!ui.up(p));
    ui.insert(" dihapus");
    ui.end_edit(true);
    click(&mut ui, p);
    let expected = ui.b.clone();
    assert_eq!(
        expected.items.last().unwrap().k,
        Kind::Note("Selayar 360°\nFoto pantai".into())
    );
    ui.action(7);
    assert_eq!(ui.b, original);
    ui.action(5);
    assert_eq!(ui.b, expected);
    ui.action(6);
    assert_eq!(ui.b, original);
    ui.action(5);
    assert_eq!(ui.b, expected);
    db.reopen(ui);
}

#[test]
fn moving_tools_does_not_trigger_click_or_cover_windows_icons() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let icons = ui.tools;
    let card = center(ui.b.items[0].area());
    click(&mut ui, card);
    let items = ui.b.items.clone();
    drag(&mut ui, center(icons[2]), (1350, 815));
    assert_ne!(ui.tools[2], icons[2]);
    assert_eq!(&ui.tools[..2], &icons[..2]);
    assert_eq!(ui.b.items, items);
    drag(&mut ui, center(icons[1]), (1320, 650));
    assert!(!ui.editing());
    assert_eq!(ui.b.items, items);
    let layout = ui.tools;
    drag(&mut ui, center(layout[1]), (38, 50));
    assert_eq!(ui.tools, layout);
    for (i, r) in ui.tools.iter().enumerate() {
        assert!(!ui.blocked.iter().any(|cell| r.overlaps(*cell)));
        assert!(!ui.tools[..i].iter().any(|other| r.overlaps(*other)));
    }
    let mut restored = db.reopen(ui);
    assert_eq!(restored.tools, layout);
    tool(&mut restored, 1);
    assert!(restored.placing());
    restored.end_edit(true);
    assert_eq!(restored.b.items, items);
}

#[test]
fn brush_creates_one_movable_stroke_and_supports_cancel() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let n = ui.b.items.len();
    tool(&mut ui, 2);
    assert!(ui.brush);
    ui.down((1060, 500), false, false, false);
    ui.motion((1140, 560));
    assert!(!ui.up((1240, 520)));
    assert_eq!(ui.b.items.len(), n + 1);
    assert!(ui.trail.is_empty());
    tool(&mut ui, 0);
    let ink = ui.b.items[n].clone();
    let Kind::Ink { pts, .. } = &ink.k else {
        panic!("Sapuan tidak ada")
    };
    assert_eq!(pts, &[(0, 0), (80, 60), (180, 20)]);
    let middle = (1100, 530);
    assert!(ui.areas().iter().any(|a| a.has(middle)));
    ui.down(middle, false, false, false);
    ui.motion((1350, 610));
    ui.cancel_pointer();
    assert_eq!(ui.b.items[n], ink);
    drag(&mut ui, middle, (1235, 630));
    let moved = &ui.b.items[n];
    assert_eq!((moved.x, moved.y), (ink.x + 135, ink.y + 100));
    assert_eq!(moved.k, ink.k);
    ui.undo(false);
    assert_eq!(ui.b.items[n], ink);
    ui.undo(true);
    assert_eq!(ui.b.items[n].x, ink.x + 135);
    db.reopen(ui);
}

#[test]
fn checklist_toggles_persist_and_do_not_duplicate_rows() {
    let db = TestBoard::new();
    let mut ui = db.open();
    ui.action(4);
    ui.insert("Bimbingan");
    ui.end_edit(false);
    let i = ui.b.items.len() - 1;
    let R(x, y, _, _) = ui.b.items[i].area();
    click(&mut ui, (x + 80, y + TOP + 18));
    assert_eq!(ui.active_text(), Some(""));
    ui.insert("Kirim draf");
    ui.end_edit(false);
    let check = (x + 22, y + TOP + ROW / 2);
    click(&mut ui, check);
    let expected = Kind::List {
        title: "Bimbingan".into(),
        rows: vec![Task {
            label: "Kirim draf".into(),
            done: true,
        }],
    };
    assert_eq!(ui.b.items[i].k, expected);
    let mut restored = db.reopen(ui);
    click(&mut restored, check);
    let Kind::List { rows, .. } = &restored.b.items[i].k else {
        unreachable!()
    };
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].done);
    restored.undo(false);
    assert_eq!(restored.b.items[i].k, expected);
    db.reopen(restored);
}

#[test]
fn imported_picture_survives_restart_without_source_file() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(160, 80)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    ui.add_picture(png.into_inner()).unwrap();
    let i = ui.b.items.len() - 1;
    let R(x, y, w, h) = ui.b.items[i].area();
    drag(&mut ui, (x + w - 3, y + h - 3), (x + w + 37, y + h + 17));
    let restored = db.reopen(ui);
    let Kind::Photo { id, w, h } = restored.b.items[i].k else {
        unreachable!()
    };
    assert_eq!((w, h), (200, 100));
    let preview = &restored.cache[&id];
    assert_eq!((preview.width(), preview.height()), (160, 80));
}

#[test]
fn marquee_deletes_many_strokes_in_one_action_and_undo_restores_all() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let first = ui.b.clone();
    tool(&mut ui, 2);
    for i in 0..29 {
        drag(&mut ui, (840, 120 + i * 24), (1410, 160 + i * 24));
    }
    click(&mut ui, (1030, 940));
    tool(&mut ui, 0);
    assert!(ui.choosing);
    assert_eq!(ui.areas(), vec![ui.work]);
    let drawing = ui.b.clone();
    drag(&mut ui, (1150, 860), (980, 80));
    assert_eq!(ui.selected.count(), 29);
    ui.action(7);
    assert_eq!(ui.b.items.len(), first.items.len() + 1);
    assert_eq!(ui.b.items[0], first.items[0]);
    assert_eq!(ui.b.items.last(), drawing.items.last());
    ui.undo(false);
    assert_eq!(ui.b, drawing);
    drag(&mut ui, (950, 910), (1120, 970));
    assert_eq!(ui.selected.count(), 1);
    ui.undo(true);
    assert_eq!(ui.selected.count(), 0);
    db.reopen(ui);
}

#[test]
fn selection_hits_the_stroke_not_the_empty_corner_and_supports_ctrl() {
    let db = TestBoard::new();
    let mut ui = db.open();
    tool(&mut ui, 2);
    drag(&mut ui, (800, 200), (1200, 600));
    drag(&mut ui, (800, 550), (900, 550));
    tool(&mut ui, 0);
    drag(&mut ui, (760, 500), (910, 580));
    assert!(ui.selected.only(2));
    ui.down((1000, 400), false, true, false);
    ui.up((1000, 400));
    assert_eq!(ui.selected.count(), 2);
    ui.down((970, 300), false, false, false);
    ui.motion((1030, 430));
    assert!(ui.band.is_some());
    assert!(ui.selected.only(1));
    ui.cancel_pointer();
    assert!(ui.band.is_none());
    assert_eq!(ui.selected.count(), 2);
    drag(&mut ui, (1000, 400), (1040, 480));
    assert_eq!((ui.b.items[1].x, ui.b.items[1].y), (840, 280));
    assert_eq!((ui.b.items[2].x, ui.b.items[2].y), (840, 630));
    ui.down((1040, 480), false, true, false);
    ui.up((1040, 480));
    assert!(ui.selected.only(2));
    ui.stop_modes();
    assert!(!ui.areas().contains(&ui.work));
}

#[test]
fn tool_group_cannot_be_deleted_or_cover_explorer_icons() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let icons = ui.tools;
    tool(&mut ui, 0);
    drag(&mut ui, (300, 950), (154, 1));
    assert_eq!(ui.selected.tools.len(), N_TOOLS);
    assert!(ui.selected.items.is_empty());
    ui.delete();
    assert_eq!(ui.tools, icons);
    drag(&mut ui, center(icons[0]), (36, 40));
    assert_eq!(ui.tools, icons);
    let (x, y) = center(icons[2]);
    drag(&mut ui, (x, y), (x + 76 * 10, y));
    assert!(!ui.b.windows_wallpaper);
    for (i, r) in ui.tools.iter().enumerate() {
        assert_eq!(r.0, icons[i].0 + 760);
        assert_eq!(r.1, icons[i].1);
    }
    let layout = ui.tools;
    let restored = db.reopen(ui);
    assert_eq!(restored.tools, layout);
}

#[test]
fn mixed_marquee_moves_icons_notes_cards_and_photos_as_a_group() {
    let db = TestBoard::new();
    let mut ui = db.open();
    tool(&mut ui, 1);
    ui.insert("Rapat");
    ui.end_edit(false);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(160, 80)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    ui.add_picture(png.into_inner()).unwrap();
    let before = ui.b.clone();
    let tools = ui.tools;
    tool(&mut ui, 0);
    drag(&mut ui, (1820, 1000), (154, 1));
    assert_eq!(ui.selected.count(), 3 + N_TOOLS);
    let (x, y) = center(ui.b.items[0].area());
    drag(&mut ui, (x, y), (x + 150, y));
    for (a, b) in ui.b.items.iter().zip(&before.items) {
        assert_eq!((a.x, a.y), (b.x + 152, b.y));
    }
    assert_eq!(ui.tools[2].0, tools[2].0 + 152);
    let moved = ui.b.clone();
    ui.delete();
    assert!(ui.b.items.is_empty());
    assert_eq!(ui.b.layout, moved.layout);
    ui.undo(false);
    assert_eq!(ui.b, moved);
    ui.undo(false);
    assert_eq!(ui.b, before);
    assert_eq!(ui.tools, tools);
    ui.select_all(false);
    assert_eq!(ui.selected.items.len(), 3);
    assert!(ui.selected.tools.is_empty());
    db.reopen(ui);
}

#[test]
fn legacy_layout_and_saved_wallpaper_survive_reopen_and_undo() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let old = [
        [154, 2],
        [154, 103],
        [78, 406],
        [78, 608],
        [78, 709],
        [78, 810],
        [78, 507],
        [78, 911],
    ];
    let mut legacy = serde_json::to_value(&ui.b).unwrap();
    legacy.as_object_mut().unwrap().remove("windows_wallpaper");
    legacy["layout"] = serde_json::json!(old);
    ui.b = serde_json::from_value(legacy).unwrap();
    assert!(!ui.b.windows_wallpaper);
    ui.arrange();
    for (i, xy) in old.iter().take(N_TOOLS).enumerate() {
        assert_eq!([ui.tools[i].0, ui.tools[i].1], *xy);
        assert_eq!(ui.b.layout[i], Some((xy[0], xy[1])));
    }
    let items = ui.b.items.clone();
    ui.select_all(false);
    ui.delete();
    ui.action(8);
    assert!(ui.b.windows_wallpaper);
    ui.undo(false);
    assert!(ui.b.windows_wallpaper);
    assert_eq!(ui.b.items, items);
    let mut ui = db.reopen(ui);
    ui.action(8);
    assert!(!ui.b.windows_wallpaper);
    db.reopen(ui);
}

#[test]
fn ink_filter_protects_overlapping_text_icons_and_checklists() {
    let db = TestBoard::new();
    let mut ui = db.open();
    tool(&mut ui, 1);
    click(&mut ui, (900, 210));
    ui.insert("Catatan di bawah kuas");
    ui.end_edit(false);
    let before = ui.b.items.clone();
    tool(&mut ui, 2);
    drag(&mut ui, (810, 220), (1170, 240));
    drag(&mut ui, (1240, 580), (1520, 800));
    tool(&mut ui, 0);
    ui.down((1100, 250), false, false, true);
    ui.motion((140, 20));
    ui.up((140, 20));
    assert!(ui.selected.only(2));
    ui.delete();
    assert_eq!(ui.b.items[..2], before);
    assert_eq!(ui.b.items.len(), 3);
    ui.undo(false);
    ui.select_all(true);
    assert_eq!(ui.selected.count(), 2);
    ui.action(7);
    assert_eq!(ui.b.items, before);
    db.reopen(ui);
}

#[test]
fn menu_only_commands_leave_no_hitboxes_and_old_positions_survive() {
    let db = TestBoard::new();
    let mut ui = db.open();
    let layout = [
        (154, 2),
        (154, 103),
        (78, 911),
        (78, 608),
        (78, 709),
        (78, 810),
        (78, 507),
        (78, 406),
        (154, 204),
    ]
    .map(Some);
    ui.b.layout = layout;
    ui.arrange();
    assert_eq!(LABELS, ["Pilih", "Teks", "Kuas"]);
    assert_eq!(ui.tools.len(), 3);
    let areas = ui.areas();
    assert_eq!(areas.len(), ui.b.items.len() + 3);
    for slot in &layout[3..] {
        let (x, y) = slot.unwrap();
        assert!(!areas.iter().any(|r| r.has((x + 30, y + 30))));
    }
    drag(&mut ui, (190, 30), (342, 30));
    assert_eq!(ui.b.layout[3..], layout[3..]);
    db.reopen(ui);
}

#[test]
fn context_menu_keeps_group_and_retargets_unselected_objects() {
    let db = TestBoard::new();
    let mut ui = db.open();
    ui.action(2);
    drag(&mut ui, (830, 220), (1100, 270));
    drag(&mut ui, (870, 270), (1150, 330));
    ui.action(0);
    drag(&mut ui, (810, 180), (1200, 420));
    assert_eq!(ui.selected.items.len(), 2);
    ui.prepare_menu((830, 220));
    assert_eq!(ui.selected.items.len(), 2);
    ui.prepare_menu(center(ui.tools[0]));
    assert_eq!(ui.selected.items.len(), 2);
    ui.action(7);
    assert_eq!(ui.b.items.len(), 1);
    assert_eq!(ui.history_available(), (true, false));
    ui.action(5);
    assert_eq!(ui.b.items.len(), 3);
    assert_eq!(ui.history_available(), (true, true));
    ui.action(6);
    assert_eq!(ui.b.items.len(), 1);
    ui.action(5);
    ui.select_all(true);
    ui.prepare_menu(center(ui.b.items[0].area()));
    assert!(ui.selected.only(0));
    db.reopen(ui);
}

#[test]
fn desktop_mirror_never_captures_blank_space_or_changes_board_contents() {
    let db = TestBoard::new();
    let ui = db.open();
    let before = ui.areas();
    let mut selected = Selection::default();
    selected.extend(&ui.b, &ui.tools, R::between((960, 430), (20, 2)), false);
    assert_eq!((selected.items.len(), selected.tools.len()), (1, 3));
    assert!(!ui.choosing);
    assert_eq!(before, ui.areas());
    assert!(!before.iter().any(|r| r.has((960, 430))));
}

#[test]
fn palette_avoids_icons_and_respects_offset_work_area() {
    let db = TestBoard::new();
    let mut ui = db.open();
    ui.work = R(48, 20, 1280, 720);
    assert_eq!(ui.palette(), R(598, 694, 180, 34));
    ui.blocked.push(R(650, 640, 76, 100));
    assert_eq!(ui.palette(), R(598, 600, 180, 34));
}
