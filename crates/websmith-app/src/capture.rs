//! Deterministic viewport capture for visual regression review.

use iced::window::Screenshot;
use std::path::Path;

pub fn save(path: &Path, shot: &Screenshot) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        shot.size.width,
        shot.size.height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&shot.bytes)?;
    writer.finish()?;
    Ok(())
}
