//! Self-contained test cards. No credentials, filesystem inputs or Immich client.
use cairo::{Context, Format, ImageSurface};
use immich_swipe::immich::{Asset, Result};
use tempfile::NamedTempFile;

const CARDS: [(&str, [u32; 5]); 3] = [
    (
        "demo_first",
        [0xf6a26b, 0xffe6aa, 0xb85753, 0x6a364a, 0x292a43],
    ),
    (
        "demo_second",
        [0x9de4d9, 0xfff0b5, 0x38afa9, 0x197881, 0x103953],
    ),
    (
        "demo_third",
        [0xa696e7, 0xf6deff, 0x7967bc, 0x484087, 0x231e50],
    ),
];

pub fn samples() -> Vec<Asset> {
    CARDS
        .iter()
        .enumerate()
        .rev()
        .map(|(n, (title, _))| Asset::sample(n, immich_swipe::i18n::tr(title)))
        .collect()
}

fn color(cr: &Context, rgb: u32) {
    let c = |shift: u32| ((rgb >> shift) & 255) as f64 / 255.;
    cr.set_source_rgb(c(16), c(8), c(0));
}

pub fn render(asset: &Asset) -> Result<NamedTempFile> {
    let error = "demo_error";
    let n = asset
        .id
        .strip_prefix("demo-")
        .and_then(|id| id.parse::<usize>().ok())
        .ok_or(error)?;
    let (_, palette) = CARDS.get(n).ok_or(error)?;
    let surface = ImageSurface::create(Format::Rgb24, 960, 600).map_err(|_| error)?;
    let cr = Context::new(&surface).map_err(|_| error)?;
    color(&cr, palette[0]);
    cr.paint().map_err(|_| error)?;
    color(&cr, palette[1]);
    cr.arc(690. - n as f64 * 158., 204., 98., 0., std::f64::consts::TAU);
    cr.fill().map_err(|_| error)?;
    for (i, tint) in palette[2..].iter().enumerate() {
        color(&cr, *tint);
        cr.move_to(0., 600.);
        for x in 0..=960 {
            let phase = x as f64 / 123. + n as f64 * 1.6 + i as f64 * 2.;
            let y = 315. + i as f64 * 85. + phase.sin() * 48. + (phase * 2.7).cos() * 13.;
            cr.line_to(x as f64, y);
        }
        cr.line_to(960., 600.);
        cr.close_path();
        cr.fill().map_err(|_| error)?;
    }
    let mut file = NamedTempFile::new().map_err(|_| error)?;
    surface
        .write_to_png(file.as_file_mut())
        .map_err(|_| error)?;
    Ok(file)
}
