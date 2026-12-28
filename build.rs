//! Create a single .rsrc COFF object, without requiring windres or a Windows SDK.
//! Layout: https://learn.microsoft.com/windows/win32/debug/pe-format
use std::{env, fs, path::PathBuf};

fn put16(buf: &mut [u8], at: usize, n: usize) {
    buf[at..at + 2].copy_from_slice(&u16::try_from(n).unwrap().to_le_bytes());
}
fn put32(buf: &mut [u8], at: usize, n: usize) {
    buf[at..at + 4].copy_from_slice(&u32::try_from(n).unwrap().to_le_bytes());
}
fn get32(buf: &[u8], at: usize) -> usize {
    u32::from_le_bytes(buf[at..at + 4].try_into().unwrap()) as usize
}

fn resource_object(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6 && ico[..4] == [0, 0, 1, 0], "invalid icon");
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(n > 0 && n < 256 && ico.len() >= 6 + 16 * n);

    // In RT_GROUP_ICON the file offsets become 16-bit RT_ICON resource IDs.
    let mut group = ico[..6].to_vec();
    let mut images = Vec::new();
    for (i, entry) in ico[6..6 + 16 * n].as_chunks::<16>().0.iter().enumerate() {
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
        let start = get32(entry, 12);
        images.push(&ico[start..start + get32(entry, 8)]);
    }
    images.push(&group);

    // Root -> resource type -> ID -> neutral language -> data entry -> payload.
    // Directory offsets are section-relative with the high bit set for subtrees.
    const DIR: usize = 0x8000_0000;
    let icons = 32;
    let groups = icons + 16 + 8 * n;
    let languages = groups + 24;
    let records = languages + 24 * images.len();
    let mut data = vec![0u8; records + 16 * images.len()];
    put16(&mut data, 14, 2);
    put32(&mut data, 16, 3); // RT_ICON
    put32(&mut data, 20, DIR | icons);
    put32(&mut data, 24, 14); // RT_GROUP_ICON
    put32(&mut data, 28, DIR | groups);
    put16(&mut data, icons + 14, n);
    put16(&mut data, groups + 14, 1);
    let mut relocations = Vec::new();
    for (i, image) in images.iter().enumerate() {
        let (table, id) = if i == n { (groups, 1) } else { (icons, i + 1) };
        let entry = table + 16 + 8 * (id - 1);
        let lang = languages + 24 * i;
        let record = records + 16 * i;
        put32(&mut data, entry, id);
        put32(&mut data, entry + 4, DIR | lang);
        put16(&mut data, lang + 14, 1);
        put32(&mut data, lang + 20, record);
        let offset = data.len();
        put32(&mut data, record, offset);
        put32(&mut data, record + 4, image.len());
        data.extend_from_slice(image);
        data.resize((data.len() + 3) & !3, 0);
        // The linker fixes each payload RVA using symbol 0 (the .rsrc section).
        let mut rel = [0u8; 10];
        put32(&mut rel, 0, record);
        put16(&mut rel, 8, 3); // IMAGE_REL_AMD64_ADDR32NB
        relocations.extend_from_slice(&rel);
    }

    let mut obj = vec![0u8; 60]; // 20-byte COFF header and 40-byte section header
    put16(&mut obj, 0, 0x8664); // AMD64
    put16(&mut obj, 2, 1);
    put32(&mut obj, 8, 60 + data.len() + relocations.len());
    put32(&mut obj, 12, 1);
    obj[20..25].copy_from_slice(b".rsrc");
    put32(&mut obj, 36, data.len());
    put32(&mut obj, 40, 60);
    put32(&mut obj, 44, 60 + data.len());
    put16(&mut obj, 52, images.len());
    put32(&mut obj, 56, 0x4030_0040); // read-only, 4-byte aligned, initialized data
    obj.extend(data);
    obj.extend(relocations);
    let mut symbol = [0u8; 18];
    symbol[..5].copy_from_slice(b".rsrc");
    put16(&mut symbol, 12, 1);
    symbol[16] = 3; // IMAGE_SYM_CLASS_STATIC
    obj.extend(symbol);
    obj.extend(4u32.to_le_bytes()); // empty string table
    obj
}

fn main() {
    println!("cargo:rerun-if-changed=assets/papan.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("papan-icon.o");
    let icon = fs::read("assets/papan.ico").expect("read assets/papan.ico");
    fs::write(&path, resource_object(&icon)).expect("write icon object");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
