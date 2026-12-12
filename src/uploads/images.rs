use super::*;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;
use tokio::sync::Semaphore;

static DECODERS: Semaphore = Semaphore::const_new(2);

pub struct Preview {
    pub mime: &'static str,
    pub width: i64,
    pub height: i64,
    pub thumbnail: Vec<u8>,
}

pub async fn decode(path: PathBuf, megapixels: i64) -> DomainResult<Preview> {
    let slot = DECODERS.acquire().await.map_err(DomainError::internal)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let invalid = |_| {
            DomainError::unprocessable("invalid_image", "Use a valid JPEG, PNG, GIF or WebP image")
        };
        let mut reader = ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(DomainError::internal)?;
        let mime = match reader.format() {
            Some(ImageFormat::Jpeg) => "image/jpeg",
            Some(ImageFormat::Png) => "image/png",
            Some(ImageFormat::WebP) => "image/webp",
            Some(ImageFormat::Gif) => "image/gif",
            _ => {
                return Err(DomainError::unprocessable(
                    "unsupported_image",
                    "Use JPEG, PNG, GIF or WebP",
                ))
            }
        };
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(512 * 1024 * 1024);
        limits.max_image_width = Some(65535);
        limits.max_image_height = Some(65535);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(invalid)?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || i64::from(w) * i64::from(h) > megapixels * 1_000_000 {
            return Err(DomainError::payload_too_large(
                "image_dimensions",
                "Image dimensions exceed the site limit",
            ));
        }
        let orientation = decoder.orientation().map_err(invalid)?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(invalid)?;
        image.apply_orientation(orientation);
        let mut buffer = Cursor::new(Vec::new());
        image
            .thumbnail(384, 384)
            .to_rgba8()
            .write_to(&mut buffer, ImageFormat::Png)
            .map_err(DomainError::internal)?;
        Ok(Preview {
            mime,
            width: image.width().into(),
            height: image.height().into(),
            thumbnail: buffer.into_inner(),
        })
    })
    .await
    .map_err(DomainError::internal)?
}
