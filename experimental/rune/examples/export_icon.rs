//! Reproduce the Windows PNG from Webryft's original vector using Rune's SVG renderer.
fn main() {
    let (width, height, rgba) = rune::image::svg_rgba(
        include_bytes!("../../../assets/icons/webryft/brand.svg"),
        256,
    )
    .expect("Original Webryft SVG");
    let frame = rune::FramePixels {
        width,
        height,
        rgba: rgba.into(),
        scale: 1.0,
    };
    let destination =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/webryft/app.png");
    std::fs::write(destination, frame.to_png().expect("PNG encoding"))
        .expect("Write application icon");
}
