//! Decodes an image and scales it down to the size it is shown at.

use fast_image_resize::Resizer;
use gpui::RenderImage;
use image::{
    DynamicImage, Frame, ImageDecoder, ImageError, ImageFormat, ImageReader, metadata::Orientation,
};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

/// Width and height in physical pixels.
pub type Pixels = (u32, u32);

/// Decoded size above which an image is refused instead of exhausting the memory.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Decodes the first frame of `path`, scaled down to fit into `area`. Smaller images keep their
/// size. Runs on a background thread; errors are short messages for the image panel.
pub fn load(path: &Path, area: Pixels) -> Result<Arc<RenderImage>, String> {
    // Decoders handle untrusted data; a panic in one must not take the application down.
    std::panic::catch_unwind(|| decode(path, area))
        .unwrap_or_else(|_| Err("Damaged image".to_owned()))
        .map(|image| Arc::new(RenderImage::new([Frame::new(image)])))
}

fn decode(path: &Path, area: Pixels) -> Result<image::RgbaImage, String> {
    if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("cr2")) {
        let (jpeg, orientation) =
            camera_jpeg(path).map_err(|err| describe(&ImageError::IoError(err)))?;
        let decoder = ImageReader::with_format(io::Cursor::new(jpeg), ImageFormat::Jpeg)
            .into_decoder()
            .map_err(|err| describe(&err))?;
        return render(decoder, orientation, area);
    }
    let reader = ImageReader::open(path).and_then(ImageReader::with_guessed_format);
    let mut decoder = reader
        .map_err(|err| describe(&ImageError::IoError(err)))?
        .into_decoder()
        .map_err(|err| describe(&err))?;
    // Cameras store rotated photos sideways; edited versions usually are upright already.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    render(decoder, orientation, area)
}

/// The JPEG in full size that Canon cameras store in every CR2 file next to the raw data, and how
/// it has to be turned. A CR2 file is a TIFF file whose first directory describes this JPEG.
fn camera_jpeg(path: &Path) -> io::Result<(Vec<u8>, Orientation)> {
    let mut file = File::open(path)?;
    let mut header = [0; 10];
    file.read_exact(&mut header)?;
    if !header.starts_with(b"II*\0") || !header.ends_with(b"CR") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let number = |bytes: &[u8]| bytes.iter().rev().fold(0, |sum, b| sum << 8 | u64::from(*b));

    file.seek(SeekFrom::Start(number(&header[4..8])))?;
    let mut count = [0; 2];
    file.read_exact(&mut count)?;
    let (mut start, mut length, mut orientation) = (0, 0, Orientation::NoTransforms);
    for _ in 0..number(&count) {
        // Tag, type, number of values, value.
        let mut entry = [0; 12];
        file.read_exact(&mut entry)?;
        match number(&entry[..2]) {
            0x111 => start = number(&entry[8..]),
            0x117 => length = number(&entry[8..]),
            0x112 => orientation = Orientation::from_exif(entry[8]).unwrap_or(orientation),
            _ => {}
        }
    }
    file.seek(SeekFrom::Start(start))?;
    let mut jpeg = Vec::new();
    file.take(length).read_to_end(&mut jpeg)?;
    Ok((jpeg, orientation))
}

fn render(
    decoder: impl ImageDecoder,
    orientation: Orientation,
    area: Pixels,
) -> Result<image::RgbaImage, String> {
    if decoder.total_bytes() > MAX_BYTES {
        return Err("Image is too large".to_owned());
    }
    let mut image = DynamicImage::from_decoder(decoder).map_err(|err| describe(&err))?;

    let turned = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let area = if turned { (area.1, area.0) } else { area };
    let size = (image.width(), image.height());
    if size.0 > area.0 || size.1 > area.1 {
        let (width, height) = fit(size, area);
        let mut scaled = DynamicImage::new(width, height, image.color());
        Resizer::new()
            .resize(&image, &mut scaled, None)
            .map_err(|err| format!("Cannot scale this image: {err}"))?;
        image = scaled;
    }
    image.apply_orientation(orientation);

    // GPUI expects BGRA.
    let mut pixels = image.into_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(pixels)
}

/// The largest size with the proportions of `size` that fits into `area`.
pub fn fit(size: Pixels, area: Pixels) -> Pixels {
    let scale = (f64::from(area.0) / f64::from(size.0)).min(f64::from(area.1) / f64::from(size.1));
    let side = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
    (side(size.0), side(size.1))
}

fn describe(error: &ImageError) -> String {
    match error {
        ImageError::IoError(err) => match err.kind() {
            io::ErrorKind::NotFound => "File no longer exists",
            io::ErrorKind::PermissionDenied => "No permission to read this file",
            io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => {
                "Damaged or incomplete image"
            }
            _ => return format!("Cannot read this file: {err}"),
        },
        ImageError::Unsupported(_) => "Unsupported image format",
        ImageError::Limits(_) => "Image is too large",
        _ => "Damaged or incomplete image",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba};
    use std::{fs, path::PathBuf};

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("image-compare-{}-{name}", std::process::id()))
    }

    fn load_bytes(name: &str, bytes: &[u8], area: Pixels) -> Result<image::RgbaImage, String> {
        let path = file(name);
        fs::write(&path, bytes).unwrap();
        let result = decode(&path, area);
        fs::remove_file(&path).unwrap();
        result
    }

    fn encode(size: Pixels, format: ImageFormat) -> Vec<u8> {
        let mut bytes = io::Cursor::new(Vec::new());
        let image = RgbImage::from_pixel(size.0, size.1, Rgb([200, 100, 0]));
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn decodes_every_format() {
        for (name, format) in [
            ("a.jpg", ImageFormat::Jpeg),
            ("a.png", ImageFormat::Png),
            ("a.webp", ImageFormat::WebP),
            ("a.gif", ImageFormat::Gif),
            ("a.bmp", ImageFormat::Bmp),
            ("wrong_extension.jpg", ImageFormat::Png),
        ] {
            let image = load_bytes(name, &encode((40, 20), format), (100, 100)).unwrap();
            assert_eq!(image.dimensions(), (40, 20), "{name}: small images keep their size");
            let Rgba([b, g, r, a]) = *image.get_pixel(5, 5);
            assert!(r > 180 && (80..120).contains(&g) && b < 30 && a == 255, "{name}: BGRA");
        }
    }

    #[test]
    fn scales_large_images_to_the_panel() {
        for (size, area, expected) in [
            ((800, 400), (100, 100), (100, 50)),
            ((400, 800), (100, 100), (50, 100)),
            ((3000, 10), (100, 100), (100, 1)),
        ] {
            let image = load_bytes("scale.png", &encode(size, ImageFormat::Png), area).unwrap();
            assert_eq!(image.dimensions(), expected);
        }
        assert_eq!(fit((10, 20), (100, 100)), (50, 100));
    }

    #[test]
    fn applies_camera_orientation() {
        // An EXIF block that contains only `Orientation = 6` (rotate by 90 degrees).
        let exif = b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut bytes = encode((400, 200), ImageFormat::Jpeg);
        bytes.splice(2..2, exif.iter().copied());
        let image = load_bytes("rotated.jpg", &bytes, (100, 100)).unwrap();
        assert_eq!(image.dimensions(), (50, 100));
    }

    #[test]
    fn shows_the_camera_jpeg_of_cr2_files() {
        let jpeg = encode((400, 200), ImageFormat::Jpeg);
        let mut cr2 = b"II*\0\x10\0\0\0CR\x02\0\0\0\0\0\x03\0".to_vec();
        for (tag, value) in [(0x111_u16, 58), (0x112, 6), (0x117, jpeg.len() as u32)] {
            cr2.extend(tag.to_le_bytes());
            cr2.extend([4, 0, 1, 0, 0, 0]);
            cr2.extend(value.to_le_bytes());
        }
        cr2.extend([0; 4]);
        cr2.extend(&jpeg);
        let image = load_bytes("photo.CR2", &cr2, (100, 100)).unwrap();
        assert_eq!(image.dimensions(), (50, 100), "turned as the file says");

        for damaged in [&cr2[..5], &cr2[..30], &cr2[..58], &jpeg[..]] {
            let error = load_bytes("damaged.cr2", damaged, (100, 100)).unwrap_err();
            assert_eq!(error, "Damaged or incomplete image");
        }
    }

    #[test]
    fn reports_errors() {
        let area = (100, 100);
        assert_eq!(decode(&file("missing.jpg"), area).unwrap_err(), "File no longer exists");
        let avif = b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf";
        assert_eq!(load_bytes("avif.jpg", avif, area).unwrap_err(), "Unsupported image format");
        for (name, bytes) in [("empty.jpg", &b""[..]), ("text.png", b"some text")] {
            assert_eq!(load_bytes(name, bytes, area).unwrap_err(), "Damaged or incomplete image");
        }
        // Only a header that announces 30000 x 30000 pixels.
        let mut huge = encode((1, 1), ImageFormat::Bmp);
        huge[18..26].copy_from_slice(&[0x30, 0x75, 0, 0, 0x30, 0x75, 0, 0]);
        assert_eq!(load_bytes("huge.bmp", &huge, area).unwrap_err(), "Image is too large");
        let png = encode((400, 400), ImageFormat::Png);
        let error = load_bytes("cut.png", &png[..png.len() / 2], area).unwrap_err();
        assert_eq!(error, "Damaged or incomplete image");
    }
}
