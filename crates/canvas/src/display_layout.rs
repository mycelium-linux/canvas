//! One authoritative layout across every physical display.
//!
//! Canvas owns a single workspace document. Each display window is a viewport
//! into that same document, not an independent layout: the same surface ids,
//! the same focus, and the same layout intent are projected onto whatever
//! displays are currently present. This module turns the physical topology and
//! per-display state into deterministic desktop-space tiles plus the exact
//! local transform each viewport needs to clip its own slice.
//!
//! The plan is pure: it reads no clock, window handles, or OS state, and it
//! never mutates the document. Minimizing a display removes it from the active
//! allocation while keeping its id in `suspended`, so re-running the plan after
//! an unminimize reproduces the exact same tiles — the layout intent survives
//! without a second saved layout.

use crate::compose::{compose, LayoutMode};
use canvas_core::layout::Rect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How a physical display currently participates in the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewportState {
    /// Visible and available for tiles.
    Active,
    /// The host window is minimized: suspend the viewport, do not allocate,
    /// but remember that it belongs to the workspace so it can be restored.
    Minimized,
    /// Filling the display, including the area a normal window leaves for the
    /// menu bar and dock.
    Fullscreen,
}

impl ViewportState {
    fn allocates(self) -> bool {
        matches!(self, Self::Active | Self::Fullscreen)
    }
}

/// One physical display as Canvas sees it, in logical desktop coordinates.
///
/// `frame` is the full display bounds (negative and offset origins are normal).
/// `work_area` is the usable region inside it. `scale_factor` is the backing
/// scale; it does not change logical geometry, but it is carried so a renderer
/// can rasterize at the right resolution per display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayViewport {
    pub id: String,
    pub frame: Rect,
    pub work_area: Rect,
    pub scale_factor: f64,
    pub state: ViewportState,
}

impl DisplayViewport {
    /// The area layout may use: the work area normally, the whole frame in
    /// fullscreen.
    pub fn layout_area(&self) -> Rect {
        match self.state {
            ViewportState::Fullscreen => self.frame,
            ViewportState::Active | ViewportState::Minimized => self.work_area,
        }
    }

    /// The logical origin of this viewport inside the shared desktop.
    pub fn origin(&self) -> (i32, i32) {
        (self.frame.x, self.frame.y)
    }
}

/// What an application needs from its tile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceDemand {
    pub id: String,
    pub min_width: f64,
    pub min_height: f64,
    /// Preferred width / height, enforced when the tile would otherwise
    /// distort it. `None` lets the tile take the cell's shape.
    pub aspect: Option<f64>,
    /// The window's real content size. Larger windows claim larger cells;
    /// zero (the default) leaves allocation in document order.
    pub natural_width: f64,
    pub natural_height: f64,
}

impl SurfaceDemand {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            min_width: 0.0,
            min_height: 0.0,
            aspect: None,
            natural_width: 0.0,
            natural_height: 0.0,
        }
    }

    pub fn with_minimum(mut self, width: f64, height: f64) -> Self {
        self.min_width = width.max(0.0);
        self.min_height = height.max(0.0);
        self
    }

    pub fn with_aspect(mut self, aspect: f64) -> Self {
        self.aspect = (aspect.is_finite() && aspect > 0.0).then_some(aspect);
        self
    }

    /// Record the window's real content size so allocation can weight by it.
    pub fn with_natural(mut self, width: f64, height: f64) -> Self {
        self.natural_width = width.max(0.0);
        self.natural_height = height.max(0.0);
        self
    }

    fn natural_area(&self) -> f64 {
        self.natural_width.max(0.0) * self.natural_height.max(0.0)
    }
}

/// One surface's placement on one display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayTile {
    pub display_id: String,
    pub surface_id: String,
    /// Desktop-space logical frame.
    pub frame: Rect,
    /// The same frame with its origin relative to the display, which is exactly
    /// the transform a per-display render target applies.
    pub local: Rect,
    /// Desktop-space intersection with the display, the scissor for its slice.
    pub clip: Rect,
    /// False when an application minimum did not fit the cell. The tile is still
    /// placed so state and identity survive; the caller can surface the warning.
    pub below_minimum: bool,
}

/// The whole desk's allocation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DisplayPlan {
    /// One tile per surface, on exactly one display: no duplicate identities.
    pub tiles: Vec<DisplayTile>,
    /// Display ids whose viewport is minimized. They keep their place in the
    /// workspace but allocate nothing until restored.
    pub suspended: Vec<String>,
    /// Display ids in the plan, in stable left-to-right, top-to-bottom order.
    pub displays: Vec<String>,
}

/// Allocate surfaces across the active displays, weighted by usable area.
///
/// Displays are ordered deterministically by `(x, y, id)`. Each surface appears
/// exactly once. Larger work areas receive proportionally more surfaces; when
/// there are at least as many surfaces as displays, every active display gets
/// at least one. Within a display the existing deterministic tile composer
/// partitions the work area, then application minimums and aspect ratios are
/// applied and centered in each cell.
pub fn plan_displays(
    viewports: &[DisplayViewport],
    surfaces: &[SurfaceDemand],
    gap: u32,
) -> DisplayPlan {
    let mut ordered = viewports.iter().collect::<Vec<_>>();
    ordered.sort_by(|a, b| {
        (a.frame.x, a.frame.y, a.id.as_str()).cmp(&(b.frame.x, b.frame.y, b.id.as_str()))
    });

    let suspended = ordered
        .iter()
        .filter(|viewport| viewport.state == ViewportState::Minimized)
        .map(|viewport| viewport.id.clone())
        .collect::<Vec<_>>();
    let displays = ordered
        .iter()
        .map(|viewport| viewport.id.clone())
        .collect::<Vec<_>>();

    let active = ordered
        .iter()
        .copied()
        .filter(|viewport| viewport.state.allocates() && viewport.layout_area().width > 0)
        .collect::<Vec<_>>();

    let mut plan = DisplayPlan {
        tiles: Vec::new(),
        suspended,
        displays,
    };
    if active.is_empty() || surfaces.is_empty() {
        return plan;
    }

    let weights = active
        .iter()
        .map(|viewport| {
            let area = viewport.layout_area();
            u64::from(area.width) * u64::from(area.height)
        })
        .collect::<Vec<_>>();
    let quotas = apportion(&weights, surfaces.len());

    let mut cursor = 0usize;
    for (viewport, count) in active.iter().zip(quotas.iter().copied()) {
        if count == 0 {
            continue;
        }
        let mut assigned = surfaces[cursor..cursor + count].iter().collect::<Vec<_>>();
        cursor += count;
        // Real window size decides cell priority: the largest actual window
        // claims the largest cell. A stable sort keeps document order when
        // sizes are equal or unknown, so the previous allocation is unchanged.
        assigned.sort_by(|a, b| b.natural_area().total_cmp(&a.natural_area()));
        let area = viewport.layout_area();
        let ids = assigned
            .iter()
            .map(|surface| surface.id.clone())
            .collect::<Vec<_>>();
        let aspect = f64::from(area.width.max(1)) / f64::from(area.height.max(1));
        let cells = compose(LayoutMode::Tile, &ids, aspect as f32);
        for (cell, demand) in cells.iter().zip(assigned.iter().copied()) {
            let cell_frame = normalized_to_rect(cell.bounds, area);
            let (frame, below_minimum) = fit_demand(cell_frame, demand, gap);
            let Some(clip) = intersect(frame, viewport.frame) else {
                continue;
            };
            plan.tiles.push(DisplayTile {
                display_id: viewport.id.clone(),
                surface_id: demand.id.clone(),
                local: Rect {
                    x: frame.x - viewport.frame.x,
                    y: frame.y - viewport.frame.y,
                    ..frame
                },
                frame,
                clip,
                below_minimum,
            });
        }
    }
    plan
}

/// Apportion `count` surfaces across weighted displays with largest remainder.
fn apportion(weights: &[u64], count: usize) -> Vec<usize> {
    let displays = weights.len();
    if displays == 0 || count == 0 {
        return vec![0; displays];
    }
    let total = weights.iter().map(|weight| u128::from(*weight)).sum::<u128>();
    if total == 0 {
        let mut quotas = vec![0usize; displays];
        for index in 0..count {
            quotas[index % displays] += 1;
        }
        return quotas;
    }
    let mut quotas = Vec::with_capacity(displays);
    let mut remainders = Vec::with_capacity(displays);
    for (index, weight) in weights.iter().enumerate() {
        let exact = count as f64 * *weight as f64 / total as f64;
        let mut base = exact.floor() as usize;
        if count >= displays && base == 0 {
            base = 1;
        }
        quotas.push(base);
        remainders.push((exact - exact.floor(), index));
    }
    let mut assigned = quotas.iter().sum::<usize>();
    while assigned > count {
        let Some((index, _)) = quotas
            .iter()
            .enumerate()
            .filter(|(_, quota)| **quota > 0)
            .max_by_key(|(index, quota)| (**quota, std::cmp::Reverse(*index)))
        else {
            break;
        };
        quotas[index] -= 1;
        assigned -= 1;
    }
    remainders.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut leftover = count.saturating_sub(assigned);
    for (_, index) in remainders {
        if leftover == 0 {
            break;
        }
        quotas[index] += 1;
        leftover -= 1;
    }
    quotas
}

fn normalized_to_rect(bounds: crate::NormalizedRect, area: Rect) -> Rect {
    let left = f64::from(area.x) + f64::from(area.width) * f64::from(bounds.x);
    let top = f64::from(area.y) + f64::from(area.height) * f64::from(bounds.y);
    let right = left + f64::from(area.width) * f64::from(bounds.width);
    let bottom = top + f64::from(area.height) * f64::from(bounds.height);
    let left = left.round();
    let top = top.round();
    Rect {
        x: left as i32,
        y: top as i32,
        width: (right.round() - left).max(1.0) as u32,
        height: (bottom.round() - top).max(1.0) as u32,
    }
}

/// Half the gap belongs to each side of a shared edge, so neighbours agree.
fn fit_demand(cell: Rect, demand: &SurfaceDemand, gap: u32) -> (Rect, bool) {
    let inset = i32::try_from(gap / 2).unwrap_or(0);
    let left = cell.x.saturating_add(inset);
    let top = cell.y.saturating_add(inset);
    let right = cell
        .x
        .saturating_add(i32::try_from(cell.width).unwrap_or(i32::MAX))
        .saturating_sub(inset);
    let bottom = cell
        .y
        .saturating_add(i32::try_from(cell.height).unwrap_or(i32::MAX))
        .saturating_sub(inset);
    let usable_width = (right - left).max(1) as f64;
    let usable_height = (bottom - top).max(1) as f64;

    let (mut width, mut height) = match demand.aspect {
        Some(aspect) if aspect > 0.0 => {
            if usable_width / usable_height > aspect {
                (usable_height * aspect, usable_height)
            } else {
                (usable_width, usable_width / aspect)
            }
        }
        _ => (usable_width, usable_height),
    };

    let mut below_minimum = false;
    let scale = (demand.min_width / width.max(f64::MIN_POSITIVE))
        .max(demand.min_height / height.max(f64::MIN_POSITIVE))
        .max(1.0);
    if scale > 1.0 {
        width *= scale;
        height *= scale;
        if width > usable_width || height > usable_height {
            below_minimum = true;
            width = width.min(usable_width);
            height = height.min(usable_height);
        }
    }

    let width = width.round().clamp(1.0, usable_width) as u32;
    let height = height.round().clamp(1.0, usable_height) as u32;
    let x = left + ((usable_width as u32).saturating_sub(width) / 2) as i32;
    let y = top + ((usable_height as u32).saturating_sub(height) / 2) as i32;
    (
        Rect {
            x,
            y,
            width,
            height,
        },
        below_minimum,
    )
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let left = i64::from(a.x).max(i64::from(b.x));
    let top = i64::from(a.y).max(i64::from(b.y));
    let right = (i64::from(a.x) + i64::from(a.width))
        .min(i64::from(b.x) + i64::from(b.width));
    let bottom = (i64::from(a.y) + i64::from(a.height))
        .min(i64::from(b.y) + i64::from(b.height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        x: i32::try_from(left).ok()?,
        y: i32::try_from(top).ok()?,
        width: u32::try_from(right - left).ok()?,
        height: u32::try_from(bottom - top).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(
        id: &str,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        scale: f64,
        state: ViewportState,
    ) -> DisplayViewport {
        let frame = Rect {
            x,
            y,
            width,
            height,
        };
        DisplayViewport {
            id: id.into(),
            frame,
            work_area: frame,
            scale_factor: scale,
            state,
        }
    }

    fn surfaces(count: usize) -> Vec<SurfaceDemand> {
        (0..count)
            .map(|index| SurfaceDemand::new(format!("surface-{index}")))
            .collect()
    }

    fn three_displays(center: ViewportState) -> Vec<DisplayViewport> {
        vec![
            viewport("left", -2560, 180, 2560, 1440, 2.0, ViewportState::Active),
            viewport("center", 0, 0, 2560, 1440, 2.0, center),
            viewport("right", 2560, 180, 1920, 1200, 1.0, ViewportState::Active),
        ]
    }

    fn assert_no_duplicates(plan: &DisplayPlan, expected: usize) {
        let ids = plan
            .tiles
            .iter()
            .map(|tile| tile.surface_id.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), expected, "surfaces must appear exactly once");
    }

    #[test]
    fn three_displays_share_one_plan_with_negative_origin_and_vertical_offset() {
        let plan = plan_displays(&three_displays(ViewportState::Active), &surfaces(6), 8);
        assert_eq!(plan.displays, ["left", "center", "right"]);
        assert_no_duplicates(&plan, 6);
        assert!(plan.tiles.iter().all(|tile| {
            let viewport = three_displays(ViewportState::Active)
                .into_iter()
                .find(|viewport| viewport.id == tile.display_id)
                .unwrap();
            tile.local.x == tile.frame.x - viewport.frame.x
                && tile.local.y == tile.frame.y - viewport.frame.y
                && tile.clip.x >= viewport.frame.x
                && tile.clip.y >= viewport.frame.y
                && i64::from(tile.clip.x) + i64::from(tile.clip.width)
                    <= i64::from(viewport.frame.x) + i64::from(viewport.frame.width)
                && i64::from(tile.clip.y) + i64::from(tile.clip.height)
                    <= i64::from(viewport.frame.y) + i64::from(viewport.frame.height)
        }));
        // Re-running the same plan is byte-identical: no history, no randomness.
        assert_eq!(
            plan,
            plan_displays(&three_displays(ViewportState::Active), &surfaces(6), 8)
        );
    }

    #[test]
    fn larger_work_areas_receive_more_surfaces() {
        let viewports = vec![
            viewport("big", 0, 0, 3840, 2160, 1.0, ViewportState::Active),
            viewport("small", 3840, 0, 1280, 720, 1.0, ViewportState::Active),
        ];
        let plan = plan_displays(&viewports, &surfaces(10), 0);
        let big = plan
            .tiles
            .iter()
            .filter(|tile| tile.display_id == "big")
            .count();
        let small = plan
            .tiles
            .iter()
            .filter(|tile| tile.display_id == "small")
            .count();
        assert!(big > small, "area weighting must favor the bigger display");
        assert_eq!(big + small, 10);
    }

    #[test]
    fn minimizing_the_center_reflows_then_restores_the_same_plan() {
        let full = plan_displays(&three_displays(ViewportState::Active), &surfaces(6), 8);
        let suspended = plan_displays(
            &three_displays(ViewportState::Minimized),
            &surfaces(6),
            8,
        );
        assert_eq!(suspended.suspended, ["center"]);
        assert!(
            suspended
                .tiles
                .iter()
                .all(|tile| tile.display_id != "center"),
            "a minimized viewport allocates nothing"
        );
        assert_no_duplicates(&suspended, 6);
        let restored = plan_displays(&three_displays(ViewportState::Active), &surfaces(6), 8);
        assert_eq!(full, restored, "unminimize must restore the same intent");
    }

    #[test]
    fn mixed_dpi_and_resolutions_change_backing_scale_not_logical_geometry() {
        let mut scaled = three_displays(ViewportState::Active);
        scaled[0].scale_factor = 1.0;
        scaled[1].scale_factor = 1.5;
        scaled[2].scale_factor = 2.0;
        let base = plan_displays(&three_displays(ViewportState::Active), &surfaces(6), 8);
        let plan = plan_displays(&scaled, &surfaces(6), 8);
        assert_eq!(
            base.tiles
                .iter()
                .map(|tile| (&tile.surface_id, tile.frame))
                .collect::<Vec<_>>(),
            plan.tiles
                .iter()
                .map(|tile| (&tile.surface_id, tile.frame))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn fullscreen_uses_the_full_frame_not_the_work_area() {
        let mut display = viewport("only", 0, 0, 1920, 1200, 1.0, ViewportState::Fullscreen);
        display.work_area = Rect {
            x: 0,
            y: 25,
            width: 1920,
            height: 1100,
        };
        let plan = plan_displays(&[display], &surfaces(1), 0);
        assert_eq!(plan.tiles.len(), 1);
        assert_eq!(
            plan.tiles[0].frame,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1200
            }
        );
    }

    #[test]
    fn minimum_and_aspect_are_enforced_or_reported_not_overflowed() {
        let roomy = viewport("only", 0, 0, 1200, 800, 1.0, ViewportState::Active);
        let demand = [SurfaceDemand::new("app")
            .with_minimum(400.0, 300.0)
            .with_aspect(4.0 / 3.0)];
        let plan = plan_displays(&[roomy], &demand, 0);
        let tile = &plan.tiles[0];
        assert!(!tile.below_minimum);
        assert!((f64::from(tile.frame.width) / f64::from(tile.frame.height) - 4.0 / 3.0).abs() < 0.01);

        let cramped = viewport("small", 0, 0, 200, 200, 1.0, ViewportState::Active);
        let plan = plan_displays(&[cramped], &demand, 0);
        assert!(plan.tiles[0].below_minimum);
        assert!(plan.tiles[0].frame.width <= 200 && plan.tiles[0].frame.height <= 200);
    }

    #[test]
    fn real_window_sizes_claim_larger_cells() {
        let only = viewport("only", 0, 0, 1920, 1080, 1.0, ViewportState::Active);
        let demands = vec![
            SurfaceDemand::new("medium").with_natural(800.0, 600.0),
            SurfaceDemand::new("large").with_natural(1600.0, 900.0),
            SurfaceDemand::new("tiny").with_natural(200.0, 150.0),
        ];
        let area = |plan: &DisplayPlan, id: &str| {
            plan.tiles
                .iter()
                .find(|tile| tile.surface_id == id)
                .map(|tile| u64::from(tile.frame.width) * u64::from(tile.frame.height))
                .unwrap()
        };
        let plan = plan_displays(&[only.clone()], &demands, 0);
        // Three tiles split into a prime half and two quarters; the largest
        // real window claims the prime cell regardless of document order.
        assert!(area(&plan, "large") > area(&plan, "medium"));
        assert!(area(&plan, "large") > area(&plan, "tiny"));
        // Unknown/equal sizes keep document order, so weighting is opt-in.
        let plain = plan_displays(&[only.clone()], &surfaces(4), 0);
        assert_eq!(
            plain.tiles.first().unwrap().surface_id,
            "surface-0".to_owned()
        );
        assert_eq!(plan, plan_displays(&[only], &demands, 0));
    }

    #[test]
    fn a_disconnected_display_is_absent_not_suspended() {
        let mut viewports = three_displays(ViewportState::Active);
        viewports.remove(1);
        let plan = plan_displays(&viewports, &surfaces(6), 8);
        assert!(plan.suspended.is_empty());
        assert_eq!(plan.displays, ["left", "right"]);
        assert_no_duplicates(&plan, 6);
    }
}
