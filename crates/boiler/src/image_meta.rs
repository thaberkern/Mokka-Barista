//! Reads image dimensions and EXIF data (camera, exposure, GPS) from a
//! stored file. Only the file header is read, not the whole image.

use std::{fs::File, io::BufReader, path::Path};

use exif::{Exif, In, Tag, Value};
use mokkabarista_core::model::{GpsPosition, ImageMeta};

pub fn read_image_meta(path: &Path) -> ImageMeta {
    let mut meta = ImageMeta::default();
    if let Ok(size) = imagesize::size(path) {
        meta.width = u32::try_from(size.width).ok();
        meta.height = u32::try_from(size.height).ok();
    }
    let Ok(file) = File::open(path) else {
        return meta;
    };
    let Ok(exif) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return meta;
    };
    fill_from_exif(&mut meta, &exif);
    meta
}

fn ascii(exif: &Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => parts
            .first()
            .map(|s| String::from_utf8_lossy(s).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string())
            .filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn rational(exif: &Exif, tag: Tag) -> Option<f64> {
    let v = match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(v) => v.first()?.to_f64(),
        Value::SRational(v) => v.first()?.to_f64(),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

fn uint(exif: &Exif, tag: Tag) -> Option<u32> {
    exif.get_field(tag, In::PRIMARY)?.value.get_uint(0)
}

/// Degrees, minutes, seconds → decimal degrees; `negative_ref` is "S"/"W".
fn coordinate(exif: &Exif, tag: Tag, ref_tag: Tag, negative_ref: &str) -> Option<f64> {
    let Value::Rational(parts) = &exif.get_field(tag, In::PRIMARY)?.value else {
        return None;
    };
    let part = |i: usize| parts.get(i).map(|r| r.to_f64()).unwrap_or(0.0);
    let mut deg = part(0) + part(1) / 60.0 + part(2) / 3600.0;
    if ascii(exif, ref_tag).is_some_and(|r| r.eq_ignore_ascii_case(negative_ref)) {
        deg = -deg;
    }
    deg.is_finite().then_some(deg)
}

fn fill_from_exif(meta: &mut ImageMeta, exif: &Exif) {
    meta.camera_make = ascii(exif, Tag::Make);
    meta.camera_model = ascii(exif, Tag::Model);
    meta.lens = ascii(exif, Tag::LensModel);
    meta.software = ascii(exif, Tag::Software);
    meta.taken_at = ascii(exif, Tag::DateTimeOriginal)
        .or_else(|| ascii(exif, Tag::DateTime))
        .and_then(|raw| exif_date(&raw));
    meta.exposure_time = rational(exif, Tag::ExposureTime).filter(|v| *v > 0.0).map(|v| {
        if v < 1.0 {
            format!("1/{}", (1.0 / v).round())
        } else {
            format!("{} s", (v * 10.0).round() / 10.0)
        }
    });
    meta.f_number = rational(exif, Tag::FNumber).filter(|v| *v > 0.0);
    meta.iso = uint(exif, Tag::PhotographicSensitivity).filter(|v| *v > 0);
    meta.focal_length = rational(exif, Tag::FocalLength).filter(|v| *v > 0.0);
    meta.focal_length_35mm = uint(exif, Tag::FocalLengthIn35mmFilm).filter(|v| *v > 0);
    meta.flash = uint(exif, Tag::Flash).map(|v| v & 1 == 1);

    if meta.width.is_none() {
        meta.width = uint(exif, Tag::PixelXDimension);
        meta.height = uint(exif, Tag::PixelYDimension);
    }
    // Orientations 5–8 are rotated by 90°: show the size as the viewer sees it.
    if uint(exif, Tag::Orientation).is_some_and(|o| (5..=8).contains(&o)) {
        std::mem::swap(&mut meta.width, &mut meta.height);
    }

    let lat = coordinate(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, "S");
    let lon = coordinate(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, "W");
    if let (Some(latitude), Some(longitude)) = (lat, lon) {
        // (0, 0) is what many devices write when they had no fix.
        let valid = latitude.abs() <= 90.0 && longitude.abs() <= 180.0 && (latitude, longitude) != (0.0, 0.0);
        if valid {
            let altitude = rational(exif, Tag::GPSAltitude).map(|a| {
                if uint(exif, Tag::GPSAltitudeRef) == Some(1) { -a } else { a }
            });
            meta.gps = Some(GpsPosition { latitude, longitude, altitude });
        }
    }
}

/// `2024:05:01 12:34:56` → `2024-05-01T12:34:56`.
fn exif_date(raw: &str) -> Option<String> {
    let (date, time) = raw.split_once(' ')?;
    let date = date.replace(':', "-");
    let ok = date.len() == 10
        && time.len() >= 8
        && date.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
        && !date.starts_with("0000");
    ok.then(|| format!("{date}T{}", &time[..8]))
}

#[cfg(test)]
mod tests {
    use super::exif_date;

    #[test]
    fn exif_dates_become_iso() {
        assert_eq!(exif_date("2024:05:01 12:34:56").as_deref(), Some("2024-05-01T12:34:56"));
        assert_eq!(exif_date("0000:00:00 00:00:00"), None);
        assert_eq!(exif_date("garbage"), None);
    }
}
