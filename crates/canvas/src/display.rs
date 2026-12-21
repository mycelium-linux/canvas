//! Renderer-neutral display targeting and virtual desktop projection.

use crate::{
    NormalizedRect,
    interaction::{LogicalPoint, LogicalRect},
};
use canvas_core::layout::Rect;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_DISPLAYS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayInfo {
    pub id: String,
    pub name: String,
    pub frame: Rect,
    /// The part of `frame` a normal window may use: the Dock and menu bar are
    /// already removed. This is host geometry, not part of the wire snapshot;
    /// older control clients can keep decoding the same message.
    #[serde(skip)]
    pub visible_frame: Option<Rect>,
    pub primary: bool,
}

impl DisplayInfo {
    /// The display area maximize is allowed to fill.
    pub fn usable_frame(&self) -> Rect {
        self.visible_frame.unwrap_or(self.frame)
    }
}

/// The OS primary display among the displays Canvas is actually on.
///
/// `primary` is the host's own designation (AppKit screen 0 on macOS), never
/// "leftmost" or "nearest the middle of the combined desk": with two equal
/// displays the combined centre is the seam between them, so anything centred
/// on the desk — a shader bullseye, a cover image's focal point, a centred
/// overlay — lands half on each screen. Centring on the primary display
/// instead keeps the focal point on one physical screen.
///
/// Falls back to the first selected display when the inventory carries no
/// primary flag (virtual topologies, older control clients), then to the
/// primary/first display overall, so callers always get a focal frame when
/// any display exists.
pub fn primary_display<'a>(
    displays: &'a [DisplayInfo],
    selected_ids: &[String],
) -> Option<&'a DisplayInfo> {
    let selected = |display: &&DisplayInfo| selected_ids.iter().any(|id| id == &display.id);
    displays
        .iter()
        .filter(selected)
        .find(|display| display.primary)
        .or_else(|| displays.iter().find(selected))
        .or_else(|| displays.iter().find(|display| display.primary))
        .or_else(|| displays.first())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "mcp", derive(schemars::JsonSchema))]
pub enum DisplayTarget {
    #[default]
    All,
    Exact {
        display_ids: Vec<String>,
    },
    /// One-based displays ordered left-to-right, then top-to-bottom. `0` means all.
    Ordinals {
        ordinals: Vec<usize>,
    },
}

/// A coarse, deterministic destination inside one physical display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "mcp", derive(schemars::JsonSchema))]
pub enum DisplayRegion {
    Full,
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

impl DisplayRegion {
    pub fn normalized_bounds(
        self,
        display: Rect,
        desktop: Rect,
        margin: u16,
    ) -> Result<NormalizedRect, String> {
        let margin = f64::from(margin);
        let width = f64::from(display.width);
        let height = f64::from(display.height);
        if margin * 2.0 >= width || margin * 2.0 >= height {
            return Err("display placement margin leaves no usable area".into());
        }
        let (x, y, region_width, region_height) = match self {
            Self::Full => (margin, margin, width - margin * 2.0, height - margin * 2.0),
            Self::Left => (
                margin,
                margin,
                width * 0.5 - margin * 1.5,
                height - margin * 2.0,
            ),
            Self::Right => (
                width * 0.5 + margin * 0.5,
                margin,
                width * 0.5 - margin * 1.5,
                height - margin * 2.0,
            ),
            Self::Top => (
                margin,
                margin,
                width - margin * 2.0,
                height * 0.5 - margin * 1.5,
            ),
            Self::Bottom => (
                margin,
                height * 0.5 + margin * 0.5,
                width - margin * 2.0,
                height * 0.5 - margin * 1.5,
            ),
            Self::Center => (width * 0.15, height * 0.12, width * 0.7, height * 0.76),
        };
        if region_width <= 0.0 || region_height <= 0.0 {
            return Err("display placement region is too small for its margin".into());
        }
        let desktop_width = f64::from(desktop.width.max(1));
        let desktop_height = f64::from(desktop.height.max(1));
        Ok(NormalizedRect {
            x: ((f64::from(display.x - desktop.x) + x) / desktop_width) as f32,
            y: ((f64::from(display.y - desktop.y) + y) / desktop_height) as f32,
            width: (region_width / desktop_width) as f32,
            height: (region_height / desktop_height) as f32,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDisplayTarget {
    pub display_ids: Vec<String>,
    pub frame: Rect,
}

#[derive(Debug, Clone)]
pub struct DisplayTopology {
    displays: BTreeMap<String, DisplayInfo>,
}

impl DisplayTopology {
    pub fn new(displays: Vec<DisplayInfo>) -> Result<Self, String> {
        if displays.is_empty() || displays.len() > MAX_DISPLAYS {
            return Err(format!(
                "display inventory must contain 1-{MAX_DISPLAYS} displays"
            ));
        }
        let mut by_id = BTreeMap::new();
        for display in displays {
            validate_display(&display)?;
            if by_id.insert(display.id.clone(), display).is_some() {
                return Err("display inventory contains duplicate IDs".into());
            }
        }
        Ok(Self { displays: by_id })
    }

    pub fn displays(&self) -> impl Iterator<Item = &DisplayInfo> {
        self.displays.values()
    }

    pub fn resolve(&self, target: &DisplayTarget) -> Result<ResolvedDisplayTarget, String> {
        let ids = match target {
            DisplayTarget::All => self.displays.keys().cloned().collect::<Vec<_>>(),
            DisplayTarget::Exact { display_ids } => {
                if display_ids.is_empty() || display_ids.len() > MAX_DISPLAYS {
                    return Err(format!("display target must contain 1-{MAX_DISPLAYS} IDs"));
                }
                let mut seen = BTreeSet::new();
                for id in display_ids {
                    if !seen.insert(id.as_str()) {
                        return Err("display target contains duplicate IDs".into());
                    }
                    if !self.displays.contains_key(id) {
                        return Err(format!("display target is disconnected or unknown: {id}"));
                    }
                }
                display_ids.clone()
            }
            DisplayTarget::Ordinals { ordinals } => {
                if ordinals.is_empty() || ordinals.len() > MAX_DISPLAYS {
                    return Err(format!(
                        "display ordinals must contain 1-{MAX_DISPLAYS} values"
                    ));
                }
                if ordinals == &[0] {
                    self.displays.keys().cloned().collect::<Vec<_>>()
                } else {
                    if ordinals.contains(&0) {
                        return Err("display ordinal 0 must be used alone".into());
                    }
                    let mut ordered = self.displays.values().collect::<Vec<_>>();
                    ordered.sort_by_key(|display| (display.frame.x, display.frame.y));
                    let mut seen = BTreeSet::new();
                    let mut ids = Vec::with_capacity(ordinals.len());
                    for ordinal in ordinals {
                        if !seen.insert(*ordinal) {
                            return Err("display target contains duplicate ordinals".into());
                        }
                        let display = ordered.get(ordinal - 1).ok_or_else(|| {
                            format!("display ordinal {ordinal} is disconnected or unknown")
                        })?;
                        ids.push(display.id.clone());
                    }
                    ids
                }
            }
        };
        let selected = ids.iter().map(|id| &self.displays[id]).collect::<Vec<_>>();
        Ok(ResolvedDisplayTarget {
            frame: bounding_frame(selected.iter().map(|display| display.frame))?,
            display_ids: ids,
        })
    }

    pub fn get(&self, id: &str) -> Option<&DisplayInfo> {
        self.displays.get(id)
    }
}

impl ResolvedDisplayTarget {
    pub fn viewport_origin(&self, display: &DisplayInfo) -> LogicalPoint {
        LogicalPoint {
            x: f64::from(display.frame.x - self.frame.x),
            y: f64::from(display.frame.y - self.frame.y),
        }
    }

    pub fn to_virtual(&self, display: &DisplayInfo, local: LogicalPoint) -> LogicalPoint {
        let origin = self.viewport_origin(display);
        LogicalPoint {
            x: local.x + origin.x,
            y: local.y + origin.y,
        }
    }

    pub fn to_local(&self, display: &DisplayInfo, bounds: LogicalRect) -> LogicalRect {
        let origin = self.viewport_origin(display);
        LogicalRect {
            x: bounds.x - origin.x,
            y: bounds.y - origin.y,
            ..bounds
        }
    }
}

/// A source-pixel region of a desk-wide image that one display window shows.
///
/// Canvas draws one background across the whole occupied desktop, not one copy
/// per display. With `ContentFit::Cover`, each window must therefore show the
/// slice of that single image that falls under it. Cropping in source pixels
/// (rather than re-fitting the image to each window) is what keeps a photograph
/// or the bundled Undergrowth artwork continuous across a monitor seam instead
/// of restarting on every screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Compute the source-pixel slice of a `Cover`-fitted desk image seen through
/// `viewport` (a display frame in desktop coordinates).
///
/// Returns `None` when the image or desk is empty, or when the viewport lies
/// entirely outside the desk. Adjacent viewports share an edge, and both sides
/// round that shared edge with the same expression, so their crops abut exactly:
/// no diagonal gap and no double-painted column at a display seam.
pub fn cover_desk_crop(source_px: [u32; 2], desk: Rect, viewport: Rect) -> Option<SourceCrop> {
    cover_focal_crop(source_px, desk, desk, viewport)
}

/// Like [`cover_desk_crop`], but the image's centre is anchored to the centre
/// of `focal` (the primary display) instead of the centre of the combined
/// desk. With two equal displays the desk centre is the seam, so a centred
/// subject — rings, a mark, a face — was split across both screens.
///
/// The image is scaled up just enough that, centred on `focal`, it still
/// covers the whole desk, so adjacent viewports keep abutting exactly and no
/// viewport falls off the image edge. When `focal` is the desk this is
/// exactly the old desk-centred cover.
pub fn cover_focal_crop(
    source_px: [u32; 2],
    desk: Rect,
    focal: Rect,
    viewport: Rect,
) -> Option<SourceCrop> {
    let source_width = f64::from(source_px[0]);
    let source_height = f64::from(source_px[1]);
    if source_width <= 0.0
        || source_height <= 0.0
        || desk.width == 0
        || desk.height == 0
        || focal.width == 0
        || focal.height == 0
        || viewport.width == 0
        || viewport.height == 0
    {
        return None;
    }

    // Desk-space centre the image is centred on, and the span around it the
    // rendered image must cover so every part of the desk has image under it.
    let centre_x = f64::from(focal.x) + f64::from(focal.width) / 2.0;
    let centre_y = f64::from(focal.y) + f64::from(focal.height) / 2.0;
    let desk_left = f64::from(desk.x);
    let desk_top = f64::from(desk.y);
    let desk_right = desk_left + f64::from(desk.width);
    let desk_bottom = desk_top + f64::from(desk.height);
    let needed_width = 2.0 * (centre_x - desk_left).max(desk_right - centre_x);
    let needed_height = 2.0 * (centre_y - desk_top).max(desk_bottom - centre_y);

    // Cover folds the image uniformly until it covers that span, then the
    // focal centre and the image centre coincide.
    let scale = (needed_width / source_width).max(needed_height / source_height);
    let rendered_width = source_width * scale;
    let rendered_height = source_height * scale;
    let offset_x = centre_x - desk_left - rendered_width / 2.0;
    let offset_y = centre_y - desk_top - rendered_height / 2.0;

    let left = (f64::from(viewport.x - desk.x) - offset_x) / scale;
    let top = (f64::from(viewport.y - desk.y) - offset_y) / scale;
    let right = (f64::from(viewport.x - desk.x) + f64::from(viewport.width) - offset_x) / scale;
    let bottom = (f64::from(viewport.y - desk.y) + f64::from(viewport.height) - offset_y) / scale;

    let x0 = left.round().clamp(0.0, source_width);
    let y0 = top.round().clamp(0.0, source_height);
    let x1 = right.round().clamp(0.0, source_width);
    let y1 = bottom.round().clamp(0.0, source_height);
    let width = x1 - x0;
    let height = y1 - y0;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(SourceCrop {
        x: x0 as u32,
        y: y0 as u32,
        width: width as u32,
        height: height as u32,
    })
}

/// A surface projected into one display window.
///
/// `local` is the surface in the window's own coordinate space and may extend
/// past an edge when the surface straddles a seam. `clip` is the part of it the
/// window can actually show, which is the scissor a render target applies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportProjection {
    pub local: LogicalRect,
    pub clip: LogicalRect,
}

/// Project a desktop-space surface into `viewport` and clip it to that display.
///
/// Returns `None` when the surface lies entirely outside the display, so a
/// window never draws another monitor's content. Negative and offset display
/// origins are ordinary desktop coordinates, not special cases.
pub fn project_to_viewport(bounds: LogicalRect, viewport: Rect) -> Option<ViewportProjection> {
    if ![
        bounds.x,
        bounds.y,
        bounds.width,
        bounds.height,
    ]
    .iter()
    .all(|value| value.is_finite())
    {
        return None;
    }
    let local = LogicalRect {
        x: bounds.x - f64::from(viewport.x),
        y: bounds.y - f64::from(viewport.y),
        ..bounds
    };
    let width = f64::from(viewport.width);
    let height = f64::from(viewport.height);
    let left = local.x.max(0.0);
    let top = local.y.max(0.0);
    let right = local.right().min(width);
    let bottom = local.bottom().min(height);
    if right <= left || bottom <= top {
        return None;
    }
    Some(ViewportProjection {
        local,
        clip: LogicalRect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        },
    })
}

fn validate_display(display: &DisplayInfo) -> Result<(), String> {
    if display.id.is_empty()
        || display.id.len() > 128
        || display.id.chars().any(char::is_control)
        || display.name.trim().is_empty()
        || display.name.len() > 256
        || display.name.chars().any(char::is_control)
        || display.frame.width == 0
        || display.frame.height == 0
    {
        return Err("display inventory contains invalid metadata or geometry".into());
    }
    display
        .frame
        .x
        .checked_add_unsigned(display.frame.width)
        .and_then(|_| display.frame.y.checked_add_unsigned(display.frame.height))
        .ok_or_else(|| "display geometry overflows desktop coordinates".to_string())?;
    Ok(())
}

fn bounding_frame(frames: impl Iterator<Item = Rect>) -> Result<Rect, String> {
    let mut frames = frames;
    let first = frames.next().ok_or("display target is empty")?;
    let (mut left, mut top) = (i64::from(first.x), i64::from(first.y));
    let (mut right, mut bottom) = (left + i64::from(first.width), top + i64::from(first.height));
    for frame in frames {
        left = left.min(i64::from(frame.x));
        top = top.min(i64::from(frame.y));
        right = right.max(i64::from(frame.x) + i64::from(frame.width));
        bottom = bottom.max(i64::from(frame.y) + i64::from(frame.height));
    }
    Ok(Rect {
        x: i32::try_from(left).map_err(|_| "desktop left edge overflows")?,
        y: i32::try_from(top).map_err(|_| "desktop top edge overflows")?,
        width: u32::try_from(right - left).map_err(|_| "desktop width overflows")?,
        height: u32::try_from(bottom - top).map_err(|_| "desktop height overflows")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(id: &str, x: i32, y: i32) -> DisplayInfo {
        DisplayInfo {
            id: id.into(),
            name: id.into(),
            frame: Rect {
                x,
                y,
                width: 1920,
                height: 1200,
            },
            visible_frame: None,
            primary: id == "left",
        }
    }

    #[test]
    fn exact_connected_target_resolves_stably_with_negative_origins() {
        let topology = DisplayTopology::new(vec![
            display("left", -1920, 0),
            display("middle", 0, 0),
            display("right", 1920, 0),
        ])
        .unwrap();
        let target = topology
            .resolve(&DisplayTarget::Exact {
                display_ids: vec!["left".into(), "middle".into(), "right".into()],
            })
            .unwrap();
        assert_eq!(target.display_ids, ["left", "middle", "right"]);
        assert_eq!(
            target.frame,
            Rect {
                x: -1920,
                y: 0,
                width: 5760,
                height: 1200,
            }
        );
        assert_eq!(
            target.to_virtual(
                topology.get("right").unwrap(),
                LogicalPoint { x: 24.0, y: 30.0 }
            ),
            LogicalPoint { x: 3864.0, y: 30.0 }
        );
    }

    #[test]
    fn surface_projection_preserves_size_across_a_display_seam() {
        let topology =
            DisplayTopology::new(vec![display("left", 0, 0), display("right", 1920, 0)]).unwrap();
        let target = topology.resolve(&DisplayTarget::All).unwrap();
        let crossing = LogicalRect {
            x: 1800.0,
            y: 100.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(
            target.to_local(topology.get("left").unwrap(), crossing),
            crossing
        );
        assert_eq!(
            target.to_local(topology.get("right").unwrap(), crossing),
            LogicalRect {
                x: -120.0,
                ..crossing
            }
        );
    }

    #[test]
    fn cover_desk_crop_slices_one_image_across_a_seam() {
        let desk = Rect {
            x: 0,
            y: 0,
            width: 3_840,
            height: 1_200,
        };
        let left = Rect {
            x: 0,
            y: 0,
            width: 1_920,
            height: 1_200,
        };
        let right = Rect { x: 1_920, ..left };
        let left_crop = cover_desk_crop([3_840, 1_200], desk, left).unwrap();
        let right_crop = cover_desk_crop([3_840, 1_200], desk, right).unwrap();
        assert_eq!(
            left_crop,
            SourceCrop {
                x: 0,
                y: 0,
                width: 1_920,
                height: 1_200
            }
        );
        assert_eq!(right_crop.x, left_crop.x + left_crop.width);
        assert_eq!(right_crop.width, 1_920);
        assert_eq!(left_crop.width + right_crop.width, 3_840);
    }

    #[test]
    fn cover_desk_crop_maps_negative_origin_and_vertical_letterbox() {
        let desk = Rect {
            x: -1_920,
            y: 0,
            width: 3_840,
            height: 1_200,
        };
        let left = Rect {
            x: -1_920,
            y: 0,
            width: 1_920,
            height: 1_200,
        };
        // A 1.6:1 photo covers a 3.2:1 desk at 2x, so its top and bottom are
        // cropped equally and the visible slice is the middle 600 source rows.
        let crop = cover_desk_crop([1_920, 1_200], desk, left).unwrap();
        assert_eq!(
            crop,
            SourceCrop {
                x: 0,
                y: 300,
                width: 960,
                height: 600
            }
        );
    }

    #[test]
    fn cover_desk_crop_rounds_a_shared_edge_identically() {
        let desk = Rect {
            x: 0,
            y: 0,
            width: 1_921,
            height: 1_080,
        };
        let left = Rect {
            x: 0,
            width: 640,
            ..desk
        };
        let right = Rect {
            x: 640,
            width: 1_281,
            ..desk
        };
        let source = [1_000, 1_000];
        let left_crop = cover_desk_crop(source, desk, left).unwrap();
        let right_crop = cover_desk_crop(source, desk, right).unwrap();
        assert_eq!(left_crop.x + left_crop.width, right_crop.x);
        assert_eq!(right_crop.x + right_crop.width, 1_000);
    }

    #[test]
    fn cover_desk_crop_ignores_a_viewport_off_the_desk() {
        let desk = Rect {
            x: 0,
            y: 0,
            width: 1_920,
            height: 1_080,
        };
        let far = Rect {
            x: 9_999,
            y: 0,
            width: 1_920,
            height: 1_080,
        };
        assert_eq!(cover_desk_crop([1_920, 1_080], desk, far), None);
        assert_eq!(cover_desk_crop([0, 0], desk, desk), None);
    }

    #[test]
    fn projection_clips_a_surface_at_the_monitor_seam() {
        let right = Rect {
            x: 1_920,
            y: 0,
            width: 1_920,
            height: 1_200,
        };
        let straddling = LogicalRect {
            x: 1_800.0,
            y: 100.0,
            width: 400.0,
            height: 300.0,
        };
        let projection = project_to_viewport(straddling, right).unwrap();
        assert_eq!(projection.local.x, -120.0);
        assert_eq!(projection.local.width, 400.0);
        assert_eq!(
            projection.clip,
            LogicalRect {
                x: 0.0,
                y: 100.0,
                width: 280.0,
                height: 300.0,
            }
        );
    }

    #[test]
    fn projection_handles_a_negative_origin_display() {
        let left = Rect {
            x: -1_920,
            y: 180,
            width: 1_920,
            height: 1_200,
        };
        let surface = LogicalRect {
            x: -1_900.0,
            y: 200.0,
            width: 100.0,
            height: 100.0,
        };
        let projection = project_to_viewport(surface, left).unwrap();
        assert_eq!(projection.local, LogicalRect { x: 20.0, y: 20.0, ..surface });
        assert_eq!(projection.clip, projection.local);
    }

    #[test]
    fn projection_culls_a_surface_on_another_monitor() {
        let right = Rect {
            x: 1_920,
            y: 0,
            width: 1_920,
            height: 1_200,
        };
        let elsewhere = LogicalRect {
            x: 100.0,
            y: 100.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(project_to_viewport(elsewhere, right), None);
    }

    #[test]
    fn display_regions_resolve_inside_one_screen_of_a_shared_desktop() {
        let desktop = Rect {
            x: -1920,
            y: 0,
            width: 5760,
            height: 1200,
        };
        let right = display("right", 1920, 0).frame;
        let bounds = DisplayRegion::Full
            .normalized_bounds(right, desktop, 24)
            .unwrap();
        assert!(bounds.x > 2.0 / 3.0);
        assert!(bounds.x + bounds.width < 1.0);
        assert!((bounds.y - 0.02).abs() < 0.001);
        assert!(
            DisplayRegion::Full
                .normalized_bounds(right, desktop, 700)
                .is_err()
        );
    }

    #[test]
    fn primary_display_is_the_os_primary_among_selected_not_the_leftmost() {
        // Primary on the right: leftmost/centre-of-desk heuristics would both
        // pick the wrong screen (the desk centre is the seam at x=1920).
        let mut right = display("right", 1920, 0);
        right.primary = true;
        let displays = vec![display("left", 0, 0), right];
        let both = vec!["left".to_string(), "right".to_string()];
        assert_eq!(primary_display(&displays, &both).unwrap().id, "right");
        // A primary Canvas is not on does not steal the focal point.
        assert_eq!(
            primary_display(&displays, &["left".to_string()]).unwrap().id,
            "left"
        );
        // No primary flag anywhere: first selected, never a seam guess.
        let unflagged = vec![display("left", 0, 0), display("right", 1920, 0)];
        assert_eq!(primary_display(&unflagged, &both).unwrap().id, "left");
        assert!(primary_display(&[], &both).is_none());
    }

    #[test]
    fn cover_focal_crop_centres_the_image_on_the_primary_not_the_seam() {
        // Two equal displays; primary is the left one. Desk-centred cover
        // would put the image centre at x=1920, the seam. Focal cover puts
        // it at x=960, the primary's centre, and still covers both screens.
        let desk = Rect { x: 0, y: 0, width: 3_840, height: 1_200 };
        let primary = Rect { x: 0, y: 0, width: 1_920, height: 1_200 };
        let secondary = Rect { x: 1_920, ..primary };
        let source = [1_920, 1_200];
        let left = cover_focal_crop(source, desk, primary, primary).unwrap();
        let right = cover_focal_crop(source, desk, primary, secondary).unwrap();
        // Image centre (960, 600) is the primary viewport's centre.
        assert_eq!(left.x + left.width / 2, 960);
        assert_eq!(left.y + left.height / 2, 600);
        // Slices still abut at the seam and together stay inside the source.
        assert_eq!(left.x + left.width, right.x);
        assert!(right.x + right.width <= source[0]);
        assert!(left.y + left.height <= source[1]);
        // Focal == desk is the old desk-centred behaviour, byte for byte.
        assert_eq!(
            cover_focal_crop(source, desk, desk, primary),
            cover_desk_crop(source, desk, primary)
        );
    }

    #[test]
    fn unknown_and_duplicate_targets_fail_but_disjoint_screens_are_supported() {
        let topology =
            DisplayTopology::new(vec![display("left", 0, 0), display("island", 5000, 0)]).unwrap();
        for target in [
            DisplayTarget::Exact {
                display_ids: vec!["missing".into()],
            },
            DisplayTarget::Exact {
                display_ids: vec!["left".into(), "left".into()],
            },
            DisplayTarget::Ordinals {
                ordinals: vec![0, 1],
            },
        ] {
            assert!(topology.resolve(&target).is_err());
        }
        assert!(topology.resolve(&DisplayTarget::All).is_ok());
        assert_eq!(
            topology
                .resolve(&DisplayTarget::Ordinals {
                    ordinals: vec![1, 2],
                })
                .unwrap()
                .display_ids,
            ["left", "island"]
        );
    }
    #[test]
    fn cover_desk_crop_slices_one_image_across_a_seam() {
        let desk = Rect { x: 0, y: 0, width: 3_840, height: 1_200 };
        let left = Rect { x: 0, y: 0, width: 1_920, height: 1_200 };
        let right = Rect { x: 1_920, ..left };
        let left_crop = cover_desk_crop([3_840, 1_200], desk, left).unwrap();
        let right_crop = cover_desk_crop([3_840, 1_200], desk, right).unwrap();
        assert_eq!(left_crop, SourceCrop { x: 0, y: 0, width: 1_920, height: 1_200 });
        assert_eq!(right_crop.x, left_crop.x + left_crop.width);
        assert_eq!(left_crop.width + right_crop.width, 3_840);
    }

    #[test]
    fn cover_desk_crop_maps_negative_origin_and_vertical_letterbox() {
        let desk = Rect { x: -1_920, y: 0, width: 3_840, height: 1_200 };
        let left = Rect { x: -1_920, y: 0, width: 1_920, height: 1_200 };
        let crop = cover_desk_crop([1_920, 1_200], desk, left).unwrap();
        assert_eq!(crop, SourceCrop { x: 0, y: 300, width: 960, height: 600 });
    }

    #[test]
    fn cover_desk_crop_rounds_a_shared_edge_identically() {
        let desk = Rect { x: 0, y: 0, width: 1_921, height: 1_080 };
        let left = Rect { x: 0, width: 640, ..desk };
        let right = Rect { x: 640, width: 1_281, ..desk };
        let source = [1_000, 1_000];
        let left_crop = cover_desk_crop(source, desk, left).unwrap();
        let right_crop = cover_desk_crop(source, desk, right).unwrap();
        assert_eq!(left_crop.x + left_crop.width, right_crop.x);
        assert_eq!(right_crop.x + right_crop.width, 1_000);
    }

    #[test]
    fn cover_desk_crop_ignores_a_viewport_off_the_desk() {
        let desk = Rect { x: 0, y: 0, width: 1_920, height: 1_080 };
        let far = Rect { x: 9_999, y: 0, width: 1_920, height: 1_080 };
        assert_eq!(cover_desk_crop([1_920, 1_080], desk, far), None);
        assert_eq!(cover_desk_crop([0, 0], desk, desk), None);
    }

}
