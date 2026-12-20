//! [`PdfEngine`] on `hayro`: pure Rust, CPU rendering.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::engine::{OpenError, PageBitmap, PageSize, PdfEngine, SharedEngine};
use super::fonts;

struct Bytes(Arc<[u8]>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

struct HayroEngine {
    pdf: Pdf,
    sizes: Vec<PageSize>,
    settings: InterpreterSettings,
    missing_fonts: Arc<AtomicBool>,
}

/// Parses `bytes`, trying `password` when the file is encrypted.
pub fn open(bytes: Arc<[u8]>, password: Option<&str>) -> Result<SharedEngine, OpenError> {
    let pdf = Pdf::new_with_password(Arc::new(Bytes(bytes)), password.unwrap_or("")).map_err(
        |error| match error {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => {
                if password.is_some_and(|p| !p.is_empty()) {
                    OpenError::WrongPassword
                } else {
                    OpenError::PasswordRequired
                }
            }
            LoadPdfError::Decryption(other) => OpenError::Unreadable(other.to_string()),
            LoadPdfError::Invalid => {
                OpenError::Unreadable("The file is damaged or not a PDF.".into())
            }
        },
    )?;
    let sizes: Vec<PageSize> = pdf
        .pages()
        .iter()
        .map(|page| {
            let (width, height) = page.render_dimensions();
            PageSize { width, height }
        })
        .collect();
    if sizes.is_empty() {
        return Err(OpenError::Unreadable("The document has no pages.".into()));
    }
    let missing_fonts = Arc::new(AtomicBool::new(false));
    let settings = InterpreterSettings {
        font_resolver: fonts::resolver(missing_fonts.clone()),
        ..Default::default()
    };
    Ok(Arc::new(HayroEngine {
        pdf,
        sizes,
        settings,
        missing_fonts,
    }))
}

impl PdfEngine for HayroEngine {
    fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    fn render_page(&self, index: usize, scale: f32) -> Result<PageBitmap, String> {
        let page = self
            .pdf
            .pages()
            .get(index)
            .ok_or_else(|| format!("page {} doesn't exist", index + 1))?;
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &self.settings,
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let (width, height) = (pixmap.width() as u32, pixmap.height() as u32);
        let mut bgra = pixmap.data_as_u8_slice().to_vec();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Ok(PageBitmap {
            width,
            height,
            bgra,
        })
    }

    fn missing_fonts(&self) -> bool {
        self.missing_fonts.load(Ordering::Relaxed)
    }
}
