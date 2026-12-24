//! [`PdfEngine`] on `hayro`: pure Rust, CPU rendering.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use hayro::hayro_interpret::{InterpreterCache, InterpreterSettings};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::engine::{OpenError, PageBitmap, PageSize, PageText, PdfEngine, SharedEngine};
use super::{fonts, hayro_text};

struct Bytes(Arc<[u8]>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Render threads per document (the view keeps two renders in flight).
const WORKERS: usize = 2;

struct Job {
    index: usize,
    scale: f32,
    reply: Sender<Result<PageBitmap, String>>,
}

struct TextJob {
    index: usize,
    reply: Sender<Result<PageText, String>>,
}

struct HayroEngine {
    sizes: Vec<PageSize>,
    jobs: Sender<Job>,
    text_jobs: Sender<TextJob>,
    missing_fonts: Arc<AtomicBool>,
}

/// One render thread. hayro's [`RenderCache`] (fonts, glyph outlines,
/// parsed resources) is shared by the pages of one document but is neither
/// `Send` nor `'static`, so each worker owns one for its lifetime and ends
/// when the engine, and with it the job channel, is dropped.
fn work(pdf: Arc<Pdf>, settings: Arc<InterpreterSettings>, jobs: Arc<Mutex<Receiver<Job>>>) {
    let cache = RenderCache::new();
    loop {
        let job = jobs.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(job) = job else {
            return;
        };
        let result = render(&pdf, &cache, &settings, job.index, job.scale);
        job.reply.send(result).ok();
    }
}

fn render<'a>(
    pdf: &'a Pdf,
    cache: &RenderCache<'a>,
    settings: &InterpreterSettings,
    index: usize,
    scale: f32,
) -> Result<PageBitmap, String> {
    let page = pdf
        .pages()
        .get(index)
        .ok_or_else(|| format!("page {} doesn't exist", index + 1))?;
    let pixmap = hayro::render(
        page,
        cache,
        settings,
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

/// The text thread: one per document, apart from the render threads so
/// find's page scan never delays the pages on screen. Owns its interpreter
/// cache (fonts and parsed resources) for the document's lifetime.
fn extract_text(pdf: Arc<Pdf>, settings: Arc<InterpreterSettings>, jobs: Receiver<TextJob>) {
    let cache = InterpreterCache::new();
    while let Ok(job) = jobs.recv() {
        let result = pdf
            .pages()
            .get(job.index)
            .ok_or_else(|| format!("page {} doesn't exist", job.index + 1))
            .and_then(|page| {
                // A page hayro can't interpret fails alone, not the thread.
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    hayro_text::extract(page, &cache, &settings)
                }))
                .map_err(|_| format!("page {} has unreadable text", job.index + 1))
            });
        job.reply.send(result).ok();
    }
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
    let (jobs, queue) = mpsc::channel();
    let queue = Arc::new(Mutex::new(queue));
    let (pdf, settings) = (Arc::new(pdf), Arc::new(settings));
    for _ in 0..WORKERS {
        let (pdf, settings, queue) = (pdf.clone(), settings.clone(), queue.clone());
        std::thread::Builder::new()
            .name("pdf-render".into())
            .spawn(move || work(pdf, settings, queue))
            .map_err(|e| OpenError::Unreadable(e.to_string()))?;
    }
    let (text_jobs, text_queue) = mpsc::channel();
    std::thread::Builder::new()
        .name("pdf-text".into())
        .spawn(move || extract_text(pdf, settings, text_queue))
        .map_err(|e| OpenError::Unreadable(e.to_string()))?;
    Ok(Arc::new(HayroEngine {
        sizes,
        jobs,
        text_jobs,
        missing_fonts,
    }))
}

impl PdfEngine for HayroEngine {
    fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    fn render_page(&self, index: usize, scale: f32) -> Result<PageBitmap, String> {
        let (reply, answer) = mpsc::channel();
        self.jobs
            .send(Job {
                index,
                scale,
                reply,
            })
            .map_err(|_| "the renderer stopped".to_string())?;
        answer
            .recv()
            .map_err(|_| "the renderer stopped".to_string())?
    }

    fn missing_fonts(&self) -> bool {
        self.missing_fonts.load(Ordering::Relaxed)
    }

    fn extract_text(&self, index: usize) -> Result<PageText, String> {
        let (reply, answer) = mpsc::channel();
        self.text_jobs
            .send(TextJob { index, reply })
            .map_err(|_| "text extraction stopped".to_string())?;
        answer
            .recv()
            .map_err(|_| "text extraction stopped".to_string())?
    }
}
