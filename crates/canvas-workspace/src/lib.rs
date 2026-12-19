//! Renderer-independent Canvas workspace documents.
//!
//! This crate owns durable presentation intent. Renderers own decoded assets,
//! frame state, GPU allocations, windows, and other reconstructible state.

use canvas_core::{Catalog, ResourceKind, ThemeSelection, is_declared_contract};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

pub mod audio;
pub mod background_shaders;
pub mod chart;
pub mod dashboard;
pub mod endpoint;
pub mod focus;
pub mod hysteresis_projection;
pub mod mu_surface;
pub mod observer;
pub mod session;
pub mod view;

pub const SCHEMA_VERSION: u32 = 1;
const MAX_ITEMS: usize = canvas_core::workspace_layout::MAX_ITEMS;
const MAX_GRADIENT_STOPS: usize = 8;
pub const MAX_CANVAS_PADDING: u16 = 96;
pub const MAX_SURFACE_GAP: u16 = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {}

impl From<canvas_core::Error> for Error {
    fn from(error: canvas_core::Error) -> Self {
        Self(error.0)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn check(ok: bool, message: impl Into<String>) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error(message.into()))
    }
}

#[doc(hidden)]
pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[doc(hidden)]
pub fn contract(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'-' | b'_' | b'.' | b'/')
        })
}

#[doc(hidden)]
pub fn visible(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 16_384
        && !value.chars().any(|character| character.is_control())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WorkspaceDocument {
    pub schema_version: u32,
    pub id: String,
    pub project_id: String,
    pub revision: u64,
    pub theme: ThemeRef,
    #[serde(default)]
    pub background: Background,
    #[serde(default)]
    pub chrome: SurfaceChrome,
    pub surfaces: Vec<Surface>,
    /// The first page's arrangement.
    ///
    /// Kept as a bare field rather than folded into `pages` because
    /// `deny_unknown_fields` means a document that dropped it would not
    /// deserialize at all, and the store upgrade runs *after* parsing — every
    /// saved workspace would have become unreadable to reach a tidier shape.
    /// Pages are additive instead, so a document written before they existed
    /// loads unchanged.
    pub layout: Layout,
    /// Arrangements beyond the first, over the same surface pool.
    ///
    /// Pages partition the *layout*, never the surfaces: everything stays in
    /// `surfaces` whichever page is showing, so a parked surface keeps its
    /// decoded frame and its stream binding and a switch costs nothing.
    /// Splitting the pool instead would tear down and restart a stream on
    /// every switch, which is the flicker pages exist to avoid.
    #[serde(default)]
    pub pages: Vec<Page>,
    /// Which page is showing. 0 is `layout`; n is `pages[n - 1]`.
    ///
    /// That off-by-one is why readers go through [`WorkspaceDocument::active_layout`]
    /// instead of indexing: out of range resolves to the first page rather
    /// than panicking, so a document from a build with more pages still draws.
    #[serde(default)]
    pub active_page: usize,
    #[serde(default)]
    pub bindings: Vec<DataBinding>,
    #[serde(default)]
    pub focused_surface_id: Option<String>,
}

/// One named arrangement within a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Page {
    pub name: String,
    pub layout: Layout,
}

impl WorkspaceDocument {
    /// Total pages, always at least one.
    pub fn page_count(&self) -> usize {
        1 + self.pages.len()
    }

    /// The showing page, clamped into range.
    pub fn active_page_index(&self) -> usize {
        if self.active_page < self.page_count() {
            self.active_page
        } else {
            0
        }
    }

    pub fn active_layout(&self) -> &Layout {
        match self.active_page_index().checked_sub(1) {
            None => &self.layout,
            Some(index) => &self.pages[index].layout,
        }
    }

    pub fn active_layout_mut(&mut self) -> &mut Layout {
        match self.active_page_index().checked_sub(1) {
            None => &mut self.layout,
            Some(index) => &mut self.pages[index].layout,
        }
    }

    /// Display name of a page. The first is "Main" unless a document says
    /// otherwise, which keeps every pre-pages workspace labelled sensibly.
    pub fn page_name(&self, index: usize) -> &str {
        match index.checked_sub(1) {
            None => "Main",
            Some(index) => self
                .pages
                .get(index)
                .map(|page| page.name.as_str())
                .unwrap_or("Main"),
        }
    }

    pub fn active_page_name(&self) -> &str {
        self.page_name(self.active_page_index())
    }

    /// Move `delta` pages, wrapping at both ends.
    ///
    /// Wrapping rather than clamping so a two-page board toggles with one key
    /// instead of stranding you on the last page.
    pub fn step_page(&mut self, delta: i32) -> usize {
        let count = self.page_count() as i32;
        let current = self.active_page_index() as i32;
        self.active_page = (current + delta).rem_euclid(count) as usize;
        self.active_page
    }

    /// Every layout in the document, active or parked.
    ///
    /// Anything that asks "is this surface still referenced?" must consult all
    /// pages — a surface parked on page two is live, not orphaned.
    pub fn layouts(&self) -> impl Iterator<Item = &Layout> {
        std::iter::once(&self.layout).chain(self.pages.iter().map(|page| &page.layout))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SurfaceChrome {
    #[serde(default)]
    pub title: SurfaceTitleMode,
    #[serde(default = "default_canvas_padding")]
    pub canvas_padding: u16,
    #[serde(default = "default_surface_gap")]
    pub surface_gap: u16,
}

/// Breathing room at the wall's edge. Non-zero so a fresh arrangement is not
/// four rectangles welded to the display bezel — flush edges read as a bug and
/// feel mechanical. Well under `MAX_CANVAS_PADDING`, and `surface_layout_metrics`
/// still clamps it for tiny windows.
pub const fn default_canvas_padding() -> u16 {
    24
}

/// Mullion between neighbouring surfaces. Half is applied to each facing edge,
/// so two adjacent tiles meet with a full `surface_gap` of quiet between them.
pub const fn default_surface_gap() -> u16 {
    12
}

impl Default for SurfaceChrome {
    fn default() -> Self {
        Self {
            title: SurfaceTitleMode::default(),
            canvas_padding: default_canvas_padding(),
            surface_gap: default_surface_gap(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SurfaceTitleMode {
    Hidden,
    /// Read-only shell chrome: retain surface identity without advertising
    /// pointer actions that make no sense on a wall or kiosk display.
    Presentation,
    #[default]
    Focused,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ThemeRef {
    Project,
    /// A workspace-local selection from the bounded native theme catalog.
    Selection {
        theme: ThemeSelection,
    },
}

/// Backgrounds carry the same version boundary as [`SurfaceContent`], and for
/// the same reason: a `shader_id` this build has never heard of once made every
/// client unable to parse *any* control reply, so `canvas_inspect`, every MCP
/// write and `canvasctl` all failed together against a store a newer Canvas had
/// written. A cosmetic value took down the whole control plane.
///
/// The boundary sits at two depths here as well. `shader` is a kind this build
/// owns, but the shader *inside* it may belong to a newer one; that degrades to
/// [`Background::Unsupported`], retained verbatim and written back untouched.
/// A malformed *known* background still fails loudly -- that is a mistake, not a
/// version.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Background {
    /// Use the renderer's default appearance. The desktop bundles Undergrowth;
    /// other renderers may derive a gradient from the Coherence project theme.
    #[default]
    Theme,
    Solid {
        color: [u8; 4],
    },
    Gradient {
        angle_degrees: f32,
        stops: Vec<GradientStop>,
    },
    Image {
        asset: AssetRef,
        fit: BackgroundFit,
    },
    Shader {
        shader_id: BackgroundShader,
        speed: f32,
    },
    /// A background from a newer Canvas, kept exactly as written.
    #[serde(untagged)]
    Unsupported(serde_json::Value),
}

/// The `kind` tags this build can draw. Anything else is a newer Canvas.
const KNOWN_BACKGROUND_KINDS: [&str; 5] = ["theme", "solid", "gradient", "image", "shader"];

impl<'de> Deserialize<'de> for Background {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let raw = serde_json::Value::deserialize(deserializer)?;
        let tag = raw
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| D::Error::custom("Canvas background needs a kind"))?;
        if !KNOWN_BACKGROUND_KINDS.contains(&tag) {
            return Ok(Self::Unsupported(raw));
        }
        // The second depth: `shader` is ours, the shader named inside it may not
        // be. Without this a newer shader is indistinguishable from a malformed
        // known background and takes every control reply down with it, which is
        // how `star-nest` blinded the control plane.
        if tag == "shader"
            && raw
                .get("shader_id")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|id| !is_known_shader(id))
        {
            return Ok(Self::Unsupported(raw));
        }
        KnownBackground::deserialize(&raw)
            .map(KnownBackground::into_background)
            .map_err(D::Error::custom)
    }
}

/// Asking serde rather than a second list: a hand-written name table would drift
/// from the enum's own `rename_all` the first time a shader is added.
fn is_known_shader(id: &str) -> bool {
    serde_json::from_value::<BackgroundShader>(serde_json::Value::String(id.to_owned())).is_ok()
}

/// The derived shape, so the variant list is not written twice.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum KnownBackground {
    Theme,
    Solid {
        color: [u8; 4],
    },
    Gradient {
        angle_degrees: f32,
        stops: Vec<GradientStop>,
    },
    Image {
        asset: AssetRef,
        fit: BackgroundFit,
    },
    Shader {
        shader_id: BackgroundShader,
        speed: f32,
    },
}

impl KnownBackground {
    fn into_background(self) -> Background {
        match self {
            Self::Theme => Background::Theme,
            Self::Solid { color } => Background::Solid { color },
            Self::Gradient {
                angle_degrees,
                stops,
            } => Background::Gradient {
                angle_degrees,
                stops,
            },
            Self::Image { asset, fit } => Background::Image { asset, fit },
            Self::Shader { shader_id, speed } => Background::Shader { shader_id, speed },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum BackgroundShader {
    CatToyBall,
    DvdBounce,
    Tidepool,
    AuroraDrift,
    DuskEmber,
    SlowRipple,
    Spirales,
    FloatingRectangles,
    SmokeRings,
    Flame,
    Meme,
    StarNest,
}

impl BackgroundShader {
    pub const ALL: [Self; 12] = [
        Self::CatToyBall,
        Self::DvdBounce,
        Self::Tidepool,
        Self::AuroraDrift,
        Self::DuskEmber,
        Self::SlowRipple,
        Self::Spirales,
        Self::FloatingRectangles,
        Self::SmokeRings,
        Self::Flame,
        Self::Meme,
        Self::StarNest,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GradientStop {
    pub offset: f32,
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum BackgroundFit {
    Cover,
    Contain,
    Stretch,
    Center,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Surface {
    pub id: String,
    pub title: String,
    pub content: SurfaceContent,
    /// How this surface presents its own frame. Standard keeps the workspace's
    /// titlebar policy; chromeless is edge-to-edge content with no permanent
    /// controls; immersive is borderless and shadowless. Policy still belongs
    /// to the desktop owner -- this is only durable presentation intent.
    #[serde(default, skip_serializing_if = "SurfacePresentation::is_standard")]
    pub presentation: SurfacePresentation,
    #[serde(default)]
    pub inputs: Vec<InputPort>,
}

/// Per-surface presentation modes. The native host owns rendering and input
/// plumbing; where a surface is allowed to move, dock, or take focus remains
/// the Hysteresis/Soil policy owner's decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SurfacePresentation {
    /// Workspace titlebar policy applies (the existing behaviour).
    #[default]
    Standard,
    /// Edge-to-edge content, rounded clipped corners, subtle shadow, and no
    /// permanent controls. The surface remains a normal window for input and
    /// Hysteresis placement.
    Chromeless,
    /// Borderless and shadowless. Reserved for a surface the policy owner has
    /// deliberately made immersive.
    Immersive,
}

impl SurfacePresentation {
    pub const fn is_standard(&self) -> bool {
        matches!(self, Self::Standard)
    }
}

/// Surface kinds this build understands, plus everything it does not.
///
/// A closed enum here used to mean that one unrecognized `kind` anywhere in a
/// workspace made the entire store unloadable — Canvas panicked on startup
/// against a store written by a newer build, and the workspace adapter could not
/// parse *any* control reply because it had never heard of `widget`. Neither
/// failure was confined to the surface that caused it.
///
/// A kind is a version boundary, not a typo. Unknown ones are retained verbatim
/// in [`SurfaceContent::Unsupported`] and drawn as a placeholder, so an older
/// binary degrades one tile instead of refusing to run — and writes the original
/// back untouched rather than destroying a widget it could not draw.
///
/// Malformed *known* kinds still fail loudly; that is a mistake, not a version.
/// How a native media surface fills the content rectangle the workspace
/// allocated to it. Layout always owns the rectangle; this only chooses which
/// part of the source pixels are sampled into that rectangle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SurfaceFit {
    /// Fill the allocated rectangle and crop overflow. Use for interactive
    /// desktops that should occupy their whole slot.
    Cover,
    /// Preserve the whole source frame and shrink-wrap the visible window to
    /// it, leaving unused allocation as desktop. Default for camera and other
    /// content surfaces; also preserves required attribution.
    #[default]
    Fit,
    /// Fill the allocated rectangle without preserving source aspect.
    Stretch,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SurfaceContent {
    ProjectResource {
        resource_id: String,
    },
    Asset {
        asset: AssetRef,
    },
    Chart {
        chart: chart::ChartDocument,
    },
    Widget {
        spec: canvas_widgets::WidgetSpec,
    },
    Scene {
        scene: Scene,
    },
    Terminal {
        resource_id: String,
    },
    Stream {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matte: Option<fpl_gfx::video_matte::VideoMatte>,
    },
    /// A frame-replaying raster surface: the host reloads
    /// `<runtime dir>/frames/<source_id>.jpg` whenever its bytes change.
    /// Producers (e.g. `canvas-frigate`) own transport and decoding; the
    /// screen stays dumb. `source_id` is a name, never a path, so a document
    /// cannot steer the host at arbitrary files.
    LiveImage {
        source_id: String,
        #[serde(default)]
        fit: SurfaceFit,
        /// Explicit corner policy. `None` uses the shell default; `Some(0.0)`
        /// is a declared safe-fit that must not clip protected attribution.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius: Option<f32>,
    },
    /// Hardware-decoded, transport-neutral video. The media edge publishes a
    /// fixed-size RGBA frame in the volatile runtime directory; Canvas owns
    /// scaling, clipping, chrome, layout, and GPU presentation.
    LiveVideo {
        source_id: String,
        width: u32,
        height: u32,
        /// This producer accepts `canvas.model.camera.v1` poses.
        /// Defaults false so cameras, games and browser video do not expose
        /// controls that cannot affect them.
        #[serde(default, skip_serializing_if = "is_false")]
        orbitable: bool,
        /// Show build-history controls for model streams that accept a step
        /// cursor in their camera state.
        #[serde(default, skip_serializing_if = "is_false")]
        timeline: bool,
        #[serde(default)]
        fit: SurfaceFit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius: Option<f32>,
    },
    /// A Spore or host producer presenting frames through the Soil WebGPU
    /// bridge (`soil:canvas-gpu`). `source_id` names a host-held lease, never a
    /// path, device handle, or swapchain. The host owns extent and composition.
    Gpu {
        source_id: String,
        width: u32,
        height: u32,
        #[serde(default = "default_gpu_format")]
        format: String,
        #[serde(default)]
        revision: u64,
    },
    /// Producer-owned pixels registered over Canvas's owner-local external
    /// surface socket. Dimensions, format, synchronization, and native handles
    /// belong to the volatile registration; the document persists only this
    /// stable source id.
    ExternalSurface {
        source_id: String,
    },
    /// A line of text the wall can send somewhere.
    ///
    /// Canvas does not interpret it and does not know what `target` can do: the
    /// surface spools what was typed and a bridge publishes it on the bus, so
    /// the tools that answer stay replaceable and the wall stays a display. A
    /// prompt that reached into transmog or lob directly would make Canvas a
    /// client of both and break the moment either changed.
    ///
    /// `target` is an identifier rather than an address for the same reason a
    /// `live_video` source is a name and never a path — a document must not be
    /// able to steer the host at something of its choosing.
    Prompt {
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        /// Which of the target's sessions this surface talks to.
        ///
        /// `None` means "whichever session that target considers current",
        /// resolved by the tool rather than pinned here — a session id is
        /// ephemeral, so a document that always named one would go stale the
        /// moment the session ended and would mirror that staleness to every
        /// other screen. Pinning is for when you deliberately want *this*
        /// board watching *that* session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        /// Optional creation modes presented before composition. Empty keeps
        /// the original direct-prompt behavior.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        task_kinds: Vec<String>,
        /// Optional delivery target per creation mode. Kinds absent from this
        /// map use the prompt's default `target` for backward compatibility.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        task_targets: BTreeMap<String, String>,
    },
    /// Content from a newer Canvas, kept exactly as written.
    #[serde(untagged)]
    Unsupported(serde_json::Value),
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The `kind` tags this build can render. Anything else is a newer Canvas.
const KNOWN_SURFACE_KINDS: [&str; 12] = [
    "project_resource",
    "asset",
    "chart",
    "widget",
    "scene",
    "terminal",
    "stream",
    "live_image",
    "live_video",
    "external_surface",
    "prompt",
    "gpu",
];

impl SurfaceContent {
    /// The wire tag, including for content this build cannot render.
    pub fn kind_tag(&self) -> &str {
        match self {
            Self::ProjectResource { .. } => "project_resource",
            Self::Asset { .. } => "asset",
            Self::Chart { .. } => "chart",
            Self::Widget { .. } => "widget",
            Self::Scene { .. } => "scene",
            Self::Terminal { .. } => "terminal",
            Self::Stream { .. } => "stream",
            Self::LiveImage { .. } => "live_image",
            Self::LiveVideo { .. } => "live_video",
            Self::Gpu { .. } => "gpu",
            Self::ExternalSurface { .. } => "external_surface",
            Self::Prompt { .. } => "prompt",
            Self::Unsupported(raw) => raw
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown"),
        }
    }

    /// What a placeholder should say, or `None` when this build can draw it.
    pub fn unsupported_reason(&self) -> Option<String> {
        match self {
            Self::Unsupported(_) => Some(format!(
                "unsupported surface \u{201c}{}\u{201d} — this Canvas is older than this workspace",
                self.kind_tag()
            )),
            // A widget kind this build does not know fails `Widget`'s own parse
            // and arrives here as `Unsupported`, so there is nothing extra to
            // detect: the same placeholder covers both depths.
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for SurfaceContent {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let raw = serde_json::Value::deserialize(deserializer)?;
        let tag = raw
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| D::Error::custom("Canvas surface content needs a kind"))?;
        if !KNOWN_SURFACE_KINDS.contains(&tag) {
            return Ok(Self::Unsupported(raw));
        }
        // The version boundary exists at two depths: `widget` is a kind this
        // build owns, but the widget *inside* it may not be. Without this a
        // newer widget kind is indistinguishable from a malformed known one and
        // takes the whole document down — which is how `rate_bars` stopped
        // Canvas from starting.
        if tag == "widget"
            && raw
                .get("spec")
                .and_then(|spec| spec.get("kind"))
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| !canvas_widgets::is_known_widget_kind(kind))
        {
            return Ok(Self::Unsupported(raw));
        }
        // A tag this build owns must parse. Degrading here would turn a typo in
        // a field name into a silently blank tile.
        Known::deserialize(&raw)
            .map(Known::into_content)
            .map_err(D::Error::custom)
    }
}

/// The derived shape, so the variant list is not written twice.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Known {
    ProjectResource {
        resource_id: String,
    },
    Asset {
        asset: AssetRef,
    },
    Chart {
        chart: chart::ChartDocument,
    },
    Widget {
        spec: canvas_widgets::WidgetSpec,
    },
    Scene {
        scene: Scene,
    },
    Terminal {
        resource_id: String,
    },
    Stream {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matte: Option<fpl_gfx::video_matte::VideoMatte>,
    },
    LiveImage {
        source_id: String,
        #[serde(default)]
        fit: SurfaceFit,
        #[serde(default)]
        corner_radius: Option<f32>,
    },
    LiveVideo {
        source_id: String,
        width: u32,
        height: u32,
        #[serde(default)]
        orbitable: bool,
        #[serde(default)]
        timeline: bool,
        #[serde(default)]
        fit: SurfaceFit,
        #[serde(default)]
        corner_radius: Option<f32>,
    },
    /// A Spore or host producer presenting frames through the Soil WebGPU
    /// bridge (`soil:canvas-gpu`). `source_id` names a host-held lease, never a
    /// path, device handle, or swapchain. The host owns extent and composition.
    Gpu {
        source_id: String,
        width: u32,
        height: u32,
        #[serde(default = "default_gpu_format")]
        format: String,
        #[serde(default)]
        revision: u64,
    },
    ExternalSurface {
        source_id: String,
    },
    Prompt {
        target: String,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        session: Option<String>,
        #[serde(default)]
        task_kinds: Vec<String>,
        #[serde(default)]
        task_targets: BTreeMap<String, String>,
    },
}

impl Known {
    fn into_content(self) -> SurfaceContent {
        match self {
            Self::ProjectResource { resource_id } => {
                SurfaceContent::ProjectResource { resource_id }
            }
            Self::Asset { asset } => SurfaceContent::Asset { asset },
            Self::Chart { chart } => SurfaceContent::Chart { chart },
            Self::Widget { spec } => SurfaceContent::Widget { spec },
            Self::Scene { scene } => SurfaceContent::Scene { scene },
            Self::Terminal { resource_id } => SurfaceContent::Terminal { resource_id },
            Self::Stream { url, matte } => SurfaceContent::Stream { url, matte },
            Self::LiveImage {
                source_id,
                fit,
                corner_radius,
            } => SurfaceContent::LiveImage {
                source_id,
                fit,
                corner_radius,
            },
            Self::LiveVideo {
                source_id,
                width,
                height,
                orbitable,
                timeline,
                fit,
                corner_radius,
            } => SurfaceContent::LiveVideo {
                source_id,
                width,
                height,
                orbitable,
                timeline,
                fit,
                corner_radius,
            },
            Self::Gpu {
                source_id,
                width,
                height,
                format,
                revision,
            } => SurfaceContent::Gpu {
                source_id,
                width,
                height,
                format,
                revision,
            },
            Self::ExternalSurface { source_id } => SurfaceContent::ExternalSurface { source_id },
            Self::Prompt {
                target,
                placeholder,
                session,
                task_kinds,
                task_targets,
            } => SurfaceContent::Prompt {
                target,
                placeholder,
                session,
                task_kinds,
                task_targets,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AssetRef {
    pub sha256: String,
    pub media_type: String,
    pub byte_length: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputPort {
    pub id: String,
    pub contract: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DataBinding {
    pub id: String,
    pub source: DataSource,
    pub target: InputTarget,
    #[serde(default)]
    pub adapter: Option<String>,
    #[serde(default)]
    pub delivery: DeliveryPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum DeliveryPolicy {
    Latest,
    Ordered {
        #[serde(default = "default_stream_batch")]
        max_batch: u16,
        #[serde(default = "default_stream_age_ms")]
        max_age_ms: u32,
    },
}

impl Default for DeliveryPolicy {
    fn default() -> Self {
        Self::Ordered {
            max_batch: default_stream_batch(),
            max_age_ms: default_stream_age_ms(),
        }
    }
}

const fn default_stream_batch() -> u16 {
    64
}
const fn default_stream_age_ms() -> u32 {
    2_000
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DataSource {
    pub owner: String,
    pub stream: String,
    pub contract: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputTarget {
    pub surface_id: String,
    pub input_id: String,
}

pub use canvas_core::workspace_layout::{Axis, Layout, NormalizedRect, Placement};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Scene {
    pub nodes: Vec<SceneNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SceneNode {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub transform: Transform3,
    pub content: NodeContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Transform3 {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for Transform3 {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        }
    }
}

/// Which Coherence role a scene label is drawn in.
///
/// A role, never RGB. A generated scene is an untrusted proposal the host still
/// has to render legibly on whatever theme it lands on, and raw colour would
/// make Lua a second style owner beside Coherence. `Primary` is the accent: the
/// library already uses it as one (see the clock's second hand in
/// `canvas-widgets/src/live.rs`), and a second name for the same fact is a
/// drift hazard waiting for someone to disagree with the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SemanticInk {
    /// Body text. The default, and the only thing a pre-`ink` scene meant.
    Text,
    Surface,
    Background,
    Muted,
    Primary,
    Success,
    Warning,
    Danger,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum NodeContent {
    Group,
    /// Theme-resolved flat panel primitive for Lua-authored 2D composition.
    Rect {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ink: Option<SemanticInk>,
        /// A literal colour, when the thing being drawn has one of its own.
        ///
        /// An application's icon is the application's colour; a launcher that
        /// recolours it into a palette makes two builds of one app look like
        /// different apps. Semantic inks stay the default so a theme still owns
        /// everything a theme should own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rgb: Option<[u8; 3]>,
        #[serde(default = "default_scene_opacity")]
        opacity: f32,
        #[serde(default)]
        radius: f32,
    },
    Text {
        text: String,
        /// Absent in scenes written before ink existed, which draw as `Text`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ink: Option<SemanticInk>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rgb: Option<[u8; 3]>,
    },
    Image {
        asset: AssetRef,
    },
    Mesh {
        asset: AssetRef,
    },
    Camera {
        projection: Projection,
    },
    Light {
        light: Light,
    },
}

fn default_scene_opacity() -> f32 {
    1.0
}

fn default_gpu_format() -> String {
    "rgba8".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Projection {
    Perspective {
        vertical_fov_degrees: f32,
        near: f32,
        far: f32,
    },
    Orthographic {
        height: f32,
        near: f32,
        far: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Light {
    Ambient { intensity: f32 },
    Directional { intensity: f32, color: [f32; 3] },
    Point { intensity: f32, color: [f32; 3] },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WorkspacePatch {
    pub schema_version: u32,
    pub workspace_id: String,
    pub base_revision: u64,
    pub revision: u64,
    pub operations: Vec<PatchOperation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum PatchOperation {
    UpsertSurface {
        surface: Surface,
    },
    RemoveSurface {
        surface_id: String,
    },
    SetLayout {
        layout: Layout,
    },
    /// Replace one page's arrangement without disturbing the active page or
    /// the shared surface pool. Page 0 is the document's primary layout.
    SetPageLayout {
        page: usize,
        layout: Layout,
    },
    SetTheme {
        theme: ThemeRef,
    },
    SetBackground {
        background: Background,
    },
    SetChrome {
        chrome: SurfaceChrome,
    },
    SetSurfacePresentation {
        surface_id: String,
        presentation: SurfacePresentation,
    },
    SetFocus {
        surface_id: Option<String>,
    },
    UpsertBinding {
        binding: DataBinding,
    },
    RemoveBinding {
        binding_id: String,
    },
}

impl AssetRef {
    pub fn validate(&self) -> Result<()> {
        check(
            self.sha256.len() == 64
                && self
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
            "Asset sha256 must be 64 lowercase hexadecimal characters",
        )?;
        check(
            visible(&self.media_type) && self.media_type.contains('/'),
            "Asset media_type must be a printable MIME type",
        )?;
        check(self.byte_length > 0, "Asset byte_length must be positive")
    }
}

impl Background {
    pub fn is_animated(&self) -> bool {
        matches!(self, Self::Shader { speed, .. } if *speed > 0.0)
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Theme | Self::Solid { .. } => Ok(()),
            Self::Gradient {
                angle_degrees,
                stops,
            } => {
                check(angle_degrees.is_finite(), "Gradient angle must be finite")?;
                check(
                    (2..=MAX_GRADIENT_STOPS).contains(&stops.len()),
                    "Gradient must contain 2 to 8 stops",
                )?;
                let mut previous = None;
                for stop in stops {
                    check(
                        stop.offset.is_finite()
                            && (0.0..=1.0).contains(&stop.offset)
                            && previous.is_none_or(|offset| stop.offset > offset),
                        "Gradient stops must be strictly ordered between zero and one",
                    )?;
                    previous = Some(stop.offset);
                }
                Ok(())
            }
            Self::Image { asset, .. } => {
                asset.validate()?;
                check(
                    asset.media_type.starts_with("image/"),
                    "Canvas background assets must be images",
                )
            }
            Self::Shader { speed, .. } => check(
                speed.is_finite() && (0.0..=4.0).contains(speed),
                "Canvas background shader speed must be between zero and four",
            ),
            // Never drawn, so there is nothing to bound. It is inert data this
            // build retains for whichever Canvas can render it.
            Self::Unsupported(raw) => check(
                raw.is_object(),
                "Unsupported Canvas background must be an object",
            ),
        }
    }
}

impl Transform3 {
    pub fn validate(&self) -> Result<()> {
        check(
            self.translation
                .iter()
                .chain(self.rotation.iter())
                .chain(self.scale.iter())
                .all(|value| value.is_finite()),
            "Scene transforms must be finite",
        )?;
        check(
            self.scale.iter().all(|value| *value != 0.0),
            "Scene scale components must be nonzero",
        )?;
        let rotation_length_squared: f32 = self.rotation.iter().map(|value| value * value).sum();
        check(
            rotation_length_squared > f32::EPSILON,
            "Scene rotation quaternion must be nonzero",
        )
    }
}

impl Scene {
    pub fn validate(&self) -> Result<()> {
        check(self.nodes.len() <= MAX_ITEMS, "Scene has too many nodes")?;
        let mut ids = BTreeSet::new();
        for node in &self.nodes {
            check(
                identifier(&node.id) && ids.insert(node.id.as_str()),
                format!("Invalid or duplicate scene node id: {}", node.id),
            )?;
            node.transform.validate()?;
            match &node.content {
                NodeContent::Group => {}
                NodeContent::Rect {
                    opacity, radius, ..
                } => {
                    check(
                        opacity.is_finite() && (0.0..=1.0).contains(opacity),
                        "Scene rectangle opacity must be between zero and one",
                    )?;
                    check(
                        radius.is_finite() && *radius >= 0.0,
                        "Scene rectangle radius must be finite and nonnegative",
                    )?;
                }
                NodeContent::Text { text, .. } => {
                    check(visible(text), "Scene text must be printable")?;
                }
                NodeContent::Image { asset } | NodeContent::Mesh { asset } => {
                    asset.validate()?;
                }
                NodeContent::Camera { projection } => projection.validate()?,
                NodeContent::Light { light } => light.validate()?,
            }
        }
        for node in &self.nodes {
            if let Some(parent_id) = &node.parent_id {
                check(
                    parent_id != &node.id && ids.contains(parent_id.as_str()),
                    format!("Unknown or self-referential scene parent: {parent_id}"),
                )?;
                let mut cursor = Some(parent_id.as_str());
                let mut visited = BTreeSet::new();
                while let Some(id) = cursor {
                    check(visited.insert(id), "Scene graph contains a parent cycle")?;
                    cursor = self
                        .nodes
                        .iter()
                        .find(|candidate| candidate.id == id)
                        .and_then(|candidate| candidate.parent_id.as_deref());
                }
            }
        }
        Ok(())
    }
}

impl Projection {
    fn validate(self) -> Result<()> {
        match self {
            Self::Perspective {
                vertical_fov_degrees,
                near,
                far,
            } => check(
                vertical_fov_degrees.is_finite()
                    && (1.0..179.0).contains(&vertical_fov_degrees)
                    && near.is_finite()
                    && far.is_finite()
                    && near > 0.0
                    && far > near,
                "Invalid perspective projection",
            ),
            Self::Orthographic { height, near, far } => check(
                height.is_finite()
                    && near.is_finite()
                    && far.is_finite()
                    && height > 0.0
                    && far > near,
                "Invalid orthographic projection",
            ),
        }
    }
}

impl Light {
    fn validate(self) -> Result<()> {
        let (intensity, color) = match self {
            Self::Ambient { intensity } => (intensity, None),
            Self::Directional { intensity, color } | Self::Point { intensity, color } => {
                (intensity, Some(color))
            }
        };
        check(
            intensity.is_finite() && intensity >= 0.0,
            "Light intensity must be finite and nonnegative",
        )?;
        if let Some(color) = color {
            check(
                color
                    .iter()
                    .all(|component| component.is_finite() && (0.0..=1.0).contains(component)),
                "Light color components must be between zero and one",
            )?;
        }
        Ok(())
    }
}

impl WorkspaceDocument {
    pub fn parse(input: &str, catalog: &Catalog) -> Result<Self> {
        let document: Self = serde_json::from_str(input)
            .map_err(|error| Error(format!("Invalid Canvas workspace document: {error}")))?;
        document.validate(catalog)?;
        Ok(document)
    }

    pub fn resolved_theme(&self, catalog: &Catalog) -> Result<ThemeSelection> {
        self.validate(catalog)?;
        match self.theme {
            ThemeRef::Project => Ok(catalog
                .project(&self.project_id)
                .map_err(|error| Error(error.to_string()))?
                .theme),
            ThemeRef::Selection { theme } => Ok(theme),
        }
    }

    pub fn validate(&self, catalog: &Catalog) -> Result<()> {
        self.validate_with(catalog, true)
    }

    /// `require_project=false` is the boot-ladder lenient tier: the store on
    /// disk may hold workspaces for projects Alfalfa knows about and the
    /// bundled catalog does not (yet). Refusing the whole store over one such
    /// document silently destroyed every arrangement (dock-8gr); instead the
    /// shape is checked now and catalog membership is enforced at every strict
    /// touch point — switch, apply, save.
    pub fn validate_with(&self, catalog: &Catalog, require_project: bool) -> Result<()> {
        check(
            self.schema_version == SCHEMA_VERSION,
            "Unsupported Canvas workspace schema_version",
        )?;
        check(identifier(&self.id), "Invalid Canvas workspace id")?;
        let project = catalog.project(&self.project_id).ok();
        if require_project {
            let _ = catalog
                .project(&self.project_id)
                .map_err(|error| Error(error.to_string()))?;
        }
        check(self.revision > 0, "Workspace revision must be positive")?;
        self.background.validate()?;
        check(
            self.chrome.canvas_padding <= MAX_CANVAS_PADDING,
            format!("Canvas padding exceeds {MAX_CANVAS_PADDING}"),
        )?;
        check(
            self.chrome.surface_gap <= MAX_SURFACE_GAP,
            format!("Surface gap exceeds {MAX_SURFACE_GAP}"),
        )?;
        check(
            self.surfaces.len() <= MAX_ITEMS && self.bindings.len() <= MAX_ITEMS,
            "Workspace has too many surfaces or bindings",
        )?;

        let mut surface_ids = BTreeSet::new();
        for surface in &self.surfaces {
            check(
                identifier(&surface.id) && surface_ids.insert(surface.id.as_str()),
                format!("Invalid or duplicate surface id: {}", surface.id),
            )?;
            check(visible(&surface.title), "Surface title must be printable")?;
            let mut input_ids = BTreeSet::new();
            for input in &surface.inputs {
                check(
                    identifier(&input.id) && input_ids.insert(input.id.as_str()),
                    format!("Invalid or duplicate input id: {}", input.id),
                )?;
                check(contract(&input.contract), "Invalid input contract")?;
            }
            match &surface.content {
                // Project-scoped checks only apply once the project is known;
                // the lenient tier defers them to strict touch points.
                SurfaceContent::ProjectResource { resource_id } => {
                    if let Some(project) = project {
                        check(
                            project
                                .resources
                                .iter()
                                .any(|resource| &resource.id == resource_id),
                            format!("Unknown project resource: {resource_id}"),
                        )?;
                    }
                }
                SurfaceContent::Terminal { resource_id } => {
                    if let Some(project) = project {
                        let resource = project
                            .resources
                            .iter()
                            .find(|resource| &resource.id == resource_id);
                        check(
                            resource.is_some_and(|resource| {
                                matches!(
                                    resource.kind,
                                    ResourceKind::TerminalSession | ResourceKind::AgentSession
                                )
                            }),
                            format!(
                                "Terminal surface requires a managed session resource: {resource_id}"
                            ),
                        )?;
                    }
                }
                SurfaceContent::Asset { asset } => asset.validate()?,
                SurfaceContent::Chart { chart } => {
                    chart.validate().map_err(|error| Error(error.to_string()))?
                }
                SurfaceContent::Widget { spec } => {
                    spec.validate().map_err(|error| Error(error.to_string()))?
                }
                SurfaceContent::Scene { scene } => scene.validate()?,
                SurfaceContent::Stream { url, matte } => {
                    check(!url.is_empty(), "Stream URL must not be empty")?;
                    if let Some(matte) = matte {
                        matte.validate().map_err(|e| Error(e.into()))?;
                    }
                }
                SurfaceContent::LiveImage { source_id, .. } => {
                    check(
                        identifier(source_id),
                        format!("Invalid live image source id: {source_id}"),
                    )?;
                }
                SurfaceContent::Prompt {
                    target,
                    placeholder,
                    session,
                    task_kinds,
                    task_targets,
                } => {
                    // An identifier, not an address: the bridge resolves where
                    // a target lives, so a document cannot name a destination
                    // of its own choosing.
                    check(
                        identifier(target),
                        format!("Invalid prompt target: {target}"),
                    )?;
                    if let Some(placeholder) = placeholder {
                        check(visible(placeholder), "Prompt placeholder must be printable")?;
                    }
                    if let Some(session) = session {
                        // Printable rather than `identifier`: session ids come
                        // from whichever tool minted them and their shape is
                        // not Canvas's to dictate.
                        check(visible(session), "Prompt session must be printable")?;
                    }
                    check(task_kinds.len() <= 8, "Prompt has too many task kinds")?;
                    for kind in task_kinds {
                        check(visible(kind), "Prompt task kind must be printable")?;
                    }
                    for (kind, target) in task_targets {
                        check(visible(kind), "Prompt task target kind must be printable")?;
                        check(
                            task_kinds.contains(kind),
                            format!("Prompt task target names undeclared kind: {kind}"),
                        )?;
                        check(
                            identifier(target),
                            format!("Invalid prompt task target: {target}"),
                        )?;
                    }
                }
                SurfaceContent::LiveVideo {
                    source_id,
                    width,
                    height,
                    ..
                } => {
                    check(
                        identifier(source_id),
                        format!("Invalid live video source id: {source_id}"),
                    )?;
                    check(
                        (16..=4096).contains(width) && (16..=4096).contains(height),
                        format!("Invalid live video dimensions: {width}x{height}"),
                    )?;
                    let frame_bytes = u64::from(*width)
                        .checked_mul(u64::from(*height))
                        .and_then(|pixels| pixels.checked_mul(4));
                    check(
                        frame_bytes.is_some_and(|bytes| bytes <= 64 * 1024 * 1024),
                        format!("Live video frame is too large: {width}x{height}"),
                    )?;
                }
                SurfaceContent::Gpu {
                    source_id,
                    width,
                    height,
                    format,
                    ..
                } => {
                    check(
                        identifier(source_id),
                        format!("Invalid GPU source id: {source_id}"),
                    )?;
                    check(
                        (16..=4096).contains(width) && (16..=4096).contains(height),
                        format!("Invalid GPU surface dimensions: {width}x{height}"),
                    )?;
                    check(
                        matches!(format.as_str(), "rgba8" | "bgra8"),
                        format!("Unsupported GPU frame format: {format}"),
                    )?;
                    let frame_bytes = u64::from(*width)
                        .checked_mul(u64::from(*height))
                        .and_then(|pixels| pixels.checked_mul(4));
                    check(
                        frame_bytes.is_some_and(|bytes| bytes <= 64 * 1024 * 1024),
                        format!("GPU frame is too large: {width}x{height}"),
                    )?;
                }
                SurfaceContent::ExternalSurface { source_id } => {
                    check(
                        canvas_core::external_surface::valid_source_id(source_id),
                        format!("Invalid external surface source id: {source_id}"),
                    )?;
                }
                // Retained verbatim from a newer Canvas. There is nothing this
                // build can check about it, and refusing the whole document is
                // exactly the failure this variant exists to prevent — but it
                // must still be a JSON object so it round-trips as one.
                SurfaceContent::Unsupported(raw) => {
                    check(
                        raw.is_object(),
                        format!(
                            "Unsupported surface content must be an object: {}",
                            surface.id
                        ),
                    )?;
                }
            }
        }

        let mut placed = BTreeSet::new();
        self.layout.validate(&surface_ids, &mut placed)?;
        check(self.pages.len() < MAX_ITEMS, "Workspace has too many pages")?;
        for page in &self.pages {
            check(visible(&page.name), "Page name must be printable")?;
            // A fresh `placed` per page: the set exists to catch one surface
            // placed twice in a single arrangement, but the same surface
            // appearing on two pages is the normal way to keep a feed visible
            // either side of a switch.
            let mut placed = BTreeSet::new();
            page.layout.validate(&surface_ids, &mut placed)?;
        }
        check(
            self.active_page < self.page_count(),
            format!(
                "Active page {} is beyond the {} page(s) in this workspace",
                self.active_page,
                self.page_count()
            ),
        )?;
        if let Some(focused) = &self.focused_surface_id {
            check(
                surface_ids.contains(focused.as_str()),
                format!("Unknown focused surface: {focused}"),
            )?;
        }

        let mut binding_ids = BTreeSet::new();
        for binding in &self.bindings {
            check(
                identifier(&binding.id) && binding_ids.insert(binding.id.as_str()),
                format!("Invalid or duplicate binding id: {}", binding.id),
            )?;
            check(
                identifier(&binding.source.owner)
                    && identifier(&binding.source.stream)
                    && contract(&binding.source.contract),
                "Invalid data source",
            )?;
            check(
                is_declared_contract(&binding.source.contract),
                format!(
                    "Data binding source contract {} is not declared in canvas_core::DECLARED_CONTRACTS",
                    binding.source.contract
                ),
            )?;
            if let Some(adapter) = &binding.adapter {
                check(identifier(adapter), "Invalid data adapter id")?;
            }
            if let DeliveryPolicy::Ordered {
                max_batch,
                max_age_ms,
            } = binding.delivery
            {
                check(
                    (1..=256).contains(&max_batch) && (16..=60_000).contains(&max_age_ms),
                    "Ordered delivery requires max_batch 1-256 and max_age_ms 16-60000",
                )?;
            }
            let surface = self
                .surfaces
                .iter()
                .find(|surface| surface.id == binding.target.surface_id)
                .ok_or_else(|| {
                    Error(format!(
                        "Unknown binding surface: {}",
                        binding.target.surface_id
                    ))
                })?;
            let input = surface
                .inputs
                .iter()
                .find(|input| input.id == binding.target.input_id)
                .ok_or_else(|| {
                    Error(format!(
                        "Unknown binding input: {}",
                        binding.target.input_id
                    ))
                })?;
            check(
                binding.adapter.is_some() || input.contract == binding.source.contract,
                "Binding source and input contracts differ without an adapter",
            )?;
        }
        Ok(())
    }

    pub fn apply_patch(&self, patch: &WorkspacePatch, catalog: &Catalog) -> Result<Self> {
        check(
            patch.schema_version == SCHEMA_VERSION,
            "Unsupported Canvas patch schema_version",
        )?;
        check(
            patch.workspace_id == self.id,
            "Canvas patch targets another workspace",
        )?;
        check(
            patch.base_revision == self.revision && patch.revision == self.revision + 1,
            "Canvas patch revision does not follow the current document",
        )?;
        check(
            !patch.operations.is_empty() && patch.operations.len() <= 256,
            "Canvas patch must contain 1 to 256 operations",
        )?;

        let mut next = self.clone();
        for operation in &patch.operations {
            match operation {
                PatchOperation::UpsertSurface { surface } => {
                    upsert_by(&mut next.surfaces, surface.clone(), |candidate| {
                        &candidate.id
                    })
                }
                PatchOperation::RemoveSurface { surface_id } => {
                    next.surfaces.retain(|surface| surface.id != *surface_id);
                }
                PatchOperation::SetLayout { layout } => next.layout = layout.clone(),
                PatchOperation::SetPageLayout { page, layout } => {
                    if *page == 0 {
                        next.layout = layout.clone();
                    } else if let Some(target) = next.pages.get_mut(page - 1) {
                        target.layout = layout.clone();
                    } else {
                        return Err(Error(format!(
                            "Canvas patch page {page} is out of range"
                        )));
                    }
                }
                PatchOperation::SetTheme { theme } => next.theme = *theme,
                PatchOperation::SetBackground { background } => {
                    next.background.clone_from(background)
                }
                PatchOperation::SetChrome { chrome } => next.chrome = *chrome,
                PatchOperation::SetSurfacePresentation {
                    surface_id,
                    presentation,
                } => {
                    if let Some(surface) = next
                        .surfaces
                        .iter_mut()
                        .find(|surface| surface.id == *surface_id)
                    {
                        surface.presentation = *presentation;
                    }
                }
                PatchOperation::SetFocus { surface_id } => {
                    next.focused_surface_id.clone_from(surface_id)
                }
                PatchOperation::UpsertBinding { binding } => {
                    upsert_by(&mut next.bindings, binding.clone(), |candidate| {
                        &candidate.id
                    })
                }
                PatchOperation::RemoveBinding { binding_id } => {
                    next.bindings.retain(|binding| binding.id != *binding_id);
                }
            }
        }
        next.revision = patch.revision;
        next.validate(catalog)?;
        Ok(next)
    }
}

fn upsert_by<T, F>(values: &mut Vec<T>, value: T, id: F)
where
    F: Fn(&T) -> &String,
{
    if let Some(index) = values
        .iter()
        .position(|candidate| id(candidate) == id(&value))
    {
        values[index] = value;
    } else {
        values.push(value);
    }
}

#[cfg(test)]
mod forward_compatibility_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_surface_kind_from_a_newer_canvas_degrades_instead_of_failing() {
        // The `widget` kind did exactly this to the workspace adapter: one
        // unknown tag made every control reply unparseable, not just this one.
        let raw = json!({"kind": "hologram", "spec": {"depth": 3}});
        let content: SurfaceContent = serde_json::from_value(raw.clone()).expect("degrades");
        assert!(matches!(content, SurfaceContent::Unsupported(_)));
        assert_eq!(content.kind_tag(), "hologram");
        assert!(
            content
                .unsupported_reason()
                .is_some_and(|r| r.contains("hologram"))
        );
    }

    #[test]
    fn an_unknown_widget_kind_degrades_at_the_surface_rather_than_panicking() {
        // A kind like `rate_bars` was — before this build gained it — enough
        // to stop Canvas booting at all. One tile is the blast radius now.
        let raw = json!({"kind": "widget", "spec": {
            "schema_version": 1, "id": "future", "kind": "flux_capacitor", "jigawatts": 1.21
        }});
        let content: SurfaceContent = serde_json::from_value(raw).expect("degrades");
        assert!(matches!(content, SurfaceContent::Unsupported(_)));
    }

    #[test]
    fn unsupported_content_is_written_back_exactly_as_it_arrived() {
        // Without this an older Canvas would load a newer workspace, draw a
        // placeholder, save, and destroy the widget it merely could not render.
        let raw = json!({"kind": "hologram", "spec": {"depth": 3, "nested": [1, 2]}});
        let content: SurfaceContent = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&content).unwrap(), raw);
    }

    #[test]
    fn a_malformed_known_kind_still_fails_loudly() {
        // A version boundary and a typo are different things. `stream` is a kind
        // this build owns, so a missing field is a mistake, not a newer Canvas.
        let wrong: std::result::Result<SurfaceContent, _> =
            serde_json::from_value(json!({"kind": "stream"}));
        assert!(
            wrong.is_err(),
            "a known kind must not degrade into a blank tile"
        );

        let typo: std::result::Result<SurfaceContent, _> =
            serde_json::from_value(json!({"kind": "stream", "ur1": "x"}));
        assert!(
            typo.is_err(),
            "an unknown field in a known kind is still an error"
        );
    }

    #[test]
    fn a_known_widget_kind_with_a_bad_field_is_an_error_not_a_placeholder() {
        // Proven the hard way: `rate_bars` exists in this build, so a wrong
        // field inside it is a mistake and must not be swallowed as "newer".
        let raw = json!({"kind": "widget", "spec": {
            "schema_version": 2, "id": "burn", "kind": "rate_bars", "budget": 0.5
        }});
        let parsed: std::result::Result<SurfaceContent, _> = serde_json::from_value(raw);
        assert!(
            parsed.is_err(),
            "a known widget kind must fail loudly on a bad field"
        );
    }

    #[test]
    fn content_without_a_kind_is_refused() {
        let none: std::result::Result<SurfaceContent, _> =
            serde_json::from_value(json!({"spec": {}}));
        assert!(none.is_err());
    }

    #[test]
    fn every_known_kind_round_trips_through_the_custom_deserializer() {
        // The hand-written deserializer must not quietly drop a variant the
        // derived one used to handle.
        for value in [
            json!({"kind": "project_resource", "resource_id": "code"}),
            json!({"kind": "terminal", "resource_id": "shell"}),
            json!({"kind": "stream", "url": "https://example.test/s"}),
            json!({"kind": "live_image", "source_id": "door", "fit": "fit"}),
            json!({"kind": "live_video", "source_id": "hyperspace", "width": 640, "height": 480, "fit": "fit"}),
        ] {
            let content: SurfaceContent =
                serde_json::from_value(value.clone()).expect("known kind parses");
            assert!(content.unsupported_reason().is_none(), "{value}");
            assert_eq!(serde_json::to_value(&content).unwrap(), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaced_contracts_accept_existing_unibus_underscores() {
        assert!(contract("input.desktop_state.v1"));
    }

    fn catalog() -> Catalog {
        Catalog::parse(
            r#"{
            "schema_version": 1,
            "projects": [{
                "id": "dock",
                "name": "Dock",
                "theme": {"source": "coherence", "mode": "dark", "accent": "info"},
                "resources": [
                {"id":"docs","title":"Docs","host":"mac","kind":"mac_app","target":"com.apple.Safari"},
                {"id":"shell","title":"Shell","host":"agora_one","kind":"terminal_session","target":"dock"}
                ]
            },{
                "id": "alfalfa",
                "name": "Alfalfa",
                "theme": {"source": "coherence", "mode": "dark", "accent": "info"},
                "resources": []
            }]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn feeds_reel_workspace_is_a_valid_dock_document() {
        // Self-validating guarantee (tenet 9): the demo view that wires the
        // public-API headline feeds to the feed-headlines-v1 Lua binder parses
        // and passes the same validation a real workspace document does, so a
        // user dropping it on a dock project sees surfaces instead of a blank.
        let json = include_str!("../../../config/demo/feeds-reel.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("feeds-reel.json must deserialize as a WorkspaceDocument");
        doc.validate(&catalog())
            .expect("feeds-reel.json must pass validation");
        assert_eq!(doc.project_id, "dock");
        assert_eq!(doc.bindings.len(), 3, "one binding per headline feed");
        assert!(
            doc.bindings
                .iter()
                .all(|b| b.adapter.as_deref() == Some("feed-headlines-v1"))
        );
    }

    #[test]
    fn frigate_live_workspace_is_a_valid_dock_document() {
        let json = include_str!("../../../config/demo/frigate-live.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("frigate-live.json must deserialize as a WorkspaceDocument");
        doc.validate(&catalog())
            .expect("frigate-live.json must pass validation");
        assert_eq!(doc.project_id, "dock");
        assert!(
            doc.surfaces
                .iter()
                .all(|s| matches!(s.content, SurfaceContent::LiveImage { .. })),
            "both surfaces must be live images"
        );
    }

    #[test]
    fn operator_workspace_is_one_session_backed_application() {
        let json = include_str!("../../../config/workspaces/tv/operator.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("operator.json must deserialize as a WorkspaceDocument");
        doc.validate(&Catalog::bundled().expect("bundled catalog"))
            .expect("operator.json must pass validation");
        assert_eq!(doc.surfaces.len(), 1, "a session loads as one application");
        assert!(
            doc.bindings.is_empty(),
            "no independently loading fragments"
        );
        assert!(matches!(
            &doc.surfaces[0].content,
            SurfaceContent::Prompt { target, task_kinds, task_targets, .. }
                if target == "operator"
                    && task_kinds == &["Code", "PCB", "CAD"]
                    && task_targets.get("Code").is_some_and(|target| target == "operator")
                    && task_targets.get("PCB").is_some_and(|target| target == "lob")
                    && task_targets.get("CAD").is_some_and(|target| target == "transmog")
        ));
    }

    #[test]
    fn mission_control_is_a_flush_integrated_demo_application() {
        let json = include_str!("../../../config/workspaces/tv/mission-control.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("mission-control.json must deserialize as a WorkspaceDocument");
        doc.validate(&Catalog::bundled().expect("bundled catalog"))
            .expect("mission-control.json must pass validation");
        assert_eq!(doc.chrome.canvas_padding, 0);
        assert_eq!(doc.chrome.surface_gap, 1);
        assert!(doc.surfaces.iter().all(|surface| matches!(
            &surface.content,
            SurfaceContent::Widget { spec }
                if spec.effective_chrome() == canvas_widgets::WidgetChrome::Integrated
        )));
    }

    #[test]
    fn wall_workspace_mixes_text_feeds_image_frames_and_fleet_widgets() {
        // The live demo the user watches: two headline tables, three
        // live_image frames (xkcd mosaic + two NVR cameras), and the dock's
        // own marbles + activity bound to the alfalfa pulse stream.
        // Validating it here means a schema or id drift fails CI, not the wall.
        let json = include_str!("../../../config/demo/wall.json");
        let doc: WorkspaceDocument =
            serde_json::from_str(json).expect("wall.json must deserialize as a WorkspaceDocument");
        doc.validate(&catalog())
            .expect("wall.json must pass validation");
        let live: Vec<&str> = doc
            .surfaces
            .iter()
            .filter_map(|s| match &s.content {
                SurfaceContent::LiveImage { source_id, .. } => Some(source_id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(live.len(), 3, "xkcd + two cameras are live frames");
        assert!(live.contains(&"xkcd"));
        assert_eq!(doc.bindings.len(), 4, "hn + reddit + marbles + activity");
        assert!(
            doc.bindings
                .iter()
                .any(|b| b.source.owner == "alfalfa" && b.source.stream == "dock-pulse")
        );
    }

    #[test]
    fn widget_catalog_workspace_exercises_the_native_visual_primitives() {
        let json = include_str!("../../../config/demo/widget-catalog.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("widget-catalog.json must deserialize as a WorkspaceDocument");
        doc.validate(&catalog())
            .expect("widget-catalog.json must pass validation");
        assert_eq!(doc.surfaces.len(), 49);
        let Layout::Canvas { placements } = &doc.layout else {
            panic!("widget catalog must use a tiled canvas layout")
        };
        assert_eq!(placements.len(), 9);
        assert_eq!(doc.pages.len(), 5);
        assert!(doc.pages.iter().all(|page| match &page.layout {
            Layout::Canvas { placements } => placements.len() <= 9,
            _ => false,
        }));
    }

    #[test]
    fn alfalfa_fleet_workspace_is_valid_and_kind_locked() {
        let json = include_str!("../../../config/demo/alfalfa.json");
        let doc: WorkspaceDocument = serde_json::from_str(json)
            .expect("alfalfa.json must deserialize as a WorkspaceDocument");
        doc.validate(&catalog())
            .expect("alfalfa.json must pass validation");
        assert!(doc.bindings.iter().all(|b| b.source.owner == "alfalfa"));
        // Kind parity: a binder may restyle a tile, never hijack its widget
        // kind - so the seed kinds here must equal what the binders emit.
        let kinds: Vec<String> = doc
            .surfaces
            .iter()
            .map(|surface| match &surface.content {
                SurfaceContent::Widget { spec } => {
                    serde_json::to_value(&spec.kind).unwrap()["kind"]
                        .as_str()
                        .unwrap_or("?")
                        .to_string()
                }
                _ => "?".into(),
            })
            .collect();
        assert_eq!(kinds, ["status_list", "heatmap", "event_log"]);
    }

    fn document() -> WorkspaceDocument {
        WorkspaceDocument {
            pages: Vec::new(),
            active_page: 0,
            schema_version: SCHEMA_VERSION,
            id: "dock-main".into(),
            project_id: "dock".into(),
            revision: 1,
            theme: ThemeRef::Project,
            background: crate::Background::default(),
            chrome: SurfaceChrome::default(),
            surfaces: vec![
                Surface {
                    id: "browser".into(),
                    title: "Dock docs".into(),
                    content: SurfaceContent::ProjectResource {
                        resource_id: "docs".into(),
                    },
                    presentation: SurfacePresentation::Standard,
                    inputs: vec![InputPort {
                        id: "presence".into(),
                        contract: "jarvis.presence.v1".into(),
                    }],
                },
                Surface {
                    id: "terminal".into(),
                    title: "Dock shell".into(),
                    content: SurfaceContent::Terminal {
                        resource_id: "shell".into(),
                    },
                    presentation: SurfacePresentation::Standard,
                    inputs: vec![],
                },
            ],
            layout: Layout::Split {
                axis: Axis::Horizontal,
                ratio: 0.6,
                first: Box::new(Layout::Surface {
                    surface_id: "browser".into(),
                }),
                second: Box::new(Layout::Surface {
                    surface_id: "terminal".into(),
                }),
            },
            bindings: vec![DataBinding {
                id: "presence-follow".into(),
                source: DataSource {
                    owner: "jarvis".into(),
                    stream: "presence".into(),
                    contract: "jarvis.presence.v1".into(),
                },
                target: InputTarget {
                    surface_id: "browser".into(),
                    input_id: "presence".into(),
                },
                adapter: None,
                delivery: DeliveryPolicy::default(),
            }],
            focused_surface_id: Some("browser".into()),
        }
    }

    #[test]
    fn document_round_trips_and_resolves_project_theme() {
        let catalog = catalog();
        let document = document();
        document.validate(&catalog).unwrap();
        let json = serde_json::to_string_pretty(&document).unwrap();
        let decoded = WorkspaceDocument::parse(&json, &catalog).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(
            decoded.resolved_theme(&catalog).unwrap(),
            catalog.project("dock").unwrap().theme
        );
    }

    #[test]
    fn patch_is_revision_checked_and_applied_atomically() {
        let catalog = catalog();
        let document = document();
        let patch = WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: "dock-main".into(),
            base_revision: 1,
            revision: 2,
            operations: vec![PatchOperation::SetFocus {
                surface_id: Some("terminal".into()),
            }],
        };
        let next = document.apply_patch(&patch, &catalog).unwrap();
        assert_eq!(next.revision, 2);
        assert_eq!(next.focused_surface_id.as_deref(), Some("terminal"));

        let error = next.apply_patch(&patch, &catalog).unwrap_err();
        assert!(error.to_string().contains("revision"));
    }

    #[test]
    fn surfaces_default_to_standard_and_presentation_is_patchable() {
        let catalog = catalog();
        let document = document();
        assert!(
            document
                .surfaces
                .iter()
                .all(|surface| surface.presentation == SurfacePresentation::Standard)
        );

        let mut legacy = serde_json::to_value(&document).unwrap();
        for surface in legacy["surfaces"].as_array_mut().unwrap() {
            surface.as_object_mut().unwrap().remove("presentation");
        }
        let legacy = WorkspaceDocument::parse(&legacy.to_string(), &catalog).unwrap();
        assert!(
            legacy
                .surfaces
                .iter()
                .all(|surface| surface.presentation == SurfacePresentation::Standard)
        );

        let patch = WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: document.id.clone(),
            base_revision: document.revision,
            revision: document.revision + 1,
            operations: vec![PatchOperation::SetSurfacePresentation {
                surface_id: "browser".into(),
                presentation: SurfacePresentation::Chromeless,
            }],
        };
        let applied = document.apply_patch(&patch, &catalog).unwrap();
        assert_eq!(
            applied.surfaces[0].presentation,
            SurfacePresentation::Chromeless
        );
        assert_eq!(
            applied.surfaces[1].presentation,
            SurfacePresentation::Standard
        );
        let encoded = serde_json::to_string(&applied).unwrap();
        assert_eq!(
            WorkspaceDocument::parse(&encoded, &catalog).unwrap(),
            applied
        );
    }

    #[test]
    fn backgrounds_are_backward_compatible_validated_and_patchable() {
        let catalog = catalog();
        let document = document();
        let mut legacy = serde_json::to_value(&document).unwrap();
        legacy.as_object_mut().unwrap().remove("background");
        legacy.as_object_mut().unwrap().remove("chrome");
        let legacy = WorkspaceDocument::parse(&legacy.to_string(), &catalog).unwrap();
        assert_eq!(legacy.background, Background::Theme);
        assert_eq!(legacy.chrome.title, SurfaceTitleMode::Focused);
        // An omitted chrome is no longer flush to the bezel: the humane
        // default supplies edge padding and a mullion so a legacy workspace
        // opened in a newer Canvas reads as arranged, not as four welded
        // rectangles. A document that wants zero air still says so explicitly.
        assert_eq!(legacy.chrome.canvas_padding, default_canvas_padding());
        assert_eq!(legacy.chrome.surface_gap, default_surface_gap());

        let gradient = Background::Gradient {
            angle_degrees: 125.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: [7, 12, 24, 255],
                },
                GradientStop {
                    offset: 0.55,
                    color: [20, 52, 72, 255],
                },
                GradientStop {
                    offset: 1.0,
                    color: [62, 31, 90, 255],
                },
            ],
        };
        let patch = WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: document.id.clone(),
            base_revision: document.revision,
            revision: document.revision + 1,
            operations: vec![PatchOperation::SetBackground {
                background: gradient.clone(),
            }],
        };
        let applied = document.apply_patch(&patch, &catalog).unwrap();
        assert_eq!(applied.background, gradient);
        let encoded = serde_json::to_string(&applied).unwrap();
        assert_eq!(
            WorkspaceDocument::parse(&encoded, &catalog).unwrap(),
            applied
        );

        let chrome_patch = WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: applied.id.clone(),
            base_revision: applied.revision,
            revision: applied.revision + 1,
            operations: vec![PatchOperation::SetChrome {
                chrome: SurfaceChrome {
                    title: SurfaceTitleMode::Always,
                    ..SurfaceChrome::default()
                },
            }],
        };
        assert_eq!(
            applied
                .apply_patch(&chrome_patch, &catalog)
                .unwrap()
                .chrome
                .title,
            SurfaceTitleMode::Always
        );

        let mut invalid_spacing = applied.clone();
        invalid_spacing.chrome.canvas_padding = MAX_CANVAS_PADDING + 1;
        assert!(
            invalid_spacing
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("padding")
        );

        let mut invalid = applied.clone();
        invalid.background = Background::Gradient {
            angle_degrees: 45.0,
            stops: vec![
                GradientStop {
                    offset: 0.7,
                    color: [0, 0, 0, 255],
                },
                GradientStop {
                    offset: 0.3,
                    color: [255, 255, 255, 255],
                },
            ],
        };
        assert!(
            invalid
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("ordered")
        );
        // A shader_id this build does not know is a version boundary, not an
        // instruction: it is retained inert and never drawn, exactly as an
        // unknown widget kind is. The property that matters is unchanged --
        // nothing outside BackgroundShader::ALL can ever be rendered -- but it
        // now costs one undrawn background instead of every client's ability to
        // parse a control reply, which is what `star-nest` actually cost.
        let mut encoded = serde_json::to_value(&invalid).unwrap();
        encoded["background"] = serde_json::json!({
            "kind": "shader",
            "shader_id": "downloaded-code",
            "speed": 1.0
        });
        let parsed = serde_json::from_value::<WorkspaceDocument>(encoded).unwrap();
        assert!(matches!(parsed.background, Background::Unsupported(_)));
        assert!(!parsed.background.is_animated());
        // Retained verbatim, so an older binary writing this document back does
        // not destroy a newer Canvas's setting.
        assert_eq!(
            serde_json::to_value(&parsed.background).unwrap()["shader_id"],
            "downloaded-code"
        );
    }

    #[test]
    fn only_positive_speed_shader_backgrounds_are_animated() {
        assert!(!Background::Theme.is_animated());
        assert!(
            !Background::Shader {
                shader_id: BackgroundShader::Tidepool,
                speed: 0.0,
            }
            .is_animated()
        );
        assert!(
            Background::Shader {
                shader_id: BackgroundShader::Tidepool,
                speed: 0.75,
            }
            .is_animated()
        );
    }

    #[test]
    fn dangling_layout_and_binding_contracts_fail_loudly() {
        let catalog = catalog();
        let mut dangling = document();
        dangling.layout = Layout::Surface {
            surface_id: "missing".into(),
        };
        assert!(
            dangling
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("unknown surface")
        );

        let mut doc = document();
        doc.bindings[0].source.contract = "canvas.widget.snapshot.v1".into();
        assert!(
            doc.validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("contracts differ")
        );

        // An undeclared contract is rejected at ingress, naming the contract.
        let mut undeclared = document();
        undeclared.bindings[0].source.contract = "jarvis.attention.v2".into();
        assert!(
            undeclared
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("not declared"),
            "undeclared contract should fail the registry check"
        );
    }

    #[test]
    fn terminal_surface_cannot_embed_or_repurpose_a_process() {
        let catalog = catalog();
        let mut document = document();
        document.surfaces[1].content = SurfaceContent::Terminal {
            resource_id: "docs".into(),
        };
        assert!(
            document
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("managed session")
        );
    }

    #[test]
    fn malformed_spatial_data_and_assets_are_rejected() {
        let catalog = catalog();
        let mut document = document();
        document.surfaces.push(Surface {
            id: "scene".into(),
            title: "Scene".into(),
            content: SurfaceContent::Scene {
                scene: Scene {
                    nodes: vec![SceneNode {
                        id: "mesh".into(),
                        parent_id: None,
                        transform: Transform3 {
                            scale: [0.0, 1.0, 1.0],
                            ..Transform3::default()
                        },
                        content: NodeContent::Mesh {
                            asset: AssetRef {
                                sha256: "not-a-digest".into(),
                                media_type: "model/gltf-binary".into(),
                                byte_length: 10,
                            },
                        },
                    }],
                },
            },
            presentation: SurfacePresentation::Standard,
            inputs: vec![],
        });
        assert!(
            document
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("scale")
        );

        let SurfaceContent::Scene { scene } = &mut document.surfaces[2].content else {
            unreachable!();
        };
        scene.nodes[0].transform = Transform3::default();
        assert!(
            document
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("sha256")
        );
    }

    #[test]
    fn unsupported_versions_and_unknown_fields_are_rejected() {
        let catalog = catalog();
        let mut document = document();
        document.schema_version = 2;
        assert!(
            document
                .validate(&catalog)
                .unwrap_err()
                .to_string()
                .contains("schema_version")
        );

        let json = serde_json::to_string(&WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: "dock-main".into(),
            base_revision: 1,
            revision: 2,
            operations: vec![PatchOperation::SetTheme {
                theme: ThemeRef::Project,
            }],
        })
        .unwrap()
        .replace("\"revision\":2", "\"revision\":2,\"surprise\":true");
        assert!(serde_json::from_str::<WorkspacePatch>(&json).is_err());
    }

    #[test]
    fn workspace_can_override_the_project_theme_without_changing_the_catalog() {
        let catalog = catalog();
        let mut document = document();
        let selected =
            ThemeSelection::coherence(canvas_core::ThemeMode::Light, canvas_core::Accent::Success);
        document.theme = ThemeRef::Selection { theme: selected };
        let json = serde_json::to_string(&document).unwrap();
        let restored = WorkspaceDocument::parse(&json, &catalog).unwrap();
        assert_eq!(restored.resolved_theme(&catalog).unwrap(), selected);
        assert_eq!(
            catalog.project("dock").unwrap().theme,
            ThemeSelection::coherence(canvas_core::ThemeMode::Dark, canvas_core::Accent::Info)
        );
    }

    #[test]
    fn removal_requires_explicitly_repairing_references() {
        let catalog = catalog();
        let document = document();
        let patch = WorkspacePatch {
            schema_version: SCHEMA_VERSION,
            workspace_id: document.id.clone(),
            base_revision: 1,
            revision: 2,
            operations: vec![PatchOperation::RemoveSurface {
                surface_id: "browser".into(),
            }],
        };
        assert!(document.apply_patch(&patch, &catalog).is_err());
        assert_eq!(document.surfaces.len(), 2);
    }

    #[test]
    fn canvas_placements_allow_offscreen_content_but_require_reachability() {
        assert!(
            NormalizedRect {
                x: -0.6,
                y: 0.8,
                width: 0.7,
                height: 0.5,
            }
            .validate()
            .is_ok()
        );
        assert!(
            NormalizedRect {
                x: -0.8,
                y: 0.0,
                width: 0.7,
                height: 0.5,
            }
            .validate()
            .is_err()
        );
        assert!(
            NormalizedRect {
                x: 0.1,
                y: -0.01,
                width: 0.7,
                height: 0.5,
            }
            .validate()
            .is_err()
        );
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;

    fn page(name: &str, surface: &str) -> Page {
        Page {
            name: name.into(),
            layout: Layout::Surface {
                surface_id: surface.into(),
            },
        }
    }

    fn document() -> WorkspaceDocument {
        WorkspaceDocument {
            schema_version: SCHEMA_VERSION,
            id: "w".into(),
            project_id: "p".into(),
            revision: 1,
            theme: ThemeRef::Project,
            background: Background::default(),
            chrome: SurfaceChrome::default(),
            surfaces: Vec::new(),
            layout: Layout::Surface {
                surface_id: "first".into(),
            },
            pages: Vec::new(),
            active_page: 0,
            bindings: Vec::new(),
            focused_surface_id: None,
        }
    }

    #[test]
    fn a_document_without_pages_has_exactly_one() {
        let document = document();
        assert_eq!(document.page_count(), 1);
        assert_eq!(document.active_layout(), &document.layout);
        assert_eq!(document.active_page_name(), "Main");
    }

    #[test]
    fn the_first_page_is_the_bare_layout_and_the_rest_come_from_pages() {
        let mut document = document();
        document.pages = vec![page("Games", "second")];

        assert_eq!(document.page_count(), 2);
        assert_eq!(document.active_layout(), &document.layout);

        document.active_page = 1;
        assert_eq!(
            document.active_layout(),
            &Layout::Surface {
                surface_id: "second".into()
            }
        );
        assert_eq!(document.active_page_name(), "Games");
    }

    #[test]
    fn stepping_wraps_at_both_ends() {
        let mut document = document();
        document.pages = vec![page("Games", "second")];

        assert_eq!(document.step_page(1), 1);
        assert_eq!(
            document.step_page(1),
            0,
            "past the last page comes the first"
        );
        assert_eq!(document.step_page(-1), 1, "and back the other way");
    }

    #[test]
    fn a_single_page_document_stays_put() {
        let mut document = document();
        assert_eq!(document.step_page(1), 0);
        assert_eq!(document.step_page(-1), 0);
    }

    /// A document written by a build with more pages must still draw rather
    /// than panic on an index this build cannot resolve.
    #[test]
    fn an_out_of_range_active_page_falls_back_to_the_first() {
        let mut document = document();
        document.active_page = 9;
        assert_eq!(document.active_page_index(), 0);
        assert_eq!(document.active_layout(), &document.layout);
        assert_eq!(document.active_page_name(), "Main");
    }

    #[test]
    fn layouts_yields_every_page_so_parked_surfaces_are_not_orphans() {
        let mut document = document();
        document.pages = vec![page("Games", "second"), page("Ops", "third")];
        assert_eq!(document.layouts().count(), 3);
    }

    /// Pages are additive, so a document saved before they existed loads with
    /// one page rather than failing on the missing fields.
    #[test]
    fn a_pre_pages_document_deserializes_to_a_single_page() {
        let json = serde_json::to_value(document()).expect("serializes");
        let mut map = json.as_object().expect("object").clone();
        map.remove("pages");
        map.remove("active_page");

        let restored: WorkspaceDocument =
            serde_json::from_value(serde_json::Value::Object(map)).expect("loads without pages");
        assert_eq!(restored.page_count(), 1);
        assert_eq!(restored.active_page, 0);
    }
}

#[cfg(test)]
mod surface_kind_parity_tests {
    use super::*;

    /// Every kind this build claims to know must actually deserialize.
    ///
    /// `SurfaceContent` and the derived `Known` list the variants separately,
    /// so adding a kind to one and not the other compiles cleanly and then
    /// fails only at runtime: the tag passes the known-kind check, `Known`
    /// rejects it as an unknown variant, and the whole document is refused.
    /// That is how the `prompt` kind shipped broken — the unit tests built the
    /// variant in Rust and never parsed one from JSON.
    ///
    /// A probe object carrying only `kind` is enough to tell the two failures
    /// apart: a missing variant says "unknown variant", while a recognised
    /// variant complains about the fields it still needs.
    #[test]
    fn every_known_kind_has_a_deserializable_variant() {
        for tag in KNOWN_SURFACE_KINDS {
            let probe = serde_json::json!({ "kind": tag });
            if let Err(error) = Known::deserialize(&probe) {
                assert!(
                    !error.to_string().contains("unknown variant"),
                    "{tag:?} is listed in KNOWN_SURFACE_KINDS but Known has no variant for it: \
                     a document using it would be refused whole"
                );
            }
        }
    }

    #[test]
    fn a_prompt_surface_round_trips_through_json() {
        let content = SurfaceContent::Prompt {
            target: "transmog".into(),
            placeholder: Some("Describe a part".into()),
            session: None,
            task_kinds: vec!["Part".into()],
            task_targets: BTreeMap::new(),
        };
        let json = serde_json::to_value(&content).expect("serializes");
        assert_eq!(json["kind"], "prompt");

        let parsed: SurfaceContent = serde_json::from_value(json).expect("parses back");
        assert_eq!(parsed, content, "a prompt must not degrade to Unsupported");
    }

    #[test]
    fn an_external_surface_persists_only_its_stable_source_id() {
        let content = SurfaceContent::ExternalSurface {
            source_id: "synesthesia/mix-overview".into(),
        };
        let json = serde_json::to_value(&content).expect("serializes");
        assert_eq!(json["kind"], "external_surface");
        assert_eq!(json["source_id"], "synesthesia/mix-overview");
        let parsed: SurfaceContent = serde_json::from_value(json).expect("parses back");
        assert_eq!(parsed, content);
    }

    /// The placeholder is optional, so a prompt without one still parses.
    #[test]
    fn a_prompt_without_a_placeholder_parses() {
        let parsed: SurfaceContent =
            serde_json::from_value(serde_json::json!({"kind": "prompt", "target": "lob"}))
                .expect("parses");
        assert_eq!(
            parsed,
            SurfaceContent::Prompt {
                target: "lob".into(),
                placeholder: None,
                session: None,
                task_kinds: Vec::new(),
                task_targets: BTreeMap::new(),
            }
        );
    }

    /// A pinned session must survive the round trip, and an unpinned one must
    /// stay absent rather than becoming null — the tool reads "absent" as
    /// "use your current session".
    #[test]
    fn a_pinned_session_round_trips_and_an_unpinned_one_stays_absent() {
        let pinned = SurfaceContent::Prompt {
            target: "operator".into(),
            placeholder: None,
            session: Some("ses_9f2".into()),
            task_kinds: Vec::new(),
            task_targets: BTreeMap::new(),
        };
        let json = serde_json::to_value(&pinned).expect("serializes");
        assert_eq!(json["session"], "ses_9f2");
        assert_eq!(
            serde_json::from_value::<SurfaceContent>(json).expect("parses"),
            pinned
        );

        let unpinned = SurfaceContent::Prompt {
            target: "operator".into(),
            placeholder: None,
            session: None,
            task_kinds: Vec::new(),
            task_targets: BTreeMap::new(),
        };
        let json = serde_json::to_value(&unpinned).expect("serializes");
        assert!(
            json.get("session").is_none(),
            "unpinned must be absent: {json}"
        );
    }

    /// A Spore lease round-trips, and a frame format this build cannot import
    /// is refused by name rather than drawn wrong.
    #[test]
    fn a_gpu_lease_roundtrips_and_defaults_its_format() {
        let raw = serde_json::json!({
            "kind": "gpu",
            "source_id": "markdown",
            "width": 1280,
            "height": 720,
            "revision": 7
        });
        let parsed: SurfaceContent = serde_json::from_value(raw).expect("parses");
        assert_eq!(parsed.kind_tag(), "gpu");
        assert!(matches!(
            parsed,
            SurfaceContent::Gpu {
                width: 1280,
                height: 720,
                revision: 7,
                ..
            }
        ));

        let value = serde_json::to_value(&parsed).expect("serializes");
        assert_eq!(value["kind"], "gpu");
        assert_eq!(value["format"], "rgba8");
        assert_eq!(value["source_id"], "markdown");
        assert_eq!(value["revision"], 7);
    }

    /// A kind from a newer build still degrades to one placeholder tile rather
    /// than taking the document down — the behaviour `prompt` briefly broke.
    #[test]
    fn an_unknown_kind_is_still_retained_verbatim() {
        let raw = serde_json::json!({"kind": "hologram", "spin": 3});
        let parsed: SurfaceContent = serde_json::from_value(raw.clone()).expect("parses");
        assert_eq!(parsed, SurfaceContent::Unsupported(raw));
    }
}

#[cfg(test)]
mod video_matte_tests {
    use super::*;
    #[test]
    fn stream_matte_is_retained_and_validated() {
        let value = serde_json::json!({"kind":"stream","url":"http://192.168.2.67/video.m3u8","matte":{
            "source_size":[1280,960],"regions":[{"bounds":[0,0,0.625,1],"color":[0,0,0],"cutoff":0.01,"feather":0.02}]
        }});
        let content: SurfaceContent = serde_json::from_value(value.clone()).unwrap();
        let reparsed: SurfaceContent =
            serde_json::from_value(serde_json::to_value(&content).unwrap()).unwrap();
        assert_eq!(content, reparsed);
        let SurfaceContent::Stream {
            matte: Some(matte), ..
        } = content
        else {
            panic!("matte dropped")
        };
        matte.validate().unwrap();
        let mut invalid = matte;
        invalid.regions[0].bounds[2] = 2.0;
        assert!(invalid.validate().is_err());
    }
}
