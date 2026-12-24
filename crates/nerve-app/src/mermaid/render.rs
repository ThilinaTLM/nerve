//! Mermaid source → SVG with merman, themed from the app's colours, with
//! label widths measured by the [`SvgRenderer`] that later rasterizes the
//! SVG, so the boxes fit the drawn text.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow};
use gpui::{AssetSource, Hsla, Rgba, SharedString, SvgRenderer, SvgTextFont};
use merman::svg::{
    DeterministicTextMeasurer, MeasurementProfileId, RenderEnvironment, SvgOutputProfile,
    SvgPipeline, TextMeasurementPolicy, TextMeasurementProfile, TextMeasurementProfileIdentity,
    TextStyle,
};
use merman::theme::{Appearance, ThemeCompiler, ThemeSelection};
use nerve_ui::style::FONT_SANS;
use nerve_ui::theme::Theme;

/// The colours and font of rendered diagrams, from the app theme (the web's
/// `mermaidThemeVariables`: neutral nodes, accent for highlights).
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramTheme {
    pub dark: bool,
    pub canvas: Hsla,
    pub surface: Hsla,
    pub container: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub accent: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

impl DiagramTheme {
    pub fn of(theme: &Theme) -> Self {
        let c = &theme.colors;
        let dark = theme.id.is_dark();
        let canvas = c.surface.editor;
        let text = c.text.default;
        // The web lifts nodes and borders towards the foreground in dark
        // themes so they read on the canvas.
        let lift = |color: Hsla, amount: f32| {
            if dark {
                mix(color, text, amount)
            } else {
                color
            }
        };
        Self {
            dark,
            canvas,
            surface: lift(c.surface.card, 0.1),
            container: c.surface.well,
            border: lift(c.border.default, 0.3),
            text,
            accent: c.text.accent,
            warning: c.warning.fg,
            danger: c.destructive.fg,
        }
    }

    fn selection(&self) -> Result<ThemeSelection> {
        let appearance = if self.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        let hex = |color: Hsla| hex_over(color, self.canvas);
        let document = serde_json::json!({
            "schema_version": 2,
            "seed": {
                "canvas": hex(self.canvas),
                "surface": hex(self.surface),
                "ink": hex(self.text),
                "accent": hex(self.accent),
                "warn": hex(self.warning),
                "danger": hex(self.danger),
            },
            "roles": {
                "surface.node": hex(self.surface),
                "surface.container": hex(self.container),
                "stroke.border": hex(self.border),
                "text.primary": hex(self.text),
            },
            "typography": {
                "sans": [FONT_SANS, "sans-serif"],
                "code_family": "sans",
            },
            "appearances": { (appearance.as_str()): {} },
        });
        let theme = ThemeCompiler::new()
            .with_auto_fix_contrast(true)
            .compile(&serde_json::from_value(document)?, Some(appearance))?;
        Ok(ThemeSelection::compiled(theme))
    }
}

/// Renders `source` to an SVG string. Errors carry merman's parse message.
pub fn render_svg(source: &str, theme: &DiagramTheme, svg: &SvgRenderer) -> Result<String> {
    let control = merman::OperationControl::new();
    let measurer = Arc::new(LabelMeasurer {
        svg: svg.clone(),
        widths: Mutex::new(Widths::default()),
        error: OnceLock::new(),
        control: control.clone(),
    });
    let text = DeterministicTextMeasurer::default().with_width_callback({
        let measurer = measurer.clone();
        move |text, style| measurer.width(text, style)
    });
    let profile = TextMeasurementProfile::new(
        TextMeasurementProfileIdentity::new(MeasurementProfileId::new("nerve.svg-renderer")?, "1")?,
        text,
    );
    let request = merman::SvgRequest {
        environment: merman::SvgEnvironment::deterministic()
            .with_text_measurement_policy(TextMeasurementPolicy::uniform(profile)),
        ..merman::SvgRequest::default()
    }
    .with_native_theme(theme.selection()?);
    let output =
        merman::Renderer::new().render(merman::RenderRequest::svg(source, control, request));
    if let Some(error) = measurer.error.get() {
        return Err(anyhow!("could not measure the diagram's text: {error}"));
    }
    match output.map_err(|e| anyhow!("{e}"))? {
        // The parity emitter writes CSS for browsers. The rasterizer skips
        // some of its selectors, which would fill hollow UML arrows, so the
        // styles are resolved here. Not requested up front, because that would
        // turn off the compact emitter for every diagram.
        merman::RenderOutput::Svg(Some(svg))
            if svg.output_profile() == SvgOutputProfile::MermaidV12Parity =>
        {
            let session = RenderEnvironment::deterministic().begin_session()?;
            Ok(svg.into_processed_with_pipeline(&SvgPipeline::resvg_safe(), &session)?)
        }
        merman::RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_string()),
        _ => Err(anyhow!("no Mermaid diagram found")),
    }
}

/// Text measured per diagram, bounded so a huge diagram fails instead of
/// stalling its render thread.
const MEASUREMENT_BUDGET: usize = 2 << 20;

#[derive(Default)]
struct Widths {
    by_font: HashMap<(String, u32, String, String), HashMap<String, f64>>,
    spent: usize,
}

struct LabelMeasurer {
    svg: SvgRenderer,
    widths: Mutex<Widths>,
    error: OnceLock<String>,
    control: merman::OperationControl,
}

impl LabelMeasurer {
    fn width(&self, text: &str, style: &TextStyle) -> f64 {
        if self.error.get().is_some() {
            return 0.;
        }
        let font = SvgTextFont {
            family: style
                .font_family
                .as_deref()
                .filter(|f| !f.is_empty())
                .unwrap_or(FONT_SANS),
            size: style.font_size as f32,
            weight: style.font_weight.as_deref().unwrap_or("normal"),
            style: style.font_style.as_deref().unwrap_or("normal"),
        };
        let mut widths = self.widths.lock().unwrap_or_else(PoisonError::into_inner);
        let Widths { by_font, spent } = &mut *widths;
        let cache = by_font
            .entry((
                font.family.to_owned(),
                font.size.to_bits(),
                font.weight.to_owned(),
                font.style.to_owned(),
            ))
            .or_default();
        if let Some(width) = cache.get(text) {
            return *width;
        }
        *spent += 64 + text.len() + text.len().saturating_mul(text.len()) / 4096;
        if *spent > MEASUREMENT_BUDGET {
            return self.fail("the diagram has too much text".into());
        }
        match self.svg.measure_text_width(text, &font) {
            Ok(width) => {
                cache.insert(text.to_owned(), f64::from(width));
                f64::from(width)
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn fail(&self, error: String) -> f64 {
        self.error.get_or_init(|| error);
        self.control.cancel();
        0.
    }
}

/// The fonts diagrams are drawn in. gpui's [`SvgRenderer`] adds system fonts
/// plus two bundled faces it loads by fixed path from its asset source; this
/// source answers those paths with the app's sans and mono faces.
struct DiagramFonts;

impl AssetSource for DiagramFonts {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf" => Some(Cow::Borrowed(include_bytes!(
                "../../../../assets/fonts/Outfit-Regular.ttf"
            ))),
            "fonts/lilex/Lilex-Regular.ttf" => Some(Cow::Borrowed(include_bytes!(
                "../../../../assets/fonts/Iosevka-Regular.ttf"
            ))),
            _ => None,
        })
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn diagram_svg_renderer() -> SvgRenderer {
    SvgRenderer::new(Arc::new(DiagramFonts))
}

fn mix(a: Hsla, b: Hsla, amount: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let lerp = |x: f32, y: f32| x + (y - x) * amount;
    Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    }
    .into()
}

/// `#rrggbb` of `color` composited over `under` (merman wants opaque colours).
fn hex_over(color: Hsla, under: Hsla) -> String {
    let (c, u): (Rgba, Rgba) = (color.into(), under.into());
    let channel = |x: f32, y: f32| {
        let v = x * c.a + y * (1. - c.a);
        (v.clamp(0., 1.) * 255.).round() as u8
    };
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(c.r, u.r),
        channel(c.g, u.g),
        channel(c.b, u.b)
    )
}

/// Keeps an error to a line for the UI.
pub fn error_summary(error: &anyhow::Error) -> SharedString {
    let text = format!("{error:#}");
    text.lines().next().unwrap_or("").trim().to_string().into()
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
