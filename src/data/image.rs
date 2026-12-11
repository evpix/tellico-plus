// SPDX-License-Identifier: GPL-2.0-or-later
//! Image — port of src/images/image.h/cpp. Images live in the
//! collection's image store, referenced by id from field values.

use base64::Engine;

#[derive(Debug, Clone)]
pub struct Image {
    pub id: String,
    /// "png" | "jpeg" …
    pub format: String,
    pub width: i64,
    pub height: i64,
    /// decoded bytes
    pub data: Vec<u8>,
}

impl Image {
    pub fn from_base64(id: &str, format: &str, w: i64, h: i64, b64: &str) -> Image {
        let data = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .unwrap_or_default();
        Image {
            id: id.to_string(),
            format: format.to_string(),
            width: w,
            height: h,
            data,
        }
    }

    pub fn to_base64(&self) -> String {
        base64::engine::general_purpose::STANDARD.encode(&self.data)
    }

    /// Load from a file (for the image field editor).
    pub fn from_file(id: &str, path: &std::path::Path) -> Option<Image> {
        let data = std::fs::read(path).ok()?;
        let format = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_else(|| "png".into());
        let (w, h) = image::ImageReader::with_format(
            std::io::Cursor::new(&data),
            if format == "png" {
                image::ImageFormat::Png
            } else if format == "jpeg" || format == "jpg" {
                image::ImageFormat::Jpeg
            } else if format == "gif" {
                image::ImageFormat::Gif
            } else if format == "bmp" {
                image::ImageFormat::Bmp
            } else {
                image::ImageFormat::Png
            },
        )
        .decode()
        .ok()
        .map(|im| (im.width() as i64, im.height() as i64))
        .unwrap_or((0, 0));
        Some(Image {
            id: id.to_string(),
            format,
            width: w,
            height: h,
            data,
        })
    }

    pub fn byte_size(&self) -> usize {
        self.data.len()
    }
}

/// Image store of a document: id → image.
#[derive(Debug, Default)]
pub struct ImageStore {
    images: std::collections::HashMap<String, Image>,
}

impl ImageStore {
    pub fn new() -> ImageStore {
        ImageStore {
            images: std::collections::HashMap::new(),
        }
    }

    pub fn insert(&mut self, img: Image) {
        self.images.insert(img.id.clone(), img);
    }

    pub fn get(&self, id: &str) -> Option<&Image> {
        self.images.get(id)
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Image> {
        self.images.values()
    }
}
