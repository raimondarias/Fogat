//! Fogat's icon in the color the person chose. It lasts while the app is open:
//! the file of the installed app is never touched.

use super::report;
use tauri::AppHandle;

/// macOS leaves a margin around the icons of its Dock.
#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../icons/dock.png");
#[cfg(not(target_os = "macos"))]
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

type Color = [u8; 3];
const BRAND: Color = [0xff, 0x6b, 0x1a];
const SPARK: Color = [0xff, 0xdd, 0x8a];
const SYMBOL: Color = [0xff, 0xff, 0xff];
const DARK: Color = [0x15, 0x17, 0x1b];

struct Pixels {
    data: Vec<u8>,
    width: u32,
    height: u32,
}

fn parse(color: &str) -> Option<Color> {
    let hex = color
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some([r, g, b])
}

fn close(a: &[u8], b: Color) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 12)
}

/// Same drawing: only its three colors change.
fn paint(color: Color) -> Result<Pixels, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON))
        .read_info()
        .map_err(report)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "The app icon could not be read.".to_string())?;
    let mut data = vec![0; size];
    let info = reader.next_frame(&mut data).map_err(report)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("The app icon could not be read.".to_string());
    }
    let spark = color.map(|c| c + ((255 - c) as f32 * 0.6) as u8);
    let [r, g, b] = color.map(f32::from);
    // White would be lost over the lightest colors.
    let light = 0.299 * r + 0.587 * g + 0.114 * b > 165.0;
    let (spark, symbol) = if light && color != BRAND {
        (color.map(|c| (f32::from(c) * 0.45) as u8), DARK)
    } else {
        (spark, SYMBOL)
    };
    for pixel in data.as_chunks_mut::<4>().0 {
        let new = if close(&pixel[..3], BRAND) {
            color
        } else if close(&pixel[..3], SPARK) {
            spark
        } else if close(&pixel[..3], SYMBOL) {
            symbol
        } else {
            continue;
        };
        pixel[..3].copy_from_slice(&new);
    }
    Ok(Pixels {
        data,
        width: info.width,
        height: info.height,
    })
}

#[tauri::command(async)]
pub fn set_app_icon(app: AppHandle, color: String) -> Result<(), String> {
    let color = parse(&color).ok_or_else(|| "Invalid color.".to_string())?;
    show(&app, paint(color)?, color == BRAND)
}

#[cfg(target_os = "macos")]
fn show(app: &AppHandle, icon: Pixels, original: bool) -> Result<(), String> {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, icon.width, icon.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&icon.data))
        .map_err(report)?;
    app.run_on_main_thread(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let image = if original && !cfg!(debug_assertions) {
            None
        } else {
            NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&file))
        };
        // SAFETY: called on the main thread, and the image is a valid one or none,
        // which gives back the icon of the app.
        unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(image.as_deref()) };
    })
    .map_err(report)
}

#[cfg(not(target_os = "macos"))]
fn show(app: &AppHandle, icon: Pixels, _original: bool) -> Result<(), String> {
    use tauri::Manager;

    let image = tauri::image::Image::new_owned(icon.data, icon.width, icon.height);
    for window in app.webview_windows().values() {
        window.set_icon(image.clone()).map_err(report)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(icon: &Pixels, color: Color) -> usize {
        icon.data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] == 255 && p[..3] == color)
            .count()
    }

    #[test]
    fn paints_the_whole_icon() {
        let original = paint(BRAND).unwrap();
        let blue = [0x52, 0x8b, 0xff];
        let painted = paint(blue).unwrap();
        assert!(count(&original, BRAND) > 1000);
        assert_eq!(count(&painted, blue), count(&original, BRAND));
        assert_eq!(count(&painted, BRAND), 0);
        let left = |p: &&[u8; 4]| p[3] == 255 && p[2] < 0xc0;
        assert_eq!(
            painted.data.as_chunks::<4>().0.iter().filter(left).count(),
            0
        );
        assert_eq!(count(&painted, SYMBOL), count(&original, SYMBOL));
        let yellow = paint([0xfd, 0xe0, 0x47]).unwrap();
        assert_eq!(count(&yellow, DARK), count(&original, SYMBOL));
    }

    #[test]
    fn only_accepts_colors() {
        assert_eq!(parse("#528bff"), Some([0x52, 0x8b, 0xff]));
        for text in ["528bff", "#fff", "#gggggg", "#+12345"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
