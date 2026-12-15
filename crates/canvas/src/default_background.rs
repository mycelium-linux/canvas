//! Static Undergrowth artwork, rendered once from fungOS' original kernel.
//! Kept outside the workspace protocol: explicit images/shaders still win.
use iced::widget::image::Handle;
use image::GenericImageView as _;
use std::sync::LazyLock;

const PNG: &[u8] = include_bytes!("../../../config/appearance/undergrowth.png");

/// Source dimensions of the bundled Undergrowth artwork. Kept beside the PNG
/// because a desk-wide multi-display background is sliced in source pixels.
pub const SOURCE_PX: [u32; 2] = [1600, 1000];

/// Decode once to RGBA instead of handing iced an encoded byte handle. The
/// encoded path decodes on a worker thread, leaving the first frame after a
/// cold start (or after the image cache has dropped it) transparent — which on
/// Studio exposes the desktop wallpaper. A 1600x1000 wallpaper is small enough
/// to decode synchronously once and upload in the frame that needs it.
pub fn handle() -> Handle {
    static IMAGE: LazyLock<Handle> = LazyLock::new(|| {
        let decoded = image::load_from_memory(PNG).expect("bundled Undergrowth wallpaper must decode");
        let rgba = decoded.into_rgba8();
        let (width, height) = rgba.dimensions();
        Handle::from_rgba(width, height, rgba.into_raw())
    });
    IMAGE.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_wallpaper_decodes_at_expected_dimensions() {
        let image = image::load_from_memory(PNG).expect("bundled wallpaper must decode");
        assert_eq!((image.width(), image.height()), (1600, 1000));
    }
}
