//! The library's files, under `storage/app/media`, which no public directory or disk holds. An
//! original is in a directory of its own that nothing served is ever read from. A file is written
//! whole under another name and renamed, so no reader and no second writer sees part of one.

use std::fs;
use std::io::{self, Cursor};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use image::codecs::avif::AvifEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgba};

use super::size::{Format, Size};

/// 1 to 10, the fastest last.
const AVIF_SPEED: u8 = 6;
const AVIF_QUALITY: u8 = 60;
const WEBP_QUALITY: f32 = 80.0;

#[derive(Clone, Copy, Debug)]
pub enum Store {
    Originals,
    Documents,
    Copies,
}

/// Where a file of the store is. `name` is one the library computed, never one a request gave.
pub fn path(store: Store, name: &str) -> PathBuf {
    let directory = match store {
        Store::Originals => "originals",
        Store::Documents => "documents",
        Store::Copies => "copies",
    };

    laravel::config()
        .app
        .storage_path("app/media")
        .join(directory)
        .join(name)
}

pub fn write(store: Store, name: &str, bytes: &[u8]) -> io::Result<()> {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);

    let path = path(store, name);
    let unfinished = path.with_file_name(format!(
        ".{}-{}",
        std::process::id(),
        WRITTEN.fetch_add(1, Ordering::Relaxed)
    ));

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }

    fs::write(&unfinished, bytes)?;
    fs::rename(&unfinished, path)
}

/// The image the right way up, as its EXIF orientation says.
pub fn decode(bytes: &[u8]) -> laravel::Result<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);

    Ok(image)
}

/// A copy to be made: its name, and what it is made as.
pub struct Wanted {
    pub size: Size,
    pub format: Format,
    pub name: String,
}

/// Writes each copy from the upright original, re-encoded from its pixels alone, so it holds none of
/// the original's metadata.
pub fn write_copies(image: &DynamicImage, focal: (u32, u32), wanted: &[Wanted]) -> laravel::Result<()> {
    for copy in wanted {
        let region = copy.size.region((image.width(), image.height()), focal);
        let (width, height) = copy.size.output(&region);
        let cut = image.crop_imm(region.x, region.y, region.width, region.height);
        let scaled = if (width, height) == (region.width, region.height) {
            cut
        } else {
            resize(cut, width, height)
        };

        write(Store::Copies, &copy.name, &encode(scaled, copy.format)?)?;
    }

    Ok(())
}

/// Scales with colour weighted by opacity, so what a transparent pixel hides stays out of its
/// neighbours. `resize_exact` alone mixes it in.
pub fn resize(image: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if !image.color().has_alpha() {
        return image.resize_exact(width, height, FilterType::Lanczos3);
    }

    let straight = image.into_rgba8();
    // 16 bits hold each colour times its alpha exactly.
    let weighted = ImageBuffer::from_fn(straight.width(), straight.height(), |x, y| {
        let [red, green, blue, alpha] = straight.get_pixel(x, y).0.map(u16::from);

        Rgba([red * alpha, green * alpha, blue * alpha, alpha * 255])
    });
    let scaled = DynamicImage::ImageRgba16(weighted)
        .resize_exact(width, height, FilterType::Lanczos3)
        .into_rgba16();

    DynamicImage::ImageRgba8(ImageBuffer::from_fn(width, height, |x, y| {
        let [red, green, blue, alpha] = scaled.get_pixel(x, y).0.map(u32::from);
        let channel = |weighted: u32| {
            (weighted * 255 + alpha / 2)
                .checked_div(alpha)
                .map_or(0, |value| value.min(255) as u8)
        };

        Rgba([
            channel(red),
            channel(green),
            channel(blue),
            ((alpha + 127) / 255).min(255) as u8,
        ])
    }))
}

fn encode(image: DynamicImage, format: Format) -> laravel::Result<Vec<u8>> {
    // Both encoders take 8 bits a channel.
    let image = if image.color().has_alpha() {
        DynamicImage::ImageRgba8(image.into_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.into_rgb8())
    };
    let (width, height) = (image.width(), image.height());

    match format {
        Format::Avif => {
            let mut bytes = Vec::new();
            image.write_with_encoder(AvifEncoder::new_with_speed_quality(
                &mut bytes,
                AVIF_SPEED,
                AVIF_QUALITY,
            ))?;

            Ok(bytes)
        }
        Format::Webp => {
            let encoder = match &image {
                DynamicImage::ImageRgba8(pixels) => webp::Encoder::from_rgba(pixels, width, height),
                _ => webp::Encoder::from_rgb(image.as_bytes(), width, height),
            };
            let encoded = encoder
                .encode_simple(false, WEBP_QUALITY)
                .map_err(|error| laravel::Error::msg(format!("WebP refused the image: {error:?}")))?;

            Ok(encoded.to_vec())
        }
    }
}
