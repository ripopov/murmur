use super::{Failure, Format, Page, Result};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{LoadPdfError, Pdf},
    vello_cpu::color::palette::css::WHITE,
};

pub fn page(bytes: Vec<u8>, index: usize) -> Result<Page> {
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(_) => Failure::Locked,
        LoadPdfError::Invalid => Failure::Invalid,
    })?;
    let pages = pdf.pages();
    let mut output = Page::new(Format::Pdf, index, pages.len())?;
    let current = pages.get(index).ok_or(Failure::Range)?;
    let (width, height) = current.render_dimensions();
    if ![width, height]
        .into_iter()
        .all(|n| n.is_finite() && n > 0.0)
    {
        return Err(Failure::Invalid);
    }
    let scale = (1920.0 / width.max(height)).min(3.);
    if scale * width.min(height) < 1. {
        return Err(Failure::Limit);
    }
    let settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    let rendered = hayro::render(
        current,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &settings,
    );
    output.image(
        rendered.width(),
        rendered.height(),
        rendered.into_png().map_err(|_| Failure::Invalid)?,
    )?;
    Ok(output)
}
