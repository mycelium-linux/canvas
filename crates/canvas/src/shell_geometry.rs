//! Shared logical-pixel sizing for shell presentation and native hit targets.
pub const DOCK_HEIGHT: f32 = 88.0;
pub const DOCK_BOTTOM_MARGIN: f32 = 12.0;
pub const BAR_HEIGHT: f32 = 44.0;

/// The outer breathing room every shell surface keeps from a display edge.
pub fn outer_margin(viewport: [f32; 2]) -> f32 {
    (viewport[0].min(viewport[1]) * 0.03).clamp(12.0, 32.0)
}

/// A regular launcher sheet fits between the bar and the dock and keeps a
/// readable landscape aspect instead of stretching to the display.
pub fn launcher_size(viewport: [f32; 2], shell_top: f32, shell_bottom: f32) -> [f32; 2] {
    let margin = outer_margin(viewport);
    let available_width = (viewport[0] - margin * 2.0).max(1.0);
    let available_height = (viewport[1] - shell_top - shell_bottom - margin * 2.0).max(1.0);
    let portrait = viewport[1] > viewport[0];
    let ratio = if portrait { 1.28 } else { 1.42 };
    let mut width = (viewport[0] * 0.40)
        .clamp(480.0, 720.0)
        .min(available_width);
    // The 400px floor must not break the aspect band on portrait outputs
    // (480 wide at the 1.28 ratio is 375 tall, not 400).
    let preferred_height = (width / ratio).clamp(400.0_f32.min(width / 1.25), 580.0);
    let mut height = preferred_height.min(available_height);
    // A height-constrained output shrinks the sheet rather than stretching
    // it past the readable aspect band; margins always win.
    width = width.min(height * 1.8);
    if width / height < 1.25 {
        height = width / 1.25;
    }
    [width, height]
}

pub fn sheet_size(window_cycle: bool, count: usize, viewport: [f32; 2]) -> [f32; 2] {
    let width = if window_cycle {
        32.0 + count.clamp(1, 6) as f32 * 112.0
    } else {
        600.0
    };
    let height: f32 = if window_cycle { 152.0 } else { 440.0 };
    [
        width.min((viewport[0] - 32.0).max(1.0)),
        height.min((viewport[1] - 32.0).max(1.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_not_screen_size_drives_switcher() {
        assert_eq!(sheet_size(true, 1, [1408.0, 881.0]), [144.0, 152.0]);
        assert_eq!(sheet_size(true, 3, [3840.0, 2160.0]), [368.0, 152.0]);
        assert_eq!(sheet_size(true, 90, [3840.0, 2160.0]), [704.0, 152.0]);
    }
    #[test]
    fn small_outputs_are_bounded() {
        assert_eq!(sheet_size(true, 6, [320.0, 180.0]), [288.0, 148.0]);
        assert_eq!(sheet_size(false, 0, [1.0, 1.0]), [1.0, 1.0]);
    }
    #[test]
    fn launcher_keeps_aspect_and_margins_on_every_output() {
        for (viewport, top, bottom) in [
            ([1920.0, 1175.0], 44.0, DOCK_HEIGHT + DOCK_BOTTOM_MARGIN),
            ([1200.0, 1920.0], 44.0, DOCK_HEIGHT + DOCK_BOTTOM_MARGIN),
            ([1280.0, 720.0], 44.0, DOCK_HEIGHT + DOCK_BOTTOM_MARGIN),
        ] {
            let [width, height] = launcher_size(viewport, top, bottom);
            let margin = outer_margin(viewport);
            assert!(width <= viewport[0] - 2.0 * margin + 0.01);
            assert!(height <= viewport[1] - top - bottom - 2.0 * margin + 0.01);
            assert!(width / height >= 1.25 && width / height <= 1.8);
        }
    }
}
