//! Kition CAD file formats: DXF read/write, SVG, PNG and PDF export (plotting).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod dxf_ext;
mod dxf_image;
mod dxf_read;
mod dxf_write;
mod link_path;
mod loss;
pub mod pdf;
pub mod svg;

use kition_cad_doc::{Drawing, HVal, Space};
use kition_cad_geom::Bounds2;

pub use dxf_ext::property_text;
pub use loss::{Loss, list as list_losses};
pub use pdf::{PdfOptions, pdf, plot};

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("{0}")]
    Format(String),
    #[error("unsupported file type `{0}`")]
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, IoError>;

fn ext(name: &str) -> String {
    std::path::Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// A drawing and how it differs from the file it was read from.
#[derive(Debug)]
pub struct FileRead {
    pub drawing: Drawing,
    /// What the file holds and the drawing does not, or not for certain: a save over the file
    /// would lose it, so the drawing is not saved over it.
    pub unread: Vec<Loss>,
    /// What of the file a DXF written from any drawing goes without.
    pub not_kept: Vec<Loss>,
}

/// A drawing that is all its file holds.
impl From<Drawing> for FileRead {
    fn from(drawing: Drawing) -> Self {
        FileRead { drawing, unread: Vec::new(), not_kept: Vec::new() }
    }
}

/// Read a drawing; the format comes from the content (DXF ASCII/binary) or the name.
pub fn read(bytes: &[u8], name: &str) -> Result<Drawing> {
    read_file(bytes, name).map(|file| file.drawing)
}

/// [`read`], and how the drawing differs from the file.
pub fn read_file(bytes: &[u8], name: &str) -> Result<FileRead> {
    if kition_cad_dwg::is_dwg(bytes) {
        let dxf = kition_cad_dwg::dwg_to_dxf(bytes).map_err(IoError::Format)?;
        let mut read = dxf_read::read(&dxf).map_err(|e| IoError::Format(format!("{e} (in the DXF converted from this DWG)")))?;
        for (name, value) in &mut read.drawing.header.vars {
            if let HVal::Str(text) = value
                && drawing_property(name).is_some()
            {
                *text = kition_cad_dwg::property_from_dwg(text);
            }
        }
        // The objects and classes of that DXF are the converter's.
        return Ok(FileRead { not_kept: Vec::new(), ..read });
    }
    match ext(name).as_str() {
        "dxf" | "" => dxf_read::read(bytes),
        e if bytes.len() > 4 => dxf_read::read(bytes).map_err(|_| IoError::Unsupported(e.to_string())),
        e => Err(IoError::Unsupported(e.to_string())),
    }
}

/// Write a drawing in the format chosen by the name's extension. Images (PNG, SVG, PDF) show
/// model space fitted to its extents.
pub fn write(d: &Drawing, name: &str) -> Result<Vec<u8>> {
    write_framed(d, name, None)
}

/// Like [`write`], but image formats (PNG, SVG, PDF) show `window` (a model-space rectangle in
/// drawing units, centred and scaled to fit the image without distortion) instead of the
/// extents. Formats that are not images (DXF, DWG) ignore the window. The window is checked with
/// [`check_window`].
pub fn write_framed(d: &Drawing, name: &str, window: Option<Bounds2>) -> Result<Vec<u8>> {
    if let Some(w) = &window
        && is_image(name)
    {
        check_window(w)?;
    }
    match ext(name).as_str() {
        "dxf" | "" => Ok(dxf_write::write(d).into_bytes()),
        "dwg" => kition_cad_dwg::dxf_to_dwg_with(dxf_write::write_for_dwg(d).as_bytes(), &properties(d)).map_err(IoError::Format),
        "svg" => Ok(svg::export_window(d, &Space::Model, window).into_bytes()),
        "png" => png_framed(d, &Space::Model, 2400, 1600, window),
        "pdf" => pdf::pdf(d, &Space::Model, &PdfOptions { compress: true, window, ..PdfOptions::default() }),
        e => Err(IoError::Unsupported(e.to_string())),
    }
}

/// The drawing properties as [`dxf_write`] writes them.
fn properties(d: &Drawing) -> kition_cad_dwg::Properties {
    let own = dxf_write::SUMMARY_VARS.iter().filter_map(|name| Some((*name, dxf_ext::property_text(d.header.get(name)?)?)));
    kition_cad_dwg::Properties { own: own.collect(), custom: dxf_ext::custom_properties(&d.header) }
}

/// The header variable of the drawing property that `name` means, with or without its `$` and in any
/// case, or `None` for another variable. All of them are text ([`property_text`]).
pub fn drawing_property(name: &str) -> Option<String> {
    let name = name.trim().trim_start_matches('$').to_ascii_uppercase();
    (dxf_write::SUMMARY_VARS.contains(&name.as_str()) || dxf_ext::custom_property(&name).is_some()).then_some(name)
}

/// What a DWG written from `d` goes without of its drawing properties: how many bytes of which one, how
/// many custom ones, how many characters read back another way, and which hold a point.
pub fn properties_not_in_dwg(d: &Drawing) -> std::collections::BTreeMap<String, usize> {
    let mut lost = kition_cad_dwg::not_in_dwg(&properties(d));
    lost.extend(dxf_ext::properties_without_text(&d.header));
    lost
}

/// What a DXF written from `d` goes without of its drawing properties: those that hold a point.
pub fn properties_not_in_dxf(d: &Drawing) -> std::collections::BTreeMap<String, usize> {
    dxf_ext::properties_without_text(&d.header)
}

/// Whether `name` is written as an image (PNG, SVG, PDF), i.e. whether framing applies to it.
pub fn is_image(name: &str) -> bool {
    matches!(ext(name).as_str(), "png" | "svg" | "pdf")
}

/// Largest coordinate magnitude accepted in an export window.
pub const MAX_WINDOW_COORD: f64 = 1.0e12;

/// Validate an export window: finite corners within ±[`MAX_WINDOW_COORD`], and a width and height
/// that are positive and not vanishingly small next to the coordinates (at least 1e-9 of the
/// largest coordinate magnitude, and at least 1e-9 drawing units).
pub fn check_window(w: &Bounds2) -> Result<()> {
    let coords = [w.min.x, w.min.y, w.max.x, w.max.y];
    if coords.iter().any(|c| !c.is_finite()) {
        return Err(IoError::Format("export window: coordinates must be finite numbers".into()));
    }
    let mag = coords.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    if mag > MAX_WINDOW_COORD {
        return Err(IoError::Format(format!("export window: coordinates must lie within ±{MAX_WINDOW_COORD:e}")));
    }
    let min_side = mag.max(1.0) * 1e-9;
    let (width, height) = (w.max.x - w.min.x, w.max.y - w.min.y);
    if !(width >= min_side && height >= min_side) {
        return Err(IoError::Format(format!("export window: width and height must be positive (got {width} x {height})")));
    }
    Ok(())
}

/// Render a space to PNG, fitted to its extents.
pub fn png(d: &Drawing, space: &Space, width: u32, height: u32) -> Result<Vec<u8>> {
    png_framed(d, space, width, height, None)
}

/// Render a space to PNG showing `window` (centred, fitted without margin), or fitted to its
/// extents (5% margin) when `window` is `None`.
pub fn png_framed(d: &Drawing, space: &Space, width: u32, height: u32, window: Option<Bounds2>) -> Result<Vec<u8>> {
    let list = kition_cad_render::build(d, space, &kition_cad_render::Options::default());
    let view = png_view(&list.bounds, width, height, window);
    kition_cad_render::raster::render_png(&list, &view, &kition_cad_render::raster::RasterOptions::default())
        .ok_or_else(|| IoError::Format("render failed".into()))
}

/// The raster view a PNG export uses.
pub fn png_view(extents: &Bounds2, width: u32, height: u32, window: Option<Bounds2>) -> kition_cad_render::raster::View {
    match window {
        Some(w) => kition_cad_render::raster::View::fit(&w, width, height, 0.0),
        None => kition_cad_render::raster::View::fit(extents, width, height, 0.05),
    }
}

pub fn read_dxf(bytes: &[u8]) -> Result<Drawing> {
    dxf_read::read(bytes).map(|file| file.drawing)
}
pub fn write_dxf(d: &Drawing) -> String {
    dxf_write::write(d)
}

#[cfg(test)]
mod tests;
