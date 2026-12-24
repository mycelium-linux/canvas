//! LEGACY native-projection fallback (frozen, bugfix-only): projects the canonical
//! `fpl.hysteresis.workspace@1` / Soil Mu bundle into the old native Canvas
//! widget path. New presentation belongs in Mu pages or `canvas.mu_surface@1`;
//! remove this adapter with the native widget removal gate.
//!
//! Project the canonical `fpl.hysteresis.workspace@1` / Soil Mu bundle into a
//! Canvas workspace document for the existing FireTV presentation endpoint.
//!
//! Hysteresis/Soil owns the page/surface identity, ordering, freshness and
//! widget specs. This module is transport + presentation translation only: it
//! does not fetch, infer, or fabricate data, and it never measures or decides
//! policy. A widget payload is preserved as the matching Canvas widget kind or
//! rejected explicitly when this native shell cannot present it.
//!
//! Input shape is the live bundle produced by the existing Hysteresis adapter
//! (`scripts/hysteresis-mobile-bundle.py`): workspace identity/scope/freshness,
//! `pages` referencing stable widget IDs, and `widgets` carrying canonical
//! `soil.mu.plot.v1` / `soil.mu.status_list.v1` specs. Optional placement
//! rectangles supplied by Hysteresis are preserved verbatim; when a page omits
//! them this adapter only arranges the canonical order into a bounded grid so
//! the existing APK can present it, never changing the order or membership.

use crate::{
    Layout, NormalizedRect, Page, Placement, SCHEMA_VERSION, Surface, SurfaceChrome,
    SurfaceContent, ThemeRef, WorkspaceDocument,
};
use canvas_widgets::{
    BarValue, EventEntry, MetricSeries, NodeSummaryItem, Provenance, RichCardFormat, SeriesPoint,
    StatusLevel, WIDGET_SCHEMA_VERSION, WidgetData, WidgetDataState, WidgetKind, WidgetSpec,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_WIDGETS_PER_PAGE: usize = 64;
const MAX_TABLE_ROWS: usize = 64;
const MAX_POINTS_PER_SERIES: usize = 4096;
const MAX_SERIES: usize = 12;
const GRID_MARGIN: f32 = 0.02;
const GRID_GAP: f32 = 0.015;

/// Parse and translate one canonical Hysteresis/Mu projection into a Canvas
/// `WorkspaceDocument` ready for the existing revision-bound `workspace_import`
/// endpoint. All failures are explicit; no partial document is returned.
pub fn project(raw: &str) -> crate::Result<WorkspaceDocument> {
    if raw.is_empty() || raw.len() > 4 * 1024 * 1024 {
        return Err(crate::Error(
            "Hysteresis projection must be 1 byte to 4 MiB".into(),
        ));
    }
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| crate::Error(format!("Invalid Hysteresis projection JSON: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| crate::Error("Hysteresis projection must be a JSON object".into()))?;

    require_str(object, "schema", "fpl.hysteresis.workspace@1")?;
    let schema_version = require_u64(object, "schema_version")?;
    if schema_version != 1 {
        return Err(crate::Error(format!(
            "Unsupported Hysteresis workspace schema_version {schema_version}"
        )));
    }
    let scope = require_string(object, "scope")?;
    if scope != "desktop" && scope != "project" {
        return Err(crate::Error(format!(
            "Unsupported Hysteresis workspace scope: {scope}"
        )));
    }
    let desktop = require_string(object, "desktop")?;
    if !identifier(&desktop) {
        return Err(crate::Error(format!(
            "Invalid Hysteresis desktop identifier: {desktop}"
        )));
    }
    let selected_project = optional_string(object, "selected_project")?;
    let project_id = projection_project_id(&scope, &desktop, selected_project.as_deref());
    let document_id = project_id.clone();
    let revision = match object.get("revision").and_then(Value::as_u64) {
        Some(value) if value > 0 => value,
        _ => object
            .get("freshness")
            .and_then(Value::as_object)
            .and_then(|freshness| freshness.get("source_revision_ms"))
            .and_then(Value::as_u64)
            .filter(|value| *value > 0)
            .unwrap_or(1),
    };
    let refresh_ms = object
        .get("refresh_ms")
        .and_then(Value::as_u64)
        .filter(|value| *value > 0);
    let freshness = object.get("freshness").and_then(Value::as_object);
    let observed_at = freshness
        .and_then(|value| value.get("read_at"))
        .and_then(Value::as_str)
        .and_then(normalize_observed_at);

    let raw_widgets = object
        .get("widgets")
        .and_then(Value::as_object)
        .ok_or_else(|| crate::Error("Hysteresis projection has no widgets map".into()))?;
    let raw_pages = object
        .get("pages")
        .and_then(Value::as_array)
        .ok_or_else(|| crate::Error("Hysteresis projection has no pages array".into()))?;
    if raw_pages.is_empty() || raw_pages.len() > MAX_WIDGETS_PER_PAGE {
        return Err(crate::Error(
            "Hysteresis projection requires 1-64 pages".into(),
        ));
    }

    let mut surfaces_by_id: BTreeMap<String, Surface> = BTreeMap::new();
    let mut surface_order: Vec<String> = Vec::new();
    let mut page_layouts: Vec<(String, String, Layout)> = Vec::new();
    let mut page_ids: Vec<String> = Vec::new();

    for (index, raw_page) in raw_pages.iter().enumerate() {
        let page = raw_page
            .as_object()
            .ok_or_else(|| crate::Error("Hysteresis page must be an object".into()))?;
        let page_id = require_string(page, "id")?;
        let page_title = optional_string(page, "title")?
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| page_id.clone());
        if page_ids.iter().any(|existing| existing == &page_id) {
            return Err(crate::Error(format!(
                "Duplicate Hysteresis page id: {page_id}"
            )));
        }
        page_ids.push(page_id.clone());
        let widget_ids = page
            .get("widgets")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                crate::Error(format!("Hysteresis page {page_id} has no widgets list"))
            })?;
        if widget_ids.len() > MAX_WIDGETS_PER_PAGE {
            return Err(crate::Error(format!(
                "Hysteresis page {page_id} exceeds {MAX_WIDGETS_PER_PAGE} widgets"
            )));
        }
        let mut page_surface_ids = Vec::with_capacity(widget_ids.len());
        let mut seen = BTreeSet::new();
        for raw_id in widget_ids {
            let widget_id = raw_id.as_str().ok_or_else(|| {
                crate::Error(format!(
                    "Hysteresis page {page_id} has a non-string widget id"
                ))
            })?;
            if !seen.insert(widget_id.to_owned()) {
                return Err(crate::Error(format!(
                    "Hysteresis page {page_id} references widget {widget_id} more than once"
                )));
            }
            let widget = raw_widgets.get(widget_id).ok_or_else(|| {
                crate::Error(format!(
                    "Hysteresis page {page_id} references missing widget {widget_id}"
                ))
            })?;
            let spec = widget.get("spec").ok_or_else(|| {
                crate::Error(format!("Hysteresis widget {widget_id} has no spec"))
            })?;
            let surface = translate_surface(
                widget_id,
                &page_id,
                spec,
                refresh_ms,
                observed_at.as_deref(),
            )?;
            if surfaces_by_id.contains_key(widget_id) {
                // Same widget ID may appear on multiple pages; keep one surface
                // and let each page's layout place it.
                if surfaces_by_id.get(widget_id) != Some(&surface) {
                    return Err(crate::Error(format!(
                        "Hysteresis widget {widget_id} changed between pages"
                    )));
                }
            } else {
                surface_order.push(widget_id.to_owned());
                surfaces_by_id.insert(widget_id.to_owned(), surface);
            }
            page_surface_ids.push(widget_id.to_owned());
        }
        let layout = if let Some(raw_placements) = page.get("placements") {
            translate_placements(raw_placements, &page_surface_ids, &page_id)?
        } else {
            fallback_layout(&page_surface_ids)
        };
        page_layouts.push((page_id, page_title, layout));
        if index == 0 && page_layouts.len() == 1 {
            // store the first layout below; this branch only documents order.
        }
    }

    let surfaces = surface_order
        .iter()
        .map(|id| surfaces_by_id.remove(id).expect("surface id was recorded"))
        .collect::<Vec<_>>();
    if surfaces.is_empty() {
        return Err(crate::Error(
            "Hysteresis projection contains no presentable widgets".into(),
        ));
    }

    let mut layouts = page_layouts.into_iter();
    let (first_id, _, first_layout) = layouts
        .next()
        .ok_or_else(|| crate::Error("Hysteresis projection contains no pages".into()))?;
    let first_index = page_ids.iter().position(|id| id == &first_id).unwrap_or(0);
    let mut pages = Vec::new();
    for (page_id, title, layout) in layouts {
        let _ = page_id;
        pages.push(Page {
            name: bound_text(&title, 64),
            layout,
        });
    }
    let active_page = match object.get("active_page") {
        Some(Value::Number(number)) => number.as_u64().map(|value| value as usize).unwrap_or(0),
        Some(Value::String(id)) => page_ids.iter().position(|value| value == id).unwrap_or(0),
        _ => first_index,
    };
    if active_page >= 1 + pages.len() {
        return Err(crate::Error(format!(
            "Hysteresis active_page {active_page} is out of range"
        )));
    }

    let document = WorkspaceDocument {
        schema_version: SCHEMA_VERSION,
        id: document_id,
        project_id,
        revision,
        theme: ThemeRef::Project,
        background: Default::default(),
        chrome: SurfaceChrome::default(),
        surfaces,
        layout: first_layout,
        pages,
        active_page,
        bindings: Vec::new(),
        focused_surface_id: None,
    };
    Ok(document)
}

fn translate_surface(
    widget_id: &str,
    page_id: &str,
    spec: &Value,
    workspace_refresh_ms: Option<u64>,
    workspace_observed_at: Option<&str>,
) -> crate::Result<Surface> {
    if !identifier(widget_id) {
        return Err(crate::Error(format!(
            "Hysteresis widget id {widget_id:?} is not a valid Canvas surface identifier"
        )));
    }
    let object = spec.as_object().ok_or_else(|| {
        crate::Error(format!(
            "Hysteresis widget {widget_id} spec is not an object"
        ))
    })?;
    let title = optional_string(object, "title")?
        .filter(|value| !value.trim().is_empty())
        .or(optional_string(object, "label")?)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| widget_id.to_owned());
    if object.contains_key("schema_version") {
        let mut parsed: WidgetSpec = serde_json::from_value(Value::Object(object.clone()))
            .map_err(|error| {
                crate::Error(format!(
                    "Invalid Canvas widget spec for Hysteresis widget {widget_id}: {error}"
                ))
            })?;
        parsed.id = widget_id.to_owned();
        if parsed.refresh_ms.is_none() {
            parsed.refresh_ms = workspace_refresh_ms.or(Some(15_000));
        }
        parsed.validate().map_err(|error| {
            crate::Error(format!(
                "Invalid Canvas widget spec for Hysteresis widget {widget_id}: {error}"
            ))
        })?;
        return Ok(Surface {
            id: widget_id.to_owned(),
            title: bound_text(&title, 128),
            content: SurfaceContent::Widget { spec: parsed },
            presentation: Default::default(),
            inputs: Vec::new(),
        });
    }
    let schema = require_string(object, "schema")?;
    let kind = require_string(object, "kind")?;
    let source = optional_string(object, "source")?;
    let observed = object
        .get("data")
        .and_then(Value::as_object)
        .and_then(|data| data.get("observed_at"))
        .and_then(Value::as_str)
        .or(workspace_observed_at)
        .map(str::to_owned);

    let (widget_kind, data) = match (schema.as_str(), kind.as_str()) {
        ("soil.mu.status_list.v1", "status_list") => {
            let nodes = object
                .get("nodes")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis status_list widget {widget_id} has no nodes array"
                    ))
                })?;
            if nodes.len() > 256 {
                return Err(crate::Error(format!(
                    "Hysteresis status_list widget {widget_id} exceeds 256 nodes"
                )));
            }
            let mut items = Vec::with_capacity(nodes.len());
            for node in nodes {
                let node = node.as_object().ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis status_list node in {widget_id} is not an object"
                    ))
                })?;
                let label = require_string(node, "label")?;
                let state = node
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("neutral");
                let detail = optional_string(node, "detail")?
                    .filter(|value| !value.is_empty())
                    .map(|value| bound_text(&value, 128));
                items.push(NodeSummaryItem {
                    label: bound_text(&label, 128),
                    state: status_level(state),
                    detail,
                });
            }
            let data = widget_data(
                object,
                source.as_deref(),
                observed.as_deref(),
                workspace_refresh_ms,
            );
            (
                WidgetKind::StatusList {
                    title: bound_text(&title, 128),
                    nodes: items,
                },
                data,
            )
        }
        ("soil.mu.plot.v1", "line" | "function") => {
            let series = object
                .get("series")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis plot widget {widget_id} has no series array"
                    ))
                })?;
            if series.is_empty() || series.len() > MAX_SERIES {
                return Err(crate::Error(format!(
                    "Hysteresis plot widget {widget_id} requires 1-{MAX_SERIES} series"
                )));
            }
            let mut mapped = Vec::with_capacity(series.len());
            for item in series {
                let item = item.as_object().ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis plot series in {widget_id} is not an object"
                    ))
                })?;
                let label = require_string(item, "name")?;
                let points = item
                    .get("points")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        crate::Error(format!(
                            "Hysteresis plot series {label:?} in {widget_id} has no points"
                        ))
                    })?;
                if points.is_empty() || points.len() > MAX_POINTS_PER_SERIES {
                    return Err(crate::Error(format!(
                        "Hysteresis plot series {label:?} requires 1-{MAX_POINTS_PER_SERIES} points"
                    )));
                }
                let points = points
                    .iter()
                    .map(|point| {
                        let point = point.as_object().ok_or_else(|| {
                            crate::Error(format!(
                                "Hysteresis plot point in {widget_id} is not an object"
                            ))
                        })?;
                        let x = point.get("x").and_then(Value::as_f64).ok_or_else(|| {
                            crate::Error(format!(
                                "Hysteresis plot point in {widget_id} has no numeric x"
                            ))
                        })?;
                        let y = point.get("y").and_then(Value::as_f64).ok_or_else(|| {
                            crate::Error(format!(
                                "Hysteresis plot point in {widget_id} has no numeric y"
                            ))
                        })?;
                        if !x.is_finite() || !y.is_finite() {
                            return Err(crate::Error(format!(
                                "Hysteresis plot point in {widget_id} is not finite"
                            )));
                        }
                        Ok(SeriesPoint { x, y })
                    })
                    .collect::<crate::Result<Vec<_>>>()?;
                mapped.push(MetricSeries {
                    label: bound_text(&label, 128),
                    points,
                });
            }
            let unit = optional_string(object, "y-label")?
                .filter(|value| !value.trim().is_empty())
                .map(|value| bound_text(&value, 128));
            let data = widget_data(
                object,
                source.as_deref(),
                observed.as_deref(),
                workspace_refresh_ms,
            );
            (
                WidgetKind::TimeSeries {
                    title: bound_text(&title, 128),
                    series: mapped,
                    unit,
                },
                data,
            )
        }
        ("soil.mu.plot.v1", "bars" | "scatter") => {
            let series = object
                .get("series")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
                .and_then(Value::as_object)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis {kind} widget {widget_id} has no first series"
                    ))
                })?;
            let points = series
                .get("points")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis {kind} widget {widget_id} has no points array"
                    ))
                })?;
            if points.is_empty() || points.len() > MAX_TABLE_ROWS {
                return Err(crate::Error(format!(
                    "Hysteresis {kind} widget {widget_id} requires 1-{MAX_TABLE_ROWS} points"
                )));
            }
            let mut bars = Vec::with_capacity(points.len());
            for point in points {
                let point = point.as_object().ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis {kind} point in {widget_id} is not an object"
                    ))
                })?;
                let value = point.get("y").and_then(Value::as_f64).ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis {kind} point in {widget_id} has no numeric y"
                    ))
                })?;
                if !value.is_finite() || value < 0.0 {
                    return Err(crate::Error(format!(
                        "Hysteresis {kind} point in {widget_id} must be finite and non-negative"
                    )));
                }
                let label = optional_string(point, "label")?
                    .or(optional_string(point, "id")?)
                    .unwrap_or_else(|| scalar_text(point.get("x")));
                let label = if label.is_empty() {
                    "—".to_owned()
                } else {
                    label
                };
                bars.push(BarValue {
                    label: bound_text(&label, 128),
                    value,
                    state: None,
                });
            }
            let unit = optional_string(object, "y-label")?
                .filter(|value| !value.trim().is_empty())
                .map(|value| bound_text(&value, 128));
            let data = widget_data(
                object,
                source.as_deref(),
                observed.as_deref(),
                workspace_refresh_ms,
            );
            (
                WidgetKind::RankedBar {
                    title: bound_text(&title, 128),
                    bars,
                    unit,
                },
                data,
            )
        }
        ("soil.mu.rich_card.v1", "rich_card") => {
            let body = require_string(object, "body")?;
            let data = widget_data(
                object,
                source.as_deref(),
                observed.as_deref(),
                workspace_refresh_ms,
            );
            (
                WidgetKind::RichCard {
                    title: bound_text(&title, 128),
                    format: RichCardFormat::Markdown,
                    body: bound_text(&body, 4096),
                    language: None,
                    citations: Vec::new(),
                },
                data,
            )
        }
        ("soil.mu.event_log.v1", "event_log") => {
            let entries = object
                .get("entries")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis event_log widget {widget_id} has no entries array"
                    ))
                })?;
            if entries.len() > 256 {
                return Err(crate::Error(format!(
                    "Hysteresis event_log widget {widget_id} exceeds 256 entries"
                )));
            }
            let mut mapped = Vec::with_capacity(entries.len());
            for entry in entries {
                let entry = entry.as_object().ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis event_log entry in {widget_id} is not an object"
                    ))
                })?;
                let message = require_string(entry, "message")?;
                let timestamp = optional_string(entry, "timestamp")?.unwrap_or_default();
                let level = entry
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("neutral");
                mapped.push(EventEntry {
                    timestamp: bound_text(&timestamp, 64),
                    message: bound_text(&message, 128),
                    level: status_level(level),
                });
            }
            let data = widget_data(
                object,
                source.as_deref(),
                observed.as_deref(),
                workspace_refresh_ms,
            );
            (
                WidgetKind::EventLog {
                    title: bound_text(&title, 128),
                    entries: mapped,
                    query: None,
                    paused: false,
                    follow: true,
                },
                data,
            )
        }
        _ => {
            return Err(crate::Error(format!(
                "Unsupported Hysteresis/Mu widget in {widget_id} on page {page_id}: schema={schema} kind={kind}"
            )));
        }
    };

    let widget_id = widget_id.to_owned();
    let spec = WidgetSpec {
        schema_version: WIDGET_SCHEMA_VERSION,
        id: widget_id.clone(),
        kind: widget_kind,
        theme: None,
        refresh_ms: workspace_refresh_ms.or(Some(15_000)),
        chrome: Default::default(),
        data,
    };
    spec.validate()
        .map_err(|error| crate::Error(format!("Invalid projected widget {widget_id}: {error}")))?;
    Ok(Surface {
        id: widget_id,
        title: bound_text(&title, 128),
        content: SurfaceContent::Widget { spec },
        presentation: Default::default(),
        inputs: Vec::new(),
    })
}

fn widget_data(
    spec: &serde_json::Map<String, Value>,
    fallback_source: Option<&str>,
    observed_at: Option<&str>,
    refresh_ms: Option<u64>,
) -> WidgetData {
    let raw = spec.get("data").and_then(Value::as_object);
    let state = raw
        .and_then(|data| data.get("state"))
        .and_then(Value::as_str)
        .map(data_state)
        .unwrap_or(WidgetDataState::Ready);
    let source = raw
        .and_then(|data| data.get("source"))
        .and_then(Value::as_str)
        .or(fallback_source)
        .filter(|value| !value.is_empty())
        .map(|value| bound_text(value, 256));
    let detail = raw
        .and_then(|data| data.get("detail"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(|value| bound_text(value, 4096));
    let observed = raw
        .and_then(|data| data.get("observed_at"))
        .and_then(Value::as_str)
        .and_then(normalize_observed_at)
        .or_else(|| observed_at.map(str::to_owned));
    let window = raw
        .and_then(|data| data.get("window"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(|value| bound_text(value, 128));
    let _ = refresh_ms;
    let provenance = raw
        .and_then(|data| data.get("provenance"))
        .and_then(Value::as_str)
        .map(|value| match value {
            "live" => Provenance::Live,
            "demo" => Provenance::Demo,
            "sample" => Provenance::Sample,
            "snapshot" => Provenance::Snapshot,
            _ => Provenance::Snapshot,
        })
        .unwrap_or(Provenance::Snapshot);
    WidgetData {
        state,
        source,
        observed_at: observed,
        window,
        detail,
        provenance,
    }
}

fn data_state(value: &str) -> WidgetDataState {
    match value {
        "ok" | "ready" => WidgetDataState::Ready,
        "loading" => WidgetDataState::Loading,
        "no_data" | "no-data" | "unavailable" => WidgetDataState::NoData,
        "stale" => WidgetDataState::Stale,
        "partial" => WidgetDataState::Partial,
        "disconnected" => WidgetDataState::Disconnected,
        "error" => WidgetDataState::Error,
        _ => WidgetDataState::Error,
    }
}

fn status_level(value: &str) -> StatusLevel {
    match value {
        "good" | "ok" | "success" => StatusLevel::Good,
        "warning" | "warn" => StatusLevel::Warning,
        "critical" | "bad" | "error" => StatusLevel::Critical,
        _ => StatusLevel::Neutral,
    }
}

fn translate_placements(
    raw: &Value,
    surface_ids: &[String],
    page_id: &str,
) -> crate::Result<Layout> {
    let placements = raw.as_array().ok_or_else(|| {
        crate::Error(format!(
            "Hysteresis page {page_id} placements must be an array"
        ))
    })?;
    if placements.is_empty() {
        return Err(crate::Error(format!(
            "Hysteresis page {page_id} placements must not be empty"
        )));
    }
    let mut mapped = Vec::with_capacity(placements.len());
    for item in placements {
        let item = item.as_object().ok_or_else(|| {
            crate::Error(format!(
                "Hysteresis placement in {page_id} is not an object"
            ))
        })?;
        let surface_id = item
            .get("surface_id")
            .and_then(Value::as_str)
            .or_else(|| item.get("id").and_then(Value::as_str))
            .ok_or_else(|| {
                crate::Error(format!(
                    "Hysteresis placement in {page_id} has no surface id"
                ))
            })?;
        if !surface_ids.iter().any(|id| id == surface_id) {
            return Err(crate::Error(format!(
                "Hysteresis placement in {page_id} names surface {surface_id} not on the page"
            )));
        }
        let bounds = item
            .get("bounds")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                crate::Error(format!(
                    "Hysteresis placement {surface_id} in {page_id} has no bounds"
                ))
            })?;
        let number = |key: &str| -> crate::Result<f32> {
            bounds
                .get(key)
                .and_then(Value::as_f64)
                .map(|value| value as f32)
                .ok_or_else(|| {
                    crate::Error(format!(
                        "Hysteresis placement {surface_id} bounds.{key} is not numeric"
                    ))
                })
        };
        mapped.push(Placement {
            surface_id: surface_id.to_owned(),
            bounds: NormalizedRect {
                x: number("x")?,
                y: number("y")?,
                width: number("width")?,
                height: number("height")?,
            },
            layer: item.get("layer").and_then(Value::as_i64).unwrap_or(0) as i32,
        });
    }
    Ok(Layout::Canvas { placements: mapped })
}

fn fallback_layout(surface_ids: &[String]) -> Layout {
    match surface_ids {
        [] => Layout::Empty,
        [one] => Layout::Surface {
            surface_id: one.clone(),
        },
        many => {
            let columns = if many.len() == 1 { 1 } else { 2 };
            let rows = many.len().div_ceil(columns);
            let width = (1.0 - 2.0 * GRID_MARGIN - GRID_GAP * (columns.saturating_sub(1)) as f32)
                / columns as f32;
            let height = (1.0 - 2.0 * GRID_MARGIN - GRID_GAP * (rows.saturating_sub(1)) as f32)
                / rows as f32;
            let placements = many
                .iter()
                .enumerate()
                .map(|(index, surface_id)| {
                    let column = index % columns;
                    let row = index / columns;
                    Placement {
                        surface_id: surface_id.clone(),
                        bounds: NormalizedRect {
                            x: GRID_MARGIN + column as f32 * (width + GRID_GAP),
                            y: GRID_MARGIN + row as f32 * (height + GRID_GAP),
                            width,
                            height,
                        },
                        layer: 0,
                    }
                })
                .collect();
            Layout::Canvas { placements }
        }
    }
}

fn projection_project_id(scope: &str, desktop: &str, selected_project: Option<&str>) -> String {
    // Project scope uses the canonical project identity directly. The Hysteresis
    // runtime presents canonical projects; a dashboard/view collection must not
    // invent a synthetic product project such as `hysteresis-tv-*`. Desktop scope
    // is not a project and retains a presentation-only transport id.
    let scope_part = if scope == "project" {
        selected_project.unwrap_or("unknown")
    } else {
        "desktop"
    };
    let mut slug = if scope == "project" {
        scope_part.to_owned()
    } else {
        format!("hysteresis-tv-{}-{scope_part}", desktop)
    };
    slug = slug
        .chars()
        .map(|character| {
            let lower = character.to_ascii_lowercase();
            if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
                lower
            } else {
                '-'
            }
        })
        .collect::<String>();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_owned();
    let mut bounded = slug.chars().take(64).collect::<String>();
    while bounded.ends_with('-') {
        bounded.pop();
    }
    if bounded.is_empty() {
        "hysteresis-tv".to_owned()
    } else {
        bounded
    }
}

fn require_str(
    object: &serde_json::Map<String, Value>,
    key: &str,
    expected: &str,
) -> crate::Result<()> {
    let actual = object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| crate::Error(format!("Hysteresis projection missing {key}")))?;
    if actual != expected {
        return Err(crate::Error(format!(
            "Hysteresis projection {key} must be {expected:?}, got {actual:?}"
        )));
    }
    Ok(())
}

fn require_string(object: &serde_json::Map<String, Value>, key: &str) -> crate::Result<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| crate::Error(format!("Hysteresis projection missing string {key}")))
}

fn optional_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> crate::Result<Option<String>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(crate::Error(format!(
            "Hysteresis projection field {key} must be a string"
        ))),
    }
}

fn require_u64(object: &serde_json::Map<String, Value>, key: &str) -> crate::Result<u64> {
    object
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| crate::Error(format!("Hysteresis projection missing integer {key}")))
}

fn scalar_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn bound_text(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_owned();
    }
    if max_bytes <= 1 {
        return "…".chars().take(max_bytes).collect();
    }
    let mut end = max_bytes - '…'.len_utf8();
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &value[..end])
}

/// The Android status view expects `yyyy-MM-dd'T'HH:mm:ss.SSS'Z'`. Canonical
/// Soil/kernel timestamps use RFC3339 with a numeric offset and no fraction.
/// Keep only the exact observed UTC instant fields (no clock substitution).
fn normalize_observed_at(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() < 19
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    if !(0..19).all(|index| {
        index == 4
            || index == 7
            || index == 10
            || index == 13
            || index == 16
            || bytes[index].is_ascii_digit()
    }) {
        return None;
    }
    let tail = &raw[19..];
    let valid_tail = tail.is_empty()
        || tail.starts_with('Z')
        || tail.starts_with('.')
        || (tail.starts_with('+') || tail.starts_with('-'));
    if !valid_tail {
        return None;
    }
    Some(format!("{}.000Z", &raw[..19]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        serde_json::json!({
            "schema_version": 1,
            "schema": "fpl.hysteresis.workspace@1",
            "id": "hysteresis-project-live",
            "scope": "project",
            "desktop": "fpl",
            "space": "project",
            "revision": 900,
            "selected_project": "verk-social-1",
            "freshness": {
                "read_at": "2026-12-17T23:35:49+00:00",
                "source_revision_ms": 900,
                "stale_after_ms": 15000,
                "note": "test"
            },
            "refresh_ms": 15000,
            "pages": [
                {"id": "overview", "title": "Project overview", "widgets": ["tree", "child"]},
                {"id": "activity", "title": "Activity", "widgets": ["activity", "agents"]}
            ],
            "widgets": {
                "tree": {"spec": {
                    "schema": "soil.mu.plot.v1",
                    "kind": "bars",
                    "title": "FPL → Verk → Social-1",
                    "source": "soil:records/scan fpl/avery/marbles · no keyword ownership",
                    "series": [{"name": "parent vs exact child", "points": [
                        {"x": 0, "y": 3, "id": "verk", "label": "verk rollup"},
                        {"x": 1, "y": 3, "id": "verk-social-1", "label": "exact"}
                    ]}],
                    "table": [
                        {"id": "root:fpl", "label": "FPL Desktop", "series": "tree", "x": "fpl", "y": "root"},
                        {"id": "parent:verk", "label": "  Verk", "series": "parent", "x": 3, "y": "rollup · 3 issues"},
                        {"id": "child:verk-social-1", "label": "    Social-1", "series": "child", "x": 3, "y": "exact id verk-social-1 · project record available"}
                    ]
                }},
                "child": {"spec": {
                    "schema": "soil.mu.plot.v1",
                    "kind": "bars",
                    "title": "Social-1 · selected child dashboard",
                    "source": "soil:records/scan fpl/avery/marbles",
                    "series": [{"name": "exact", "points": [{"x": 0, "y": 2}]}],
                    "table": [{"id": "child", "label": "Social-1 → verk-social-1", "x": "available", "y": "exact project identity"}]
                }},
                "activity": {"spec": {
                    "schema": "soil.mu.plot.v1",
                    "kind": "line",
                    "title": "FPL Desktop · Marbles activity · 14d",
                    "source": "soil:records/scan fpl/avery/marbles",
                    "y-label": "events",
                    "series": [
                        {"name": "created", "points": [{"x": 0, "y": 1}, {"x": 1, "y": 2}]},
                        {"name": "closed", "points": [{"x": 0, "y": 0}, {"x": 1, "y": 1}]}
                    ],
                    "table": []
                }},
                "agents": {"spec": {
                    "schema": "soil.mu.status_list.v1",
                    "kind": "status_list",
                    "title": "FPL · Directors and workers",
                    "source": "soil:records/scan theseus:agents · 2 observed agents · read 2026-12-17T23:35:49+00:00",
                    "nodes": [
                        {"label": "director:mycelium-program", "state": "warning", "detail": "running · task mcp-5746c1b4a8c3398c"},
                        {"label": "worker", "state": "good", "detail": "done · updated 2026-12-17T23:30:00+00:00"}
                    ],
                    "data": {"state": "ok", "source": "soil:records/scan theseus:agents"}
                }}
            }
        })
        .to_string()
    }

    #[test]
    fn projects_canonical_mu_widgets_and_pages_for_existing_tv() {
        let document = project(&fixture()).unwrap();
        assert_eq!(document.id, "verk-social-1");
        assert_eq!(document.project_id, "verk-social-1");
        assert_eq!(document.revision, 900);
        assert_eq!(document.surfaces.len(), 4);
        assert_eq!(document.pages.len(), 1);
        assert_eq!(document.pages[0].name, "Activity");
        assert_eq!(document.active_page, 0);

        let tree = document.surfaces.iter().find(|s| s.id == "tree").unwrap();
        let SurfaceContent::Widget { spec } = &tree.content else {
            panic!("expected widget surface");
        };
        assert!(matches!(spec.kind, WidgetKind::RankedBar { .. }));
        assert_eq!(spec.data.state, WidgetDataState::Ready);
        assert_eq!(
            spec.data.observed_at.as_deref(),
            Some("2026-12-17T23:35:49.000Z")
        );
        let WidgetKind::RankedBar { bars, .. } = &spec.kind else {
            panic!()
        };
        assert_eq!(bars[0].label, "verk rollup");
        assert_eq!(bars[1].label, "exact");
        assert_eq!(bars[1].value, 3.0);

        let activity = document
            .surfaces
            .iter()
            .find(|s| s.id == "activity")
            .unwrap();
        let SurfaceContent::Widget { spec } = &activity.content else {
            panic!()
        };
        assert!(matches!(spec.kind, WidgetKind::TimeSeries { .. }));
        let WidgetKind::TimeSeries { series, unit, .. } = &spec.kind else {
            panic!()
        };
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].label, "created");
        assert_eq!(unit.as_deref(), Some("events"));

        let agents = document.surfaces.iter().find(|s| s.id == "agents").unwrap();
        let SurfaceContent::Widget { spec } = &agents.content else {
            panic!()
        };
        assert!(matches!(spec.kind, WidgetKind::StatusList { nodes: _, .. }));
        assert_eq!(spec.data.state, WidgetDataState::Ready);
        assert_eq!(
            spec.data.source.as_deref(),
            Some("soil:records/scan theseus:agents")
        );
        assert_eq!(spec.data.provenance, Provenance::Snapshot);
    }

    #[test]
    fn honors_canonical_placements_and_clamps_oversized_text() {
        let mut value: Value = serde_json::from_str(&fixture()).unwrap();
        value["pages"][0]["placements"] = serde_json::json!([
            {"surface_id": "tree", "bounds": {"x": 0.02, "y": 0.1, "width": 0.45, "height": 0.8}, "layer": 1},
            {"surface_id": "child", "bounds": {"x": 0.5, "y": 0.1, "width": 0.48, "height": 0.8}}
        ]);
        value["widgets"]["agents"]["spec"]["title"] = Value::String("T".repeat(400));
        value["widgets"]["agents"]["spec"]["nodes"][0]["detail"] = Value::String("d".repeat(400));
        let document = project(&value.to_string()).unwrap();
        let Layout::Canvas { placements } = &document.layout else {
            panic!("expected canonical placements");
        };
        assert_eq!(placements[0].surface_id, "tree");
        assert_eq!(placements[0].layer, 1);
        assert_eq!(placements[1].surface_id, "child");
        let agents = document.surfaces.iter().find(|s| s.id == "agents").unwrap();
        assert!(agents.title.len() <= 128);
        let SurfaceContent::Widget { spec } = &agents.content else {
            panic!()
        };
        assert!(spec.validate().is_ok());
    }

    #[test]
    fn rejects_unknown_schema_widget_or_page_reference() {
        let mut value: Value = serde_json::from_str(&fixture()).unwrap();
        value["schema"] = Value::String("other@1".into());
        assert!(project(&value.to_string()).is_err());

        let mut value: Value = serde_json::from_str(&fixture()).unwrap();
        value["widgets"]["tree"]["spec"]["schema"] = Value::String("soil.mu.unknown.v1".into());
        assert!(project(&value.to_string()).is_err());

        let mut value: Value = serde_json::from_str(&fixture()).unwrap();
        value["pages"][0]["widgets"] = serde_json::json!(["missing"]);
        assert!(project(&value.to_string()).is_err());
    }

    #[test]
    fn imported_snapshot_status_survives_endpoint_snapshot_without_transient_frames() {
        let document = project(&fixture()).unwrap();
        let catalog = serde_json::json!({
            "schema_version": 1,
            "projects": [{
                "id": document.project_id,
                "name": "Hysteresis TV",
                "theme": {"source": "coherence", "mode": "dark", "accent": "info"},
                "resources": []
            }]
        });
        let checkpoint = serde_json::json!({
            "schema_version": 1,
            "owner": "emulator",
            "revision": 2,
            "projection": {
                "catalog": catalog,
                "documents": [document.clone()],
                "selected": document.project_id
            }
        });
        let endpoint =
            crate::endpoint::Endpoint::restore("emulator", &checkpoint.to_string()).unwrap();
        let snapshot = endpoint.snapshot();
        let surfaces = snapshot["document"]["surfaces"].as_array().unwrap();
        let agents = surfaces.iter().find(|s| s["id"] == "agents").unwrap();
        assert_eq!(agents["content"]["spec"]["data"]["state"], "ready");
        assert_eq!(agents["content"]["spec"]["data"]["provenance"], "snapshot");
    }

    #[test]
    fn mu_gallery_project_projects_all_pages_and_shared_widget_kinds() {
        let document = project(include_str!(
            "../../../config/deploy/firetv/mu-gallery.json"
        ))
        .unwrap();
        assert_eq!(document.id, "mycelium");
        assert_eq!(document.project_id, "mycelium");
        // Seven gallery pages total: the first is `layout`, the rest are
        // `pages` (see WorkspaceDocument::layouts).
        assert_eq!(document.layouts().count(), 7);
        assert_eq!(document.pages.len(), 6);
        assert_eq!(document.surfaces.len(), 27);
        let mut kinds = BTreeSet::new();
        for surface in &document.surfaces {
            let SurfaceContent::Widget { spec } = &surface.content else {
                panic!("expected widget surface");
            };
            kinds.insert(match &spec.kind {
                WidgetKind::StatusList { .. } => "status_list",
                WidgetKind::EventLog { .. } => "event_log",
                WidgetKind::RichCard { .. } => "rich_card",
                WidgetKind::TimeSeries { .. } => "time_series",
                WidgetKind::RankedBar { .. } => "ranked_bar",
                WidgetKind::MetricBoard { .. } => "metric_board",
                WidgetKind::SpanTimeline { .. } => "span_timeline",
                WidgetKind::StateTimeline { .. } => "state_timeline",
                WidgetKind::NetworkTopology { .. } => "network_topology",
                _ => "other",
            });
        }
        for expected in [
            "status_list",
            "event_log",
            "rich_card",
            "time_series",
            "ranked_bar",
            "metric_board",
            "span_timeline",
        ] {
            assert!(kinds.contains(expected), "missing {expected}: {kinds:?}");
        }
        // Kiosk data honesty: no fixture/sample tile remains in the gallery.
        for surface in &document.surfaces {
            let SurfaceContent::Widget { spec } = &surface.content else {
                panic!("expected widget surface");
            };
            assert_ne!(spec.data.provenance, Provenance::Sample);
            if let Some(source) = spec.data.source.as_deref() {
                assert!(!source.to_ascii_uppercase().contains("FIXTURE"), "{}", surface.id);
            }
        }
        // Visible tile chrome stays clean: no stale/snapshot/revision labels.
        for surface in &document.surfaces {
            let lower = surface.title.to_ascii_lowercase();
            for banned in ["stale", "snapshot", "observed", "unavailable in kiosk"] {
                assert!(!lower.contains(banned), "tile title leaked {banned:?}: {}", surface.title);
            }
        }
        let fleet = document
            .surfaces
            .iter()
            .find(|surface| surface.id == "fleet-status")
            .unwrap();
        let SurfaceContent::Widget { spec } = &fleet.content else {
            panic!()
        };
        assert!(matches!(spec.data.provenance, Provenance::Snapshot | Provenance::Live));
        let summary = document
            .surfaces
            .iter()
            .find(|surface| surface.id == "project-summary")
            .unwrap();
        let SurfaceContent::Widget { spec } = &summary.content else {
            panic!()
        };
        assert!(matches!(spec.data.provenance, Provenance::Snapshot | Provenance::Live));
        assert!(
            spec.data
                .source
                .as_deref()
                .unwrap()
                .contains("fpl/avery/marbles")
        );
        for layout in document.layouts() {
            let Layout::Canvas { placements } = layout else {
                panic!("gallery pages must tile");
            };
            assert!(!placements.is_empty());
        }
    }

    #[test]
    fn adapter_document_round_trips_through_shared_session_import() {
        let document = project(&fixture()).unwrap();
        let catalog = serde_json::json!({
            "schema_version": 1,
            "projects": [{
                "id": "television",
                "name": "Television",
                "theme": {"source": "coherence", "mode": "dark", "accent": "info"},
                "resources": []
            }]
        })
        .to_string();
        let mut session = crate::session::Workspaces::from_catalog(&catalog, "television").unwrap();
        session.import_document(&document, true).unwrap();
        assert_eq!(session.selected(), document.project_id);
        assert_eq!(session.document(), Some(&document));
    }
}
