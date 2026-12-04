// Icons drawn in code (no binary assets): the tray shield (locked / unlocked) and the
// folder icons Safe drops into a locked folder's desktop.ini.
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub const CYAN: [u8; 3] = [34, 211, 238];
pub const DIM: [u8; 3] = [110, 122, 145];
pub const ALERT: [u8; 3] = [255, 84, 96];

/// Shield with a keyhole. `locked` = bright cyan + closed keyhole; unlocked = dim + open shackle.
pub fn shield_rgba(size: u32, locked: bool) -> Vec<u8> {
    shield_with(size, locked, if locked { CYAN } else { DIM })
}

/// Red shield, closed keyhole: flashes for ~5s when someone tried to open a locked folder.
pub fn shield_alert_rgba(size: u32) -> Vec<u8> {
    shield_with(size, true, ALERT)
}

fn shield_with(size: u32, locked: bool, base: [u8; 3]) -> Vec<u8> {
    let mut img = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s / 2.0;

    let inside = |x: f32, y: f32| -> bool {
        let nx = x / s;
        let ny = y / s;
        if ny < 0.10 || ny > 0.94 { return false; }
        let half = if ny < 0.45 { 0.38 } else { 0.38 * (1.0 - (ny - 0.45) / 0.49 * 0.95) };
        (nx - 0.5).abs() < half
    };

    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            if !inside(fx, fy) { continue; }
            let i = ((y * size + x) * 4) as usize;
            let edge = ((fx - cx).abs() / (s * 0.38)).min(1.0);
            img[i] = base[0];
            img[i + 1] = (base[1] as f32 * (1.0 - 0.25 * edge) + 40.0 * (1.0 - edge)) as u8;
            img[i + 2] = (base[2] as f32 * (1.0 - 0.10 * edge)) as u8;
            img[i + 3] = 255;
        }
    }

    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 { return; }
        let i = ((y as u32 * size + x as u32) * 4) as usize;
        img[i] = c[0];
        img[i + 1] = c[1];
        img[i + 2] = c[2];
        img[i + 3] = c[3];
    };

    let dark = [6, 8, 14, 255];
    if locked {
        // closed keyhole: circle + stem
        let ky = (s * 0.42) as i32;
        let kr = (s * 0.085).max(1.5) as i32;
        for dy in -kr..=kr {
            for dx in -kr..=kr {
                if dx * dx + dy * dy <= kr * kr {
                    put(cx as i32 + dx, ky + dy, dark);
                }
            }
        }
        let stem_w = (kr / 3).max(1);
        for yy in ky..(ky + (s * 0.24) as i32) {
            for dx in -stem_w..=stem_w {
                put(cx as i32 + dx, yy, dark);
            }
        }
    } else {
        // open shackle: an arc that stops short, so the shield reads as "open"
        let r = (s * 0.17).max(2.0);
        let cy = s * 0.40;
        let mut a = 0.35f32;
        while a < 5.2 {
            let px = cx + r * a.cos();
            let py = cy + r * a.sin();
            for ddx in -1..=1 {
                for ddy in -1..=1 {
                    put(px as i32 + ddx, py as i32 + ddy, dark);
                }
            }
            a += 0.06;
        }
    }
    img
}

fn png_bytes(size: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(size, size, rgba.to_vec())?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Single-image .ico wrapping a PNG payload (Vista+ understands PNG icons).
pub fn ico_bytes(size: u32, locked: bool) -> Option<Vec<u8>> {
    let rgba = shield_rgba(size, locked);
    let png = png_bytes(size, &rgba)?;
    let mut out = Vec::with_capacity(png.len() + 22);
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&1u16.to_le_bytes()); // one image
    out.push(if size >= 256 { 0 } else { size as u8 }); // width
    out.push(if size >= 256 { 0 } else { size as u8 }); // height
    out.push(0); // palette
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset
    out.extend_from_slice(&png);
    Some(out)
}

/// Make sure both folder icons exist in <data>/icons and return (locked, unlocked) paths.
pub fn ensure_folder_icons(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let _ = std::fs::create_dir_all(dir);
    let locked = dir.join("locked.ico");
    let unlocked = dir.join("unlocked.ico");
    if !locked.exists() {
        std::fs::write(&locked, ico_bytes(48, true)?).ok()?;
    }
    if !unlocked.exists() {
        std::fs::write(&unlocked, ico_bytes(48, false)?).ok()?;
    }
    Some((locked, unlocked))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shield_has_opaque_pixels_and_transparent_corners() {
        let px = shield_rgba(64, true);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(px[3], 0, "corner must stay transparent");
        let opaque = px.chunks(4).filter(|p| p[3] == 255).count();
        assert!(opaque > 300, "shield should cover a good part of the tile, got {opaque}");
    }

    #[test]
    fn locked_and_unlocked_differ() {
        let a = shield_rgba(48, true);
        let b = shield_rgba(48, false);
        assert_ne!(a, b);
        // unlocked is dimmer: compare the brightest green channel
        let ga = a.chunks(4).filter(|p| p[3] == 255).map(|p| p[1]).max().unwrap_or(0);
        let gb = b.chunks(4).filter(|p| p[3] == 255).map(|p| p[1]).max().unwrap_or(0);
        assert!(ga > gb, "locked {ga} should be brighter than unlocked {gb}");
    }

    #[test]
    fn ico_container_is_well_formed() {
        let ico = ico_bytes(32, true).unwrap();
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 1);
        let w = ico[6];
        assert_eq!(w, 32);
        let size = u32::from_le_bytes([ico[14], ico[15], ico[16], ico[17]]) as usize;
        let off = u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]) as usize;
        assert_eq!(off, 22);
        assert_eq!(off + size, ico.len());
        assert_eq!(&ico[22..26], &[0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn ensure_folder_icons_writes_both() {
        let d = std::env::temp_dir().join("safe_test_icons");
        let _ = std::fs::remove_dir_all(&d);
        let (l, u) = ensure_folder_icons(&d).unwrap();
        assert!(l.exists() && u.exists());
        assert!(std::fs::metadata(&l).unwrap().len() > 100);
    }
}
