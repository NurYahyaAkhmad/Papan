//! Impor lokal. Clipboard hanya dibaca saat pengguna meminta tempel.
use image::{io::Reader, ImageFormat, RgbaImage};
use std::{
    ffi::OsString,
    fs::File,
    io::{Cursor, Read},
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
    UI::Controls::Dialogs::*,
};

const MAX_FILE: usize = 24 * 1024 * 1024;
const MAX_PIXELS: u64 = 32_000_000;
const TOO_LARGE: &str = "Ukuran berkas gambar maksimal 24 MB.";

fn format_checked(bytes: &[u8]) -> Result<ImageFormat, String> {
    if bytes.len() > MAX_FILE {
        return Err(TOO_LARGE.to_owned());
    }
    let format = match image::guess_format(bytes) {
        Ok(f @ (ImageFormat::Png | ImageFormat::Jpeg)) => f,
        _ => return Err("Pilih gambar PNG atau JPEG.".to_owned()),
    };
    let (w, h) = Reader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|_| "Header gambar tidak valid.".to_owned())?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Resolusi gambar maksimal 32 megapiksel.".to_owned());
    }
    Ok(format)
}

pub fn pick(hwnd: HWND) -> Result<Option<Vec<u8>>, String> {
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> = "Gambar PNG atau JPEG\0*.png;*.jpg;*.jpeg\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Tambahkan gambar ke Papan\0".encode_utf16().collect();
    // Seluruh buffer hidup sampai dialog modal selesai.
    unsafe {
        let mut info: OPENFILENAMEW = zeroed();
        info.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        info.hwndOwner = hwnd;
        info.lpstrFilter = filter.as_ptr();
        info.nFilterIndex = 1;
        info.lpstrFile = path.as_mut_ptr();
        info.nMaxFile = path.len() as u32;
        info.lpstrTitle = title.as_ptr();
        info.Flags = OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | OFN_DONTADDTORECENT;
        if GetOpenFileNameW(&mut info) == 0 {
            return match CommDlgExtendedError() {
                0 => Ok(None),
                code => Err(format!("Dialog gambar gagal dibuka (kode {code}).")),
            };
        }
    }
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    let file = File::open(OsString::from_wide(&path[..end]))
        .map_err(|e| format!("Gambar tidak dapat dibuka. {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Gambar tidak dapat dibaca. {e}"))?;
    format_checked(&bytes)?;
    Ok(Some(bytes))
}

pub fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    // Periksa dimensi sebelum mengalokasikan buffer piksel.
    let format = format_checked(bytes)?;
    let img = Reader::with_format(Cursor::new(bytes), format)
        .decode()
        .map_err(|_| "Gambar rusak atau tidak didukung.".to_owned())?;
    if img.width() > 1400 || img.height() > 1000 {
        Ok(img.thumbnail(1400, 1000).into_rgba8())
    } else {
        Ok(img.into_rgba8())
    }
}

pub fn paste_text(hwnd: HWND) -> Option<String> {
    const MAX_UNITS: usize = 16384;
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let data = GetClipboardData(CF_UNICODETEXT as u32);
        let mut result = None;
        if !data.is_null() {
            let cap = (GlobalSize(data) / size_of::<u16>()).min(MAX_UNITS);
            let ptr = GlobalLock(data) as *const u16;
            if !ptr.is_null() {
                // Jangan membaca melewati alokasi meski terminator NUL hilang.
                let text = std::slice::from_raw_parts(ptr, cap);
                let end = text.iter().position(|&c| c == 0).unwrap_or(cap);
                if end > 0 {
                    result = Some(String::from_utf16_lossy(&text[..end]));
                }
                GlobalUnlock(data);
            }
        }
        CloseClipboard();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_data_and_limits_preview() {
        assert!(decode(b"GIF89a").is_err());
        assert!(decode(b"").is_err());
        for (w, h, expected) in [
            (8, 4, (8, 4)),
            (2800, 20, (1400, 10)),
            (12, 2000, (6, 1000)),
        ] {
            let mut data = Cursor::new(Vec::new());
            RgbaImage::new(w, h)
                .write_to(&mut data, ImageFormat::Png)
                .unwrap();
            assert_eq!(decode(data.get_ref()).unwrap().dimensions(), expected);
        }
    }
}

// Batas ini cukup untuk satu tangkapan layar 4K dalam format 32 bit.
const MAX_DIB: usize = 40 * 1024 * 1024;
const MAX_CLIP_PIXELS: u64 = 10_000_000;

pub fn paste_image(hwnd: HWND) -> Result<Option<Vec<u8>>, String> {
    use windows_sys::Win32::System::{
        DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW},
        Ole::{CF_DIB, CF_DIBV5},
    };
    let png: Vec<u16> = "PNG\0".encode_utf16().collect();
    let mime: Vec<u16> = "image/png\0".encode_utf16().collect();
    let raw = unsafe {
        let formats = [
            (RegisterClipboardFormatW(png.as_ptr()), true),
            (RegisterClipboardFormatW(mime.as_ptr()), true),
            (u32::from(CF_DIBV5), false),
            (u32::from(CF_DIB), false),
        ];
        if OpenClipboard(hwnd) == 0 {
            return Err("Clipboard sedang dipakai. Coba lagi.".into());
        }
        let mut data = Ok(None);
        for (format, is_png) in formats {
            if format == 0 || IsClipboardFormatAvailable(format) == 0 {
                continue;
            }
            let handle = GetClipboardData(format);
            if handle.is_null() {
                continue;
            }
            let len = GlobalSize(handle);
            if len == 0 {
                continue;
            }
            if len > if is_png { MAX_FILE } else { MAX_DIB } {
                data = Err("Gambar clipboard terlalu besar.".to_owned());
                break;
            }
            let mut owned = Vec::<u8>::new();
            if owned.try_reserve_exact(len).is_err() {
                data = Err("Memori tidak cukup untuk menempel gambar.".to_owned());
                break;
            }
            let ptr = GlobalLock(handle).cast::<u8>();
            if ptr.is_null() {
                continue;
            }
            owned.extend_from_slice(std::slice::from_raw_parts(ptr, len));
            GlobalUnlock(handle);
            data = Ok(Some((owned, is_png)));
            break;
        }
        CloseClipboard();
        data
    };
    // Semua pemeriksaan format dan konversi dilakukan setelah clipboard ditutup.
    raw?.map(|(bytes, is_png)| clipboard_png(bytes, is_png))
        .transpose()
}

fn clipboard_png(bytes: Vec<u8>, is_png: bool) -> Result<Vec<u8>, String> {
    use image::{codecs::bmp::BmpDecoder, DynamicImage, ImageDecoder};
    let bad = || "Data gambar clipboard tidak dapat dibaca.".to_owned();
    let check_size = |(w, h): (u32, u32)| {
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_CLIP_PIXELS {
            Err("Resolusi gambar clipboard maksimal 10 megapiksel.".to_owned())
        } else {
            Ok(())
        }
    };
    if is_png {
        if bytes.len() > MAX_FILE {
            return Err(TOO_LARGE.into());
        }
        let size = Reader::with_format(Cursor::new(&bytes), ImageFormat::Png)
            .into_dimensions()
            .map_err(|_| bad())?;
        check_size(size)?;
        return Ok(bytes);
    }
    if bytes.len() > MAX_DIB {
        return Err("Bitmap clipboard terlalu besar.".into());
    }
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(bytes)).map_err(|_| bad())?;
    check_size(decoder.dimensions())?;
    if decoder.total_bytes() > MAX_DIB as u64 {
        return Err("Bitmap clipboard terlalu besar.".into());
    }
    let image = DynamicImage::from_decoder(decoder).map_err(|_| bad())?;
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| bad())?;
    let png = out.into_inner();
    if png.len() > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    Ok(png)
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    fn dib(header: u32, width: i32, height: i32) -> Vec<u8> {
        let mut bytes = vec![0; header as usize];
        bytes[0..4].copy_from_slice(&header.to_le_bytes());
        bytes[4..8].copy_from_slice(&width.to_le_bytes());
        bytes[8..12].copy_from_slice(&height.to_le_bytes());
        bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&24u16.to_le_bytes());
        // Satu piksel BGR dan satu byte penyelarasan baris.
        bytes.extend_from_slice(&[23, 40, 230, 0]);
        bytes
    }

    #[test]
    fn dib_and_dibv5_preserve_color_and_png_passes_through() {
        for header in [40, 124] {
            let png = clipboard_png(dib(header, 1, 1), false).unwrap();
            assert_eq!(decode(&png).unwrap().get_pixel(0, 0).0, [230, 40, 23, 255]);
            assert_eq!(clipboard_png(png.clone(), true).unwrap(), png);
        }
    }

    #[test]
    fn invalid_or_oversized_clipboard_data_is_rejected() {
        assert!(clipboard_png(vec![0; 10], false).is_err());
        assert!(clipboard_png(vec![0; 10], true).is_err());
        let err = clipboard_png(dib(40, 4000, 3000), false).unwrap_err();
        assert!(err.contains("megapiksel"));
        assert!(clipboard_png(dib(40, 30, 30), false).is_err());
    }
}
