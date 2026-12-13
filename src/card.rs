use ab_glyph::{Font, FontRef, ScaleFont, point};
use anyhow::Result;
use image::{ImageFormat, RgbImage};
use std::{io::Cursor, sync::OnceLock};

fn background() -> &'static RgbImage {
    static BASE: OnceLock<RgbImage> = OnceLock::new();
    BASE.get_or_init(|| {
        image::load_from_memory(include_bytes!("../assets/alpine.png"))
            .expect("bundled background")
            .resize_exact(1200, 400, image::imageops::FilterType::Triangle)
            .into_rgb8()
    })
}

fn line(
    canvas: &mut RgbImage,
    font: &FontRef<'_>,
    text: &str,
    baseline: f32,
    size: f32,
    color: [u8; 3],
) {
    let scale = font.as_scaled(size);
    let width: f32 = text
        .chars()
        .map(|c| scale.h_advance(scale.glyph_id(c)))
        .sum();
    let scaled = font.as_scaled(size * (650. / width).min(1.));
    let mut x = 76.;
    for c in text.chars() {
        let mut glyph = scaled.scaled_glyph(c);
        glyph.position = point(x, baseline);
        x += scaled.h_advance(glyph.id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|dx, dy, a| {
                let Some(pixel) = canvas
                    .get_pixel_mut_checked(bounds.min.x as u32 + dx, bounds.min.y as u32 + dy)
                else {
                    return;
                };
                for (base, ink) in pixel.0.iter_mut().zip(color) {
                    *base = (*base as f32 * (1. - a) + ink as f32 * a).round() as u8;
                }
            });
        }
    }
}

pub fn render(name: &str) -> Result<Vec<u8>> {
    let mut canvas = background().clone();
    let font = FontRef::try_from_slice(include_bytes!("../assets/LiberationSans-Bold.ttf"))?;
    let mut title: String = name
        .chars()
        .filter(|c| !c.is_control() && font.glyph_id(*c).0 != 0)
        .take(16)
        .collect();
    if title.trim().is_empty() {
        title = "New member".into()
    } else if name.chars().count() > 16 {
        title.push('…')
    }
    line(&mut canvas, &font, "Welcome,", 158., 67., [160, 195, 255]);
    line(&mut canvas, &font, &title, 261., 111., [248, 250, 255]);
    let mut buf = Cursor::new(Vec::new());
    canvas.write_to(&mut buf, ImageFormat::Png)?;
    Ok(buf.into_inner())
}

#[test]
fn renders_valid_card_with_fallback() -> Result<()> {
    let png = render("🌿")?;
    let img = image::load_from_memory(&png)?;
    assert_eq!((img.width(), img.height()), (1200, 400));
    assert_ne!(png, render("Kyle")?);
    Ok(())
}
