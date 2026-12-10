use crate::core::models::AppEntry;
use crate::core::paths;
use crate::core::util::short_hash;
use base64::Engine;
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo};
use windows::core::HSTRING;

fn expand_env(input: &str) -> String {
    let Ok(re) = regex::Regex::new(r"%([^%]+)%") else {
        return input.to_string();
    };
    re.replace_all(input, |caps: &regex::Captures| {
        std::env::var(&caps[1]).unwrap_or_else(|_| caps[0].to_string())
    })
    .to_string()
}

fn clean_icon_path(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"');
    let raw = raw.split(',').next()?.trim().trim_matches('"');
    if raw.is_empty() {
        return None;
    }
    let path = PathBuf::from(expand_env(raw));
    path.exists().then_some(path)
}

fn icon_to_png(path: &Path) -> Option<Vec<u8>> {
    let wide = HSTRING::from(path.to_string_lossy().to_string());
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            &wide,
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || info.hIcon.is_invalid() {
        return None;
    }

    let icon = info.hIcon;
    let mut icon_info = Default::default();
    let mut png = None;

    unsafe {
        if GetIconInfo(icon, &mut icon_info).is_ok() {
            let hdc = GetDC(None);
            let mut bitmap = BITMAP::default();
            let got = GetObjectW(
                HGDIOBJ(icon_info.hbmColor.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bitmap as *mut _ as *mut _),
            );
            if got > 0 && bitmap.bmWidth > 0 && bitmap.bmHeight > 0 {
                let width = bitmap.bmWidth as u32;
                let height = bitmap.bmHeight as u32;
                let mut buffer = vec![0u8; (width * height * 4) as usize];
                let mut bitmap_info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width as i32,
                        biHeight: -(height as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let lines = GetDIBits(
                    hdc,
                    icon_info.hbmColor,
                    0,
                    height,
                    Some(buffer.as_mut_ptr() as *mut _),
                    &mut bitmap_info,
                    DIB_RGB_COLORS,
                );
                if lines > 0 {
                    let has_alpha = buffer.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
                    for pixel in buffer.as_chunks_mut::<4>().0 {
                        let b = pixel[0];
                        let g = pixel[1];
                        let r = pixel[2];
                        let a = if has_alpha { pixel[3] } else { 255 };
                        pixel[0] = r;
                        pixel[1] = g;
                        pixel[2] = b;
                        pixel[3] = a;
                    }
                    if let Some(image) = RgbaImage::from_raw(width, height, buffer) {
                        let mut out = Cursor::new(Vec::new());
                        if image.write_to(&mut out, ImageFormat::Png).is_ok() {
                            png = Some(out.into_inner());
                        }
                    }
                }
            }
            if !icon_info.hbmColor.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
            }
            if !icon_info.hbmMask.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
            }
            ReleaseDC(None, hdc);
        }
        let _ = DestroyIcon(icon);
    }
    png
}

pub fn icon_data_url(path: &Path) -> Option<String> {
    let key = short_hash(&path.to_string_lossy().to_ascii_lowercase());
    let cache = paths::icons_dir().join(format!("{key}.png"));
    if let Ok(bytes) = std::fs::read(&cache) {
        return Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ));
    }
    let png = icon_to_png(path)?;
    let _ = std::fs::write(&cache, &png);
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

pub fn attach_icons(apps: &mut [AppEntry]) {
    use rayon::prelude::*;
    apps.par_iter_mut().for_each(|app| {
        let source = app
            .display_icon
            .as_deref()
            .and_then(clean_icon_path)
            .or_else(|| {
                app.install_location
                    .as_deref()
                    .map(PathBuf::from)
                    .filter(|path| path.is_dir())
            });
        if let Some(path) = source {
            app.icon = icon_data_url(&path);
        }
    });
}
