//! Mu TUI backend for the shared Canvas/Soil widget dashboard model.
//!
//! The dashboard file is the single declarative component model: stable widget
//! ids, machine bindings and `WidgetSpec` data are shared with the graphical
//! Canvas renderer (a workspace document generated from the same file). This
//! crate owns terminal cell layout, focus/keyboard navigation, Braille/Unicode
//! charts, dirty-cell ANSI output and bounded caches. It has no dependency on
//! libghostty or the terminal emulator: native PTY/Kitty plumbing stays in
//! `crates/canvas/src/terminal.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use canvas_widgets::{
    EventEntry, HierarchyNode, MetricSeries, NodeSummaryItem, SeriesPoint, StatusLevel, WidgetKind,
    WidgetSpec,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DASHBOARD_SCHEMA: &str = "soil.mu.dashboard.v1";
const MAX_COMPONENTS: usize = 32;
const MAX_MEDIA_BYTES: u64 = 8 * 1024 * 1024;
const MAX_MEDIA_DIMENSION: u32 = 8192;
const PANEL_CACHE_MAX: usize = 24;
const KITTY_CACHE_MAX: usize = 8;
pub const CELL_PIXEL_WIDTH: u32 = 8;
pub const CELL_PIXEL_HEIGHT: u32 = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuDashboard {
    #[serde(default = "default_schema")]
    pub schema: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub source: Option<String>,
    pub components: Vec<MuComponent>,
    #[serde(default)]
    pub bindings: BTreeMap<String, MuBinding>,
    #[serde(default)]
    pub media: BTreeMap<String, MuMedia>,
}

fn default_schema() -> String {
    DASHBOARD_SCHEMA.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuComponent {
    pub id: String,
    #[serde(default)]
    pub binding: Option<String>,
    #[serde(default = "default_revision")]
    pub revision: u64,
    pub widget: WidgetSpec,
}

fn default_revision() -> u64 {
    1
}

/// Stable reactive binding identity shared with Canvas workspace documents.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuBinding {
    pub source: String,
    pub contract: String,
    #[serde(default = "default_revision")]
    pub revision: u64,
}

/// Host-authorized bounded media descriptor. The path is resolved relative to
/// the dashboard file and validated against this descriptor before Kitty or
/// ANSI fallback presentation, matching the Soil/Journals adapter boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuMedia {
    pub path: String,
    pub alt: String,
    pub media_type: String,
    pub sha256: String,
    pub byte_length: u64,
    pub width: u32,
    pub height: u32,
}

/// Reactive data update: only components named in the snapshot change; the
/// graphical Canvas consumes the same widget kinds/ids through its bindings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MuSnapshot {
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub components: BTreeMap<String, WidgetSpec>,
}

impl MuDashboard {
    pub fn from_json(input: &str) -> Result<Self, String> {
        let dashboard: Self =
            serde_json::from_str(input).map_err(|error| format!("dashboard parse: {error}"))?;
        dashboard.validate()?;
        Ok(dashboard)
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        Self::from_json(&text)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != DASHBOARD_SCHEMA {
            return Err(format!(
                "unsupported dashboard schema {:?} (expected {DASHBOARD_SCHEMA})",
                self.schema
            ));
        }
        if self.id.trim().is_empty() || self.id.len() > 128 || self.title.trim().is_empty() {
            return Err("dashboard requires a bounded id and title".into());
        }
        if self.components.is_empty() || self.components.len() > MAX_COMPONENTS {
            return Err(format!("dashboard requires 1-{MAX_COMPONENTS} components"));
        }
        let mut ids = BTreeSet::new();
        for component in &self.components {
            if component.id.trim().is_empty() || component.id.len() > 128 {
                return Err("component id is empty or too long".into());
            }
            if !ids.insert(component.id.as_str()) {
                return Err(format!("duplicate component id {}", component.id));
            }
            if component.widget.id != component.id {
                return Err(format!(
                    "component {} embeds widget {}; identity must match",
                    component.id, component.widget.id
                ));
            }
            if let Some(binding) = &component.binding {
                if !self.bindings.contains_key(binding) {
                    return Err(format!(
                        "component {} names unknown binding {binding}",
                        component.id
                    ));
                }
            }
            component
                .widget
                .validate()
                .map_err(|error| format!("component {}: {error}", component.id))?;
        }
        for (binding_id, binding) in &self.bindings {
            if binding_id.trim().is_empty()
                || binding.source.trim().is_empty()
                || binding.contract.trim().is_empty()
            {
                return Err(format!("binding {binding_id} is incomplete"));
            }
        }
        for (media_id, media) in &self.media {
            validate_media_descriptor(media_id, media)?;
        }
        Ok(())
    }

    /// Apply a bounded reactive snapshot to the components it names. The
    /// widget kind must stay identical, so identity and the graphical
    /// renderer's layout contract cannot silently change.
    pub fn apply_snapshot(&mut self, snapshot: &MuSnapshot) -> Result<Vec<String>, String> {
        let mut changed = Vec::new();
        for (id, widget) in &snapshot.components {
            let component = self
                .components
                .iter_mut()
                .find(|component| component.id == *id)
                .ok_or_else(|| format!("snapshot names unknown component {id}"))?;
            if widget.id != *id {
                return Err(format!(
                    "snapshot widget {} does not match component {id}",
                    widget.id
                ));
            }
            if std::mem::discriminant(&component.widget.kind)
                != std::mem::discriminant(&widget.kind)
            {
                return Err(format!("snapshot changed widget kind for component {id}"));
            }
            widget
                .validate()
                .map_err(|error| format!("snapshot component {id}: {error}"))?;
            component.widget = widget.clone();
            component.revision = component
                .revision
                .max(1)
                .saturating_add(1)
                .max(snapshot.revision);
            if let Some(binding_id) = &component.binding
                && let Some(binding) = self.bindings.get_mut(binding_id)
            {
                binding.revision = snapshot.revision.max(binding.revision);
            }
            changed.push(id.clone());
        }
        Ok(changed)
    }

    pub fn component_index(&self, id: &str) -> Option<usize> {
        self.components
            .iter()
            .position(|component| component.id == id)
    }

    pub fn focused_id(&self, state: &TuiState) -> Option<&str> {
        self.components
            .get(state.focus.min(self.components.len().saturating_sub(1)))
            .map(|component| component.id.as_str())
    }
}

fn validate_media_descriptor(id: &str, media: &MuMedia) -> Result<(), String> {
    if id.trim().is_empty() || id.len() > 64 {
        return Err("media id is invalid".into());
    }
    if !matches!(
        media.media_type.as_str(),
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    ) {
        return Err(format!(
            "media {id}: unsupported media type {}",
            media.media_type
        ));
    }
    if media.byte_length == 0 || media.byte_length > MAX_MEDIA_BYTES {
        return Err(format!("media {id}: asset is not bounded"));
    }
    if media.width == 0
        || media.height == 0
        || media.width > MAX_MEDIA_DIMENSION
        || media.height > MAX_MEDIA_DIMENSION
    {
        return Err(format!("media {id}: dimensions out of bounds"));
    }
    if media.sha256.len() != 64 || !media.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("media {id}: invalid SHA-256"));
    }
    if media.alt.trim().is_empty()
        || media.alt.len() > 200
        || media.alt.chars().any(char::is_control)
    {
        return Err(format!("media {id}: invalid alt text"));
    }
    if media.path.is_empty() || Path::new(&media.path).is_absolute() || media.path.contains("..") {
        return Err(format!("media {id}: path must be dashboard-relative"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Cell grid + ANSI diff
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub fg: Option<u8>,
    pub bg: Option<u8>,
    pub bold: bool,
    pub faint: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl Style {
    pub const DEFAULT: Self = Self {
        fg: None,
        bg: None,
        bold: false,
        faint: false,
        underline: false,
        reverse: false,
    };

    pub const fn fg(color: u8) -> Self {
        Self {
            fg: Some(color),
            ..Self::DEFAULT
        }
    }

    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub const fn faint(self) -> Self {
        Self {
            faint: true,
            ..self
        }
    }

    pub const fn reverse(self) -> Self {
        Self {
            reverse: true,
            ..self
        }
    }

    pub const fn underline(self) -> Self {
        Self {
            underline: true,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: Style,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: Style::DEFAULT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            cells: vec![Cell::default(); usize::from(width) * usize::from(height)],
        }
    }

    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.cells
            .get(usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    pub fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.cells
            .get_mut(usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    pub fn put(&mut self, x: u16, y: u16, ch: char, style: Style) {
        if x >= self.width || y >= self.height {
            return;
        }
        let width = char_width(ch);
        if let Some(cell) = self.cell_mut(x, y) {
            cell.ch = ch;
            cell.style = style;
        }
        if width == 2 && x + 1 < self.width {
            if let Some(cell) = self.cell_mut(x + 1, y) {
                cell.ch = ' ';
                cell.style = style;
            }
        }
    }

    pub fn write(&mut self, mut x: u16, y: u16, text: &str, style: Style, max_x: u16) -> u16 {
        let limit = max_x.min(self.width);
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let w = char_width(ch) as u16;
            if x + w > limit {
                break;
            }
            self.put(x, y, ch, style);
            x += w;
        }
        x
    }

    pub fn put_clipped(&mut self, x: u16, y: u16, width: u16, text: &str, style: Style) {
        self.write(x, y, text, style, x.saturating_add(width));
    }

    pub fn fill_rect(&mut self, x: u16, y: u16, w: u16, h: u16, ch: char, style: Style) {
        for row in y..y.saturating_add(h).min(self.height) {
            for col in x..x.saturating_add(w).min(self.width) {
                self.put(col, row, ch, style);
            }
        }
    }

    pub fn draw_box(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        style: Style,
        title: &str,
        focused: bool,
    ) {
        if w < 2 || h < 2 || x >= self.width || y >= self.height {
            return;
        }
        let right = (x + w - 1).min(self.width - 1);
        let bottom = (y + h - 1).min(self.height - 1);
        for col in x..=right {
            let ch = if col == x {
                '╭'
            } else if col == right {
                '╮'
            } else {
                '─'
            };
            self.put(col, y, ch, style);
            let bch = if col == x {
                '╰'
            } else if col == right {
                '╯'
            } else {
                '─'
            };
            if bottom != y {
                self.put(col, bottom, bch, style);
            }
        }
        for row in y.saturating_add(1)..bottom {
            self.put(x, row, '│', style);
            if right != x {
                self.put(right, row, '│', style);
            }
        }
        let marker = if focused { "▸ " } else { "  " };
        let label = format!(" {marker}{title} ");
        let max_x = right.saturating_sub(1);
        if max_x > x + 1 {
            self.write(x + 2, y, &label, style.bold(), max_x);
        }
    }

    pub fn blit_clipped(&mut self, src: &Grid, ox: u16, oy: u16, clip_y0: u16, clip_y1: u16) {
        for sy in 0..src.height {
            let y = oy.saturating_add(sy);
            if y < clip_y0 || y >= clip_y1 || y >= self.height {
                continue;
            }
            for sx in 0..src.width {
                let x = ox.saturating_add(sx);
                if x >= self.width {
                    break;
                }
                if let Some(cell) = src.cell(sx, sy)
                    && let Some(dst) = self.cell_mut(x, y)
                {
                    *dst = *cell;
                }
            }
        }
    }

    pub fn to_plain(&self) -> String {
        let mut out = String::new();
        for y in 0..self.height {
            let mut line = String::new();
            for x in 0..self.width {
                if let Some(cell) = self.cell(x, y) {
                    line.push(cell.ch);
                }
            }
            out.push_str(line.trim_end());
            if y + 1 < self.height {
                out.push('\n');
            }
        }
        out
    }

    pub fn diff_positions(&self, previous: &Grid) -> Vec<(u16, u16)> {
        let mut dirty = Vec::new();
        if self.width != previous.width || self.height != previous.height {
            for y in 0..self.height {
                for x in 0..self.width {
                    dirty.push((x, y));
                }
            }
            return dirty;
        }
        for y in 0..self.height {
            for x in 0..self.width {
                if self.cell(x, y) != previous.cell(x, y) {
                    dirty.push((x, y));
                }
            }
        }
        dirty
    }

    pub fn render_ansi_diff(&self, previous: Option<&Grid>) -> (Vec<u8>, usize) {
        let mut out = Vec::new();
        let full = previous.is_none_or(|old| old.width != self.width || old.height != self.height);
        if full {
            out.extend_from_slice(b"\x1b[0m\x1b[2J\x1b[H");
            for y in 0..self.height {
                for x in 0..self.width {
                    if let Some(cell) = self.cell(x, y) {
                        out.extend_from_slice(b"\x1b[0m");
                        append_style(&mut out, cell.style);
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(cell.ch.encode_utf8(&mut buf).as_bytes());
                    }
                }
                if y + 1 < self.height {
                    out.extend_from_slice(b"\r\n");
                }
            }
            out.extend_from_slice(b"\x1b[0m");
            return (out, usize::from(self.width) * usize::from(self.height));
        }
        let previous = previous.expect("checked above");
        let dirty = self.diff_positions(previous);
        out.extend_from_slice(b"\x1b[0m");
        let mut last_style: Option<Style> = None;
        for (x, y) in &dirty {
            if let Some(cell) = self.cell(*x, *y) {
                out.extend_from_slice(format!("\x1b[{};{}H", y + 1, x + 1).as_bytes());
                if last_style != Some(cell.style) {
                    out.extend_from_slice(b"\x1b[0m");
                    append_style(&mut out, cell.style);
                    last_style = Some(cell.style);
                }
                let mut buf = [0u8; 4];
                out.extend_from_slice(cell.ch.encode_utf8(&mut buf).as_bytes());
            }
        }
        out.extend_from_slice(b"\x1b[0m");
        (out, dirty.len())
    }
}

fn append_style(out: &mut Vec<u8>, style: Style) {
    if style.bold {
        out.extend_from_slice(b"\x1b[1m");
    }
    if style.faint {
        out.extend_from_slice(b"\x1b[2m");
    }
    if style.underline {
        out.extend_from_slice(b"\x1b[4m");
    }
    if style.reverse {
        out.extend_from_slice(b"\x1b[7m");
    }
    if let Some(fg) = style.fg {
        out.extend_from_slice(format!("\x1b[38;5;{fg}m").as_bytes());
    }
    if let Some(bg) = style.bg {
        out.extend_from_slice(format!("\x1b[48;5;{bg}m").as_bytes());
    }
}

pub fn char_width(ch: char) -> usize {
    match ch as u32 {
        0x1100..=0x115f
        | 0x2329..=0x232a
        | 0x2e80..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe10..=0xfe19
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f900..=0x1f9ff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// Bounded LRU cache
// ---------------------------------------------------------------------------

pub struct LruCache<K: Ord + Clone, V> {
    max: usize,
    tick: u64,
    entries: BTreeMap<K, (u64, V)>,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            tick: 0,
            entries: BTreeMap::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        if let Some((stamp, value)) = self.entries.get_mut(key) {
            *stamp = tick;
            self.hits = self.hits.saturating_add(1);
            Some(value)
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    pub fn put(&mut self, key: K, value: V) {
        if self.max == 0 {
            return;
        }
        self.tick = self.tick.saturating_add(1);
        self.entries.insert(key, (self.tick, value));
        while self.entries.len() > self.max {
            let evict = self
                .entries
                .iter()
                .min_by_key(|(_, (stamp, _))| *stamp)
                .map(|(key, _)| key.clone());
            if let Some(key) = evict {
                self.entries.remove(&key);
                self.evictions = self.evictions.saturating_add(1);
            } else {
                break;
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Journals Kitty presenter (same adapter boundary as Soil/Journals)
// ---------------------------------------------------------------------------

/// Kitty rich-graphic presenter following Soil/Journals
/// `tools/devex/kitty_present.py`: validate the bounded descriptor and
/// host-authorized path, then delegate negotiation/placement to `kitten icat`
/// with stream transfer (`a=T`/`f=100`). ANSI fallback is owned by the widget
/// renderer when Kitty is disabled, unavailable, or validation refuses.
pub struct KittyPresenter {
    pub kitten: PathBuf,
    pub enabled: bool,
    cache: LruCache<(String, String, u16, u16, u16, u16, u16, u16), Vec<u8>>,
    pub invocations: u64,
}

impl KittyPresenter {
    pub fn new(kitten: PathBuf, enabled: bool) -> Self {
        Self {
            kitten,
            enabled,
            cache: LruCache::new(KITTY_CACHE_MAX),
            invocations: 0,
        }
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    pub fn evictions(&self) -> u64 {
        self.cache.evictions
    }

    /// Build the exact kitten invocation used for a placement. Exposed for
    /// deterministic tests without spawning a process.
    /// Build the exact kitten invocation used for a placement. Exposed for
    /// deterministic tests without spawning a process.
    pub fn command_args(
        media: &MuMedia,
        resolved: &Path,
        place: (u16, u16, u16, u16),
        cols: u16,
        rows: u16,
    ) -> Vec<String> {
        let (x, y, w, h) = place;
        let _ = media;
        vec![
            "icat".to_string(),
            "--transfer-mode".to_string(),
            "stream".to_string(),
            "--passthrough".to_string(),
            "none".to_string(),
            "--use-window-size".to_string(),
            format!(
                "{cols},{rows},{},{}",
                u32::from(cols) * CELL_PIXEL_WIDTH,
                u32::from(rows) * CELL_PIXEL_HEIGHT
            ),
            "--place".to_string(),
            format!("{w}x{h}@{}x{}", x + 1, y + 1),
            "--stdin".to_string(),
            "no".to_string(),
            resolved.display().to_string(),
        ]
    }

    /// Validate the Journal descriptor + host path, then place through the
    /// existing `kitten icat` stream adapter. Results are cached by descriptor
    /// hash + placement so a steady frame never spawns a process.
    pub fn present(
        &mut self,
        media_id: &str,
        media: &MuMedia,
        media_root: &Path,
        place: (u16, u16, u16, u16),
        cols: u16,
        rows: u16,
    ) -> Result<Vec<u8>, String> {
        if !self.enabled {
            return Err("kitty disabled".into());
        }
        validate_media_descriptor(media_id, media)?;
        let resolved = media_root.join(&media.path);
        let metadata = std::fs::metadata(&resolved)
            .map_err(|error| format!("media {}: {error}", resolved.display()))?;
        if !metadata.is_file() || metadata.len() != media.byte_length {
            return Err(format!(
                "media {media_id}: byte length {} does not match descriptor {}",
                metadata.len(),
                media.byte_length
            ));
        }
        let bytes = std::fs::read(&resolved)
            .map_err(|error| format!("media {}: {error}", resolved.display()))?;
        let digest = Sha256::digest(&bytes);
        let actual: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        if !actual.eq_ignore_ascii_case(&media.sha256) {
            return Err(format!("media {media_id}: SHA-256 mismatch"));
        }
        let key = (
            media_id.to_string(),
            media.sha256.clone(),
            place.0,
            place.1,
            place.2,
            place.3,
            cols,
            rows,
        );
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached.clone());
        }
        if !self.kitten.is_file() {
            return Err(format!("kitten not found at {}", self.kitten.display()));
        }
        let args = Self::command_args(media, &resolved, place, cols, rows);
        self.invocations = self.invocations.saturating_add(1);
        let output = Command::new(&self.kitten)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("kitten icat: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "kitten icat exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        if !output.stdout.windows(3).any(|window| window == b"\x1b_G") {
            return Err("kitten icat produced no Kitty APC stream".into());
        }
        self.cache.put(key, output.stdout.clone());
        Ok(output.stdout)
    }
}

// ---------------------------------------------------------------------------
// State, layout and rendering
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

pub fn parse_key_bytes(bytes: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b'\t' => {
                keys.push(Key::Tab);
                index += 1;
            }
            b'\r' | b'\n' => {
                keys.push(Key::Enter);
                index += 1;
            }
            0x1b => {
                if bytes.get(index + 1) == Some(&b'[') {
                    match bytes.get(index + 2).copied() {
                        Some(b'A') => keys.push(Key::Up),
                        Some(b'B') => keys.push(Key::Down),
                        Some(b'C') => keys.push(Key::Right),
                        Some(b'D') => keys.push(Key::Left),
                        Some(b'Z') => keys.push(Key::BackTab),
                        _ => keys.push(Key::Escape),
                    }
                    index += 3;
                    while index < bytes.len() && !bytes[index].is_ascii_alphabetic() {
                        index += 1;
                    }
                    if index < bytes.len() {
                        index += 1;
                    }
                } else {
                    keys.push(Key::Escape);
                    index += 1;
                }
            }
            byte if byte.is_ascii_graphic() || byte == b' ' => {
                keys.push(Key::Char(byte as char));
                index += 1;
            }
            _ => index += 1,
        }
    }
    keys
}

#[derive(Debug, Clone)]
pub struct TuiState {
    pub focus: usize,
    pub selected: BTreeMap<String, usize>,
    pub activated: BTreeMap<String, String>,
    pub show_kitty: bool,
}

impl Default for TuiState {
    fn default() -> Self {
        Self {
            focus: 0,
            selected: BTreeMap::new(),
            activated: BTreeMap::new(),
            show_kitty: true,
        }
    }
}

impl TuiState {
    pub fn selected(&self, id: &str) -> usize {
        self.selected.get(id).copied().unwrap_or(0)
    }

    pub fn set_selected(&mut self, id: &str, value: usize) {
        self.selected.insert(id.to_string(), value);
    }

    pub fn apply_key(&mut self, key: Key, dashboard: &MuDashboard) -> bool {
        let count = dashboard.components.len();
        if count == 0 {
            return false;
        }
        let focus = self.focus.min(count - 1);
        let component = &dashboard.components[focus];
        let id = component.id.as_str();
        let current = self.selected(id);
        match key {
            Key::Char('g') => {
                self.show_kitty = !self.show_kitty;
                true
            }
            Key::Tab => {
                self.focus = (focus + 1) % count;
                true
            }
            Key::BackTab => {
                self.focus = (focus + count - 1) % count;
                true
            }
            Key::Up => {
                if current > 0 {
                    self.set_selected(id, current - 1);
                    true
                } else {
                    false
                }
            }
            Key::Down => {
                let max = widget_selection_count(&component.widget);
                if max > 0 && current + 1 < max {
                    self.set_selected(id, current + 1);
                    true
                } else {
                    false
                }
            }
            Key::Left => {
                if is_form_widget(&component.widget) {
                    let next = current.saturating_sub(1);
                    self.set_selected(id, next);
                    true
                } else {
                    self.focus = (focus + count - 1) % count;
                    true
                }
            }
            Key::Right => {
                if is_form_widget(&component.widget) {
                    let max = widget_selection_count(&component.widget);
                    let next = (current + 1).min(max.saturating_sub(1));
                    self.set_selected(id, next);
                    true
                } else {
                    self.focus = (focus + 1) % count;
                    true
                }
            }
            Key::Enter | Key::Char(' ') => {
                let action = activate_widget(&component.widget, current);
                if let Some(action) = action {
                    self.activated.insert(id.to_string(), action);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}

fn is_form_widget(widget: &WidgetSpec) -> bool {
    matches!(
        widget.kind,
        WidgetKind::ApprovalCard { .. } | WidgetKind::CommandPalette { .. }
    )
}

fn widget_selection_count(widget: &WidgetSpec) -> usize {
    match &widget.kind {
        WidgetKind::StatusList { nodes, .. } => nodes.len(),
        WidgetKind::Table { rows, .. } => rows.len(),
        WidgetKind::EventLog { entries, .. } => entries.len(),
        WidgetKind::Hierarchy { nodes, .. } => nodes.len(),
        WidgetKind::ApprovalCard { .. } => 2,
        WidgetKind::CommandPalette { results, .. } => results.len(),
        _ => 0,
    }
}

fn activate_widget(widget: &WidgetSpec, selected: usize) -> Option<String> {
    match &widget.kind {
        WidgetKind::ApprovalCard {
            approve_action,
            deny_action,
            ..
        } => Some(if selected == 0 {
            format!("local-activate:{approve_action}")
        } else {
            format!("local-activate:{deny_action}")
        }),
        WidgetKind::CommandPalette { results, .. } => results
            .get(selected)
            .map(|result| format!("local-activate:{}", result.id)),
        WidgetKind::StatusList { nodes, .. } => nodes
            .get(selected)
            .map(|node| format!("local-inspect:{}", node.label)),
        WidgetKind::Table { rows, .. } => rows
            .get(selected)
            .map(|row| format!("local-inspect:{}", row.first().cloned().unwrap_or_default())),
        WidgetKind::EventLog { entries, .. } => entries
            .get(selected)
            .map(|entry| format!("local-inspect:{}", entry.message)),
        WidgetKind::Hierarchy { nodes, .. } => nodes
            .get(selected)
            .map(|node| format!("local-inspect:{}", node.label)),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct PanelKey {
    id: String,
    revision: u64,
    width: u16,
    height: u16,
    state: u64,
    kitty_ok: bool,
}

fn panel_state_hash(
    state: &TuiState,
    component: &MuComponent,
    focused: bool,
    kitty_ok: bool,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    state.selected(&component.id).hash(&mut hasher);
    state.activated.get(&component.id).hash(&mut hasher);
    focused.hash(&mut hasher);
    kitty_ok.hash(&mut hasher);
    hasher.finish()
}

pub struct RenderOptions {
    pub cols: u16,
    pub rows: u16,
    pub media_root: PathBuf,
}

pub struct RenderResult {
    pub grid: Grid,
    pub ansi: Vec<u8>,
    pub dirty_cells: usize,
    pub full_frame: bool,
    pub focused: String,
    pub kitty: Option<Vec<u8>>,
    pub kitty_cleared: bool,
    pub cache_len: usize,
    pub cache_evictions: u64,
    pub kitty_cache_len: usize,
    pub kitty_evictions: u64,
}

pub struct TuiApp {
    pub dashboard: MuDashboard,
    pub state: TuiState,
    pub presenter: KittyPresenter,
    cache: LruCache<PanelKey, Grid>,
    previous_grid: Option<Grid>,
    last_kitty_key: Option<String>,
}

impl TuiApp {
    pub fn new(dashboard: MuDashboard, kitten: PathBuf, kitty_enabled: bool) -> Self {
        let mut state = TuiState::default();
        state.show_kitty = kitty_enabled;
        Self {
            dashboard,
            state,
            presenter: KittyPresenter::new(kitten, kitty_enabled),
            cache: LruCache::new(PANEL_CACHE_MAX),
            previous_grid: None,
            last_kitty_key: None,
        }
    }

    pub fn set_kitty_enabled(&mut self, enabled: bool) {
        self.presenter.enabled = enabled;
        self.state.show_kitty = enabled;
    }

    pub fn invalidate_grid(&mut self) {
        self.previous_grid = None;
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    pub fn cache_evictions(&self) -> u64 {
        self.cache.evictions
    }

    pub fn render(&mut self, options: &RenderOptions) -> RenderResult {
        let cols = options.cols.max(20);
        let rows = options.rows.max(8);
        let focused_index = self.state.focus.min(self.dashboard.components.len() - 1);
        let focused_id = self
            .dashboard
            .components
            .get(focused_index)
            .map(|component| component.id.clone())
            .unwrap_or_default();
        let mut grid = Grid::new(cols, rows);
        let content_y = 2u16.min(rows);
        let footer_y = rows.saturating_sub(1);
        let content_h = footer_y.saturating_sub(content_y);
        render_header(&mut grid, &self.dashboard, cols);
        render_footer(&mut grid, &self.state, cols, rows.saturating_sub(1));

        let heights: Vec<u16> = self
            .dashboard
            .components
            .iter()
            .map(|component| {
                panel_height(
                    &component.widget,
                    self.state.show_kitty && self.presenter.enabled,
                )
            })
            .collect();
        let total: u16 = heights.iter().copied().sum();
        let mut focus_top = 0u16;
        for (index, height) in heights.iter().enumerate() {
            if index == focused_index {
                break;
            }
            focus_top = focus_top.saturating_add(*height);
        }
        let focus_bottom = focus_top.saturating_add(heights[focused_index]);
        let mut scroll = 0u16;
        if focus_bottom > content_h {
            scroll = focus_bottom.saturating_sub(content_h);
        }
        if focus_top < scroll {
            scroll = focus_top;
        }
        let max_scroll = total.saturating_sub(content_h);
        scroll = scroll.min(max_scroll);

        let mut y_cursor = content_y;
        let mut panel_top = 0u16;
        let mut kitty_output: Option<Vec<u8>> = None;
        let mut kitty_key: Option<String> = None;
        for (index, component) in self.dashboard.components.iter().enumerate() {
            let height = heights[index];
            let top = panel_top;
            panel_top = panel_top.saturating_add(height);
            if panel_top <= scroll {
                continue;
            }
            let screen_y = y_cursor + top.saturating_sub(scroll);
            if screen_y >= footer_y {
                continue;
            }
            let width = cols;
            let focused = index == focused_index;
            let mut media_ok = false;
            let mut media_fallback_reason: Option<String> = None;
            if let WidgetKind::MediaCard { artwork_source, .. } = &component.widget.kind
                && self.state.show_kitty
                && self.presenter.enabled
            {
                let media_id = artwork_source.as_deref().unwrap_or("soil-rich");
                if let Some(media) = self.dashboard.media.get(media_id) {
                    let inner_x = 1u16;
                    let inner_y = screen_y.saturating_add(1);
                    let inner_w = width.saturating_sub(2).max(1);
                    let inner_h = height.saturating_sub(2).max(1);
                    match self.presenter.present(
                        media_id,
                        media,
                        &options.media_root,
                        (inner_x, inner_y, inner_w, inner_h),
                        cols,
                        rows,
                    ) {
                        Ok(sequence) => {
                            media_ok = true;
                            kitty_key = Some(format!(
                                "{}:{}:{}:{}:{}:{}:{}",
                                media_id, media.sha256, inner_x, inner_y, inner_w, inner_h, scroll
                            ));
                            kitty_output = Some(sequence);
                        }
                        Err(reason) => media_fallback_reason = Some(reason),
                    }
                } else {
                    media_fallback_reason = Some(format!("media {media_id} is not declared"));
                }
            }
            let key = PanelKey {
                id: component.id.clone(),
                revision: component.revision,
                width,
                height,
                state: panel_state_hash(&self.state, component, focused, media_ok),
                kitty_ok: media_ok,
            };
            let panel = if let Some(cached) = self.cache.get(&key) {
                cached.clone()
            } else {
                let rendered = render_component(
                    component,
                    width,
                    height,
                    &self.state,
                    focused,
                    media_ok,
                    media_fallback_reason.as_deref(),
                );
                self.cache.put(key, rendered.clone());
                rendered
            };
            grid.blit_clipped(&panel, 0, screen_y, content_y, footer_y);
            y_cursor = y_cursor.saturating_add(0);
        }

        let kitty_cleared = self.last_kitty_key.is_some() && kitty_key != self.last_kitty_key;
        let kitty = if kitty_key != self.last_kitty_key {
            self.last_kitty_key = kitty_key;
            kitty_output
        } else {
            None
        };

        let (ansi, dirty_cells) = grid.render_ansi_diff(self.previous_grid.as_ref());
        let full_frame = self
            .previous_grid
            .as_ref()
            .is_none_or(|old| old.width != grid.width || old.height != grid.height);
        self.previous_grid = Some(grid.clone());
        RenderResult {
            grid,
            ansi,
            dirty_cells,
            full_frame,
            focused: focused_id,
            kitty,
            kitty_cleared,
            cache_len: self.cache.len(),
            cache_evictions: self.cache.evictions,
            kitty_cache_len: self.presenter.cache_len(),
            kitty_evictions: self.presenter.evictions(),
        }
    }
}

fn render_header(grid: &mut Grid, dashboard: &MuDashboard, cols: u16) {
    let style = Style::fg(15).bold();
    let muted = Style::fg(8);
    let title = format!(" {} ", dashboard.title);
    grid.put_clipped(0, 0, cols, &title, style);
    let badge = " FIXTURE · soil.mu.dashboard.v1 ";
    if cols > title.chars().count() as u16 + badge.chars().count() as u16 {
        let x = cols.saturating_sub(badge.chars().count() as u16);
        grid.put_clipped(x, 0, cols.saturating_sub(x), badge, Style::fg(3));
    }
    for x in 0..cols {
        grid.put(x, 1, '─', muted);
    }
}

fn render_footer(grid: &mut Grid, state: &TuiState, cols: u16, row: u16) {
    let kitty = if state.show_kitty { "on" } else { "off" };
    let help = format!(
        " Tab/←→ focus · ↑↓ select · Enter act · g kitty:{kitty} · q quit · no per-frame agent calls "
    );
    grid.fill_rect(0, row, cols, 1, ' ', Style::fg(8).faint());
    grid.put_clipped(0, row, cols, &help, Style::fg(9).faint());
}

fn widget_title(widget: &WidgetSpec) -> String {
    match &widget.kind {
        WidgetKind::StatusList { title, .. }
        | WidgetKind::TimeSeries { title, .. }
        | WidgetKind::Table { title, .. }
        | WidgetKind::EventLog { title, .. }
        | WidgetKind::Hierarchy { title, .. }
        | WidgetKind::RichCard { title, .. }
        | WidgetKind::MediaCard { title, .. }
        | WidgetKind::Histogram { title, .. }
        | WidgetKind::RankedBar { title, .. }
        | WidgetKind::MetricBoard { title, .. }
        | WidgetKind::PieChart { title, .. }
        | WidgetKind::StackedBar { title, .. }
        | WidgetKind::Sankey { title, .. } => title.clone(),
        WidgetKind::ApprovalCard { title, .. } => title.clone(),
        WidgetKind::CommandPalette { .. } => "Command palette".into(),
        WidgetKind::Stat { label, .. } => label.clone(),
        WidgetKind::Gauge { label, .. } => label.clone().unwrap_or_else(|| "Gauge".into()),
        _ => widget.id.clone(),
    }
}

fn panel_height(widget: &WidgetSpec, kitty_enabled: bool) -> u16 {
    match &widget.kind {
        WidgetKind::StatusList { nodes, .. } => (nodes.len().clamp(1, 4) as u16) + 2,
        WidgetKind::TimeSeries { .. } => 6,
        WidgetKind::Table { .. } => 7,
        WidgetKind::Hierarchy { .. } => 5,
        WidgetKind::ApprovalCard { .. } => 7,
        WidgetKind::CommandPalette { .. } => 6,
        WidgetKind::EventLog { .. } => 5,
        WidgetKind::MediaCard { .. } => 6,
        WidgetKind::RichCard { body, .. } => ((body.lines().count().clamp(1, 5) as u16) + 2).max(4),
        WidgetKind::Histogram { .. } | WidgetKind::RankedBar { .. } => 5,
        WidgetKind::MetricBoard { metrics, .. } => (metrics.len().clamp(1, 4) as u16) + 2,
        WidgetKind::Stat { .. } | WidgetKind::Gauge { .. } => 4,
        _ => {
            let _ = kitty_enabled;
            4
        }
    }
}

fn level_style(level: StatusLevel) -> (char, Style) {
    match level {
        StatusLevel::Good => ('●', Style::fg(2)),
        StatusLevel::Warning => ('▲', Style::fg(3)),
        StatusLevel::Critical => ('■', Style::fg(1)),
        StatusLevel::Neutral => ('○', Style::fg(8)),
    }
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut current = String::new();
        for word in raw.split_whitespace() {
            if current.is_empty() {
                if word.chars().count() > width {
                    current.extend(word.chars().take(width));
                } else {
                    current.push_str(word);
                }
            } else if current.chars().count() + 1 + word.chars().count() <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.extend(word.chars().take(width));
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_component(
    component: &MuComponent,
    width: u16,
    height: u16,
    state: &TuiState,
    focused: bool,
    kitty_ok: bool,
    media_fallback_reason: Option<&str>,
) -> Grid {
    let mut grid = Grid::new(width, height);
    let border_style = if focused {
        Style::fg(6).bold()
    } else {
        Style::fg(8)
    };
    let inner_x = 1u16;
    let inner_y = 1u16;
    let inner_w = width.saturating_sub(2).max(1);
    let inner_h = height.saturating_sub(2).max(1);
    let selected = state.selected(&component.id);
    let activated = state.activated.get(&component.id).map(String::as_str);
    match &component.widget.kind {
        WidgetKind::StatusList { nodes, .. } => {
            render_status_list(
                &mut grid, nodes, inner_x, inner_y, inner_w, inner_h, selected, focused,
            );
        }
        WidgetKind::TimeSeries { series, unit, .. } => {
            render_time_series(
                &mut grid,
                series,
                unit.as_deref(),
                inner_x,
                inner_y,
                inner_w,
                inner_h,
            );
        }
        WidgetKind::Table { columns, rows, .. } => {
            render_table(
                &mut grid, columns, rows, inner_x, inner_y, inner_w, inner_h, selected, focused,
            );
        }
        WidgetKind::EventLog { entries, .. } => {
            render_event_log(
                &mut grid, entries, inner_x, inner_y, inner_w, inner_h, selected, focused,
            );
        }
        WidgetKind::Hierarchy { nodes, .. } => {
            render_hierarchy(
                &mut grid, nodes, inner_x, inner_y, inner_w, inner_h, selected, focused,
            );
        }
        WidgetKind::ApprovalCard {
            title: _,
            summary,
            scope,
            approve_action,
            deny_action,
            provenance,
            ..
        } => {
            render_approval_form(
                &mut grid,
                summary,
                scope,
                approve_action,
                deny_action,
                provenance,
                inner_x,
                inner_y,
                inner_w,
                inner_h,
                selected,
                focused,
                activated,
            );
        }
        WidgetKind::CommandPalette { query, results, .. } => {
            render_command_palette(
                &mut grid, query, results, inner_x, inner_y, inner_w, inner_h, selected, focused,
                activated,
            );
        }
        WidgetKind::MediaCard {
            artist,
            album,
            source,
            artwork_source,
            ..
        } => {
            render_media(
                &mut grid,
                artist,
                album.as_deref(),
                source.as_deref(),
                artwork_source.as_deref().unwrap_or("soil-rich"),
                inner_x,
                inner_y,
                inner_w,
                inner_h,
                kitty_ok,
                media_fallback_reason,
            );
        }
        WidgetKind::RichCard { body, .. } => {
            let lines = wrap_text(body, inner_w as usize);
            for (index, line) in lines.iter().take(inner_h as usize).enumerate() {
                grid.put_clipped(inner_x, inner_y + index as u16, inner_w, line, Style::fg(7));
            }
        }
        WidgetKind::Stat {
            value,
            unit,
            change,
            ..
        } => {
            let text = format!(
                "{} {}{}",
                format_number(*value),
                unit.as_deref().unwrap_or(""),
                change
                    .map(|change| format!("  {change:+.1}%"))
                    .unwrap_or_default()
            );
            grid.put_clipped(inner_x, inner_y, inner_w, &text, Style::fg(15).bold());
        }
        WidgetKind::Gauge { value, .. } => {
            let ratio = (f64::from(*value) / 100.0).clamp(0.0, 1.0);
            let bar_w = inner_w.saturating_sub(8).max(4);
            let filled = (ratio * f64::from(bar_w)).round() as u16;
            let mut bar = String::new();
            for _ in 0..filled {
                bar.push('█');
            }
            for _ in filled..bar_w {
                bar.push('░');
            }
            let text = format!("{bar} {:>3.0}%", ratio * 100.0);
            grid.put_clipped(inner_x, inner_y, inner_w, &text, Style::fg(6));
        }
        WidgetKind::Histogram { buckets, unit, .. } => {
            let max = buckets
                .iter()
                .map(|b| b.count)
                .fold(0.0_f64, f64::max)
                .max(1.0);
            let bar_w = inner_w.saturating_sub(14).max(4);
            for (index, bucket) in buckets.iter().take(inner_h as usize).enumerate() {
                let filled = ((bucket.count / max) * f64::from(bar_w)).round() as u16;
                let mut row = String::new();
                for _ in 0..filled {
                    row.push('█');
                }
                for _ in filled..bar_w {
                    row.push('░');
                }
                row.push_str(&format!(
                    " {:.1}{}",
                    bucket.count,
                    unit.as_deref().unwrap_or("")
                ));
                grid.put_clipped(inner_x, inner_y + index as u16, inner_w, &row, Style::fg(5));
            }
        }
        WidgetKind::RankedBar { bars, unit, .. } => {
            let max = bars
                .iter()
                .map(|b| b.value)
                .fold(0.0_f64, f64::max)
                .max(1.0);
            for (index, bar) in bars.iter().take(inner_h as usize).enumerate() {
                let label_w = 12usize.min(inner_w as usize / 3);
                let bar_w = inner_w.saturating_sub(label_w as u16 + 10).max(3);
                let filled = ((bar.value / max) * f64::from(bar_w)).round() as u16;
                let mut row = format!("{:<label_w$}", truncate(&bar.label, label_w));
                for _ in 0..filled {
                    row.push('█');
                }
                for _ in filled..bar_w {
                    row.push('░');
                }
                row.push_str(&format!(
                    " {:.0}{}",
                    bar.value,
                    unit.as_deref().unwrap_or("")
                ));
                grid.put_clipped(inner_x, inner_y + index as u16, inner_w, &row, Style::fg(4));
            }
        }
        WidgetKind::MetricBoard { metrics, unit, .. } => {
            let value_unit = unit.as_deref().unwrap_or("");
            for (index, metric) in metrics.iter().take(inner_h as usize).enumerate() {
                let ratio = if metric.max > 0.0 {
                    (metric.value / metric.max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let bar_w = inner_w.saturating_sub(28).max(4);
                let filled = (ratio * f64::from(bar_w)).round() as u16;
                let mut row = format!("{:<14}", truncate(&metric.label, 14));
                for _ in 0..filled {
                    row.push('█');
                }
                for _ in filled..bar_w {
                    row.push('░');
                }
                row.push_str(&format!(
                    " {:.0}/{:.0}{}",
                    metric.value, metric.max, value_unit
                ));
                grid.put_clipped(inner_x, inner_y + index as u16, inner_w, &row, Style::fg(2));
            }
        }
        _ => {
            grid.put_clipped(
                inner_x,
                inner_y,
                inner_w,
                "Unsupported Mu component kind in this TUI candidate",
                Style::fg(3),
            );
        }
    }
    let title = widget_title(&component.widget);
    if let WidgetKind::ApprovalCard {
        title: card_title, ..
    } = &component.widget.kind
    {
        let _ = card_title;
    }
    grid.draw_box(0, 0, width, height, border_style, &title, focused);
    grid
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    if max <= 1 {
        return "…".chars().take(max).collect();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

fn format_number(value: f64) -> String {
    if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

#[allow(clippy::too_many_arguments)]
fn render_status_list(
    grid: &mut Grid,
    nodes: &[NodeSummaryItem],
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
) {
    if nodes.is_empty() {
        grid.put_clipped(x, y, w, "No status nodes", Style::fg(8));
        return;
    }
    let rows = h as usize;
    let start = selected
        .saturating_sub(rows.saturating_sub(1))
        .min(nodes.len().saturating_sub(rows));
    for (line, index) in (start..nodes.len()).take(rows).enumerate() {
        let node = &nodes[index];
        let (glyph, style) = level_style(node.state);
        let marker = if focused && index == selected {
            ">"
        } else {
            " "
        };
        let detail = node
            .detail
            .as_deref()
            .map(|detail| format!(" · {detail}"))
            .unwrap_or_default();
        let text = format!("{marker} {glyph} {}{detail}", node.label);
        let mut row_style = style;
        if focused && index == selected {
            row_style = row_style.reverse().bold();
        }
        grid.put_clipped(x, y + line as u16, w, &text, row_style);
    }
}

fn render_time_series(
    grid: &mut Grid,
    series: &[MetricSeries],
    unit: Option<&str>,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
) {
    let style_cycle = [2u8, 3, 5, 6, 4, 1];
    let chart_y = y + 1;
    let chart_h = h.saturating_sub(1);
    if chart_h == 0 || w == 0 || series.is_empty() {
        return;
    }
    let pixel_w = u32::from(w) * 2;
    let pixel_h = u32::from(chart_h) * 4;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for item in series {
        for point in &item.points {
            if point.x.is_finite() && point.y.is_finite() {
                min_x = min_x.min(point.x);
                max_x = max_x.max(point.x);
                min_y = min_y.min(point.y);
                max_y = max_y.max(point.y);
            }
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        grid.put_clipped(x, chart_y, w, "no samples", Style::fg(8));
        return;
    }
    let legend: Vec<String> = series
        .iter()
        .map(|item| format!("{} {}", "●", item.label))
        .collect();
    let legend_line = format!(
        "{}  [{:.1}..{:.1}{}]",
        legend.join("  "),
        min_y,
        max_y,
        unit.map(|unit| format!(" {unit}")).unwrap_or_default()
    );
    grid.put_clipped(x, y, w, &legend_line, Style::fg(6).bold());
    if (max_x - min_x).abs() < f64::EPSILON {
        min_x -= 0.5;
        max_x += 0.5;
    }
    if (max_y - min_y).abs() < f64::EPSILON {
        min_y -= 1.0;
        max_y += 1.0;
    }
    let mut masks = vec![0u8; usize::from(w) * usize::from(chart_h)];
    let mut styles = vec![Style::fg(6); usize::from(w) * usize::from(chart_h)];
    let project = |point: &SeriesPoint| -> (i32, i32) {
        let nx = ((point.x - min_x) / (max_x - min_x)).clamp(0.0, 1.0);
        let ny = ((point.y - min_y) / (max_y - min_y)).clamp(0.0, 1.0);
        (
            (nx * f64::from(pixel_w.saturating_sub(1))).round() as i32,
            ((1.0 - ny) * f64::from(pixel_h.saturating_sub(1))).round() as i32,
        )
    };
    for (series_index, item) in series.iter().enumerate() {
        let style = Style::fg(style_cycle[series_index % style_cycle.len()]);
        let mut previous: Option<(i32, i32)> = None;
        for point in &item.points {
            if !point.x.is_finite() || !point.y.is_finite() {
                previous = None;
                continue;
            }
            let current = project(point);
            if let Some(from) = previous {
                plot_line(from, current, pixel_w, pixel_h, |px, py| {
                    set_braille(&mut masks, &mut styles, w, chart_h, px, py, style);
                });
            } else {
                set_braille(
                    &mut masks,
                    &mut styles,
                    w,
                    chart_h,
                    current.0,
                    current.1,
                    style,
                );
            }
            previous = Some(current);
        }
    }
    for row in 0..chart_h {
        for col in 0..w {
            let index = usize::from(row) * usize::from(w) + usize::from(col);
            if masks[index] != 0 {
                let ch = char::from_u32(0x2800 + u32::from(masks[index])).unwrap_or(' ');
                grid.put(x + col, chart_y + row, ch, styles[index]);
            }
        }
    }
}

fn set_braille(
    masks: &mut [u8],
    styles: &mut [Style],
    cols: u16,
    rows: u16,
    px: i32,
    py: i32,
    style: Style,
) {
    if px < 0 || py < 0 {
        return;
    }
    let col = (px / 2) as u16;
    let row = (py / 4) as u16;
    if col >= cols || row >= rows {
        return;
    }
    let dot_x = (px % 2) as usize;
    let dot_y = (py % 4) as usize;
    const BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    let index = usize::from(row) * usize::from(cols) + usize::from(col);
    masks[index] |= BITS[dot_y][dot_x];
    styles[index] = style;
}

fn plot_line(
    from: (i32, i32),
    to: (i32, i32),
    max_x: u32,
    max_y: u32,
    mut plot: impl FnMut(i32, i32),
) {
    let (mut x0, mut y0) = from;
    let (x1, y1) = to;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x0 >= 0 && y0 >= 0 && x0 < max_x as i32 && y0 < max_y as i32 {
            plot(x0, y0);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_table(
    grid: &mut Grid,
    columns: &[String],
    rows: &[Vec<String>],
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
) {
    if columns.is_empty() || h == 0 {
        return;
    }
    let separator = " │ ";
    let mut widths: Vec<usize> = columns
        .iter()
        .map(|column| column.chars().count())
        .collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate().take(widths.len()) {
            widths[index] = widths[index].max(cell.chars().count());
        }
    }
    let total_available = w as usize;
    let sep_total = separator.chars().count() * columns.len().saturating_sub(1);
    let budget = total_available.saturating_sub(sep_total);
    for width in &mut widths {
        let cap = (*width).min(16).max(3);
        *width = cap;
    }
    while widths.iter().sum::<usize>() > budget && widths.iter().any(|width| *width > 3) {
        if let Some(slot) = widths.iter_mut().max_by_key(|width| **width) {
            *slot -= 1;
        }
    }
    let render_row = |grid: &mut Grid, row_y: u16, label: &str, cells: &[String], style: Style| {
        let mut line = format!("{label} ");
        for (index, column) in columns.iter().enumerate() {
            if index > 0 {
                line.push_str(separator);
            }
            let value = cells
                .get(index)
                .map(String::as_str)
                .unwrap_or(column.as_str());
            let width = widths[index];
            let text = truncate(value, width);
            line.push_str(&format!("{text:<width$}"));
        }
        grid.put_clipped(x, row_y, w, &line, style);
    };
    let header: Vec<String> = columns.to_vec();
    render_row(grid, y, " ", &header, Style::fg(6).bold());
    let visible_rows = h.saturating_sub(1) as usize;
    if visible_rows == 0 {
        return;
    }
    let start = selected
        .saturating_sub(visible_rows.saturating_sub(1))
        .min(rows.len().saturating_sub(visible_rows));
    for (line, index) in (start..rows.len()).take(visible_rows).enumerate() {
        let marker = if focused && index == selected {
            ">"
        } else {
            " "
        };
        let mut style = Style::fg(7);
        if focused && index == selected {
            style = style.reverse().bold();
        }
        render_row(grid, y + 1 + line as u16, marker, &rows[index], style);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_event_log(
    grid: &mut Grid,
    entries: &[EventEntry],
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
) {
    if entries.is_empty() {
        grid.put_clipped(x, y, w, "No events", Style::fg(8));
        return;
    }
    let rows = h as usize;
    let start = selected
        .saturating_sub(rows.saturating_sub(1))
        .min(entries.len().saturating_sub(rows));
    for (line, index) in (start..entries.len()).take(rows).enumerate() {
        let entry = &entries[index];
        let (glyph, style) = level_style(entry.level);
        let marker = if focused && index == selected {
            ">"
        } else {
            " "
        };
        let text = format!("{marker} {} {glyph} {}", entry.timestamp, entry.message);
        let mut row_style = style;
        if focused && index == selected {
            row_style = row_style.reverse().bold();
        }
        grid.put_clipped(x, y + line as u16, w, &text, row_style);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_hierarchy(
    grid: &mut Grid,
    nodes: &[HierarchyNode],
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
) {
    if nodes.is_empty() {
        grid.put_clipped(x, y, w, "Empty tree", Style::fg(8));
        return;
    }
    let ids: BTreeSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    let mut children: BTreeMap<Option<&str>, Vec<&HierarchyNode>> = BTreeMap::new();
    let mut roots = Vec::new();
    for node in nodes {
        let parent = node
            .parent
            .as_deref()
            .filter(|parent| ids.contains(parent) && *parent != node.id);
        match parent {
            Some(parent) => children.entry(Some(parent)).or_default().push(node),
            None => roots.push(node),
        }
    }
    let mut order: Vec<(usize, &HierarchyNode, bool)> = Vec::new();
    let mut visited = BTreeSet::new();
    fn walk<'a>(
        node: &'a HierarchyNode,
        depth: usize,
        children: &BTreeMap<Option<&'a str>, Vec<&'a HierarchyNode>>,
        visited: &mut BTreeSet<&'a str>,
        order: &mut Vec<(usize, &'a HierarchyNode, bool)>,
    ) {
        if order.len() >= 256 || !visited.insert(node.id.as_str()) {
            return;
        }
        let kids = children
            .get(&Some(node.id.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let has_children = !kids.is_empty();
        order.push((depth, node, has_children));
        for kid in kids {
            walk(kid, depth + 1, children, visited, order);
        }
    }
    for root in roots {
        walk(root, 0, &children, &mut visited, &mut order);
    }
    for node in nodes {
        if !visited.contains(node.id.as_str()) {
            walk(node, 0, &children, &mut visited, &mut order);
        }
    }
    let rows = h as usize;
    let start = selected
        .saturating_sub(rows.saturating_sub(1))
        .min(order.len().saturating_sub(rows));
    for (line, index) in (start..order.len()).take(rows).enumerate() {
        let (depth, node, has_children) = order[index];
        let marker = if focused && index == selected {
            ">"
        } else {
            " "
        };
        let branch = if depth == 0 {
            "".to_string()
        } else if has_children {
            format!("{}├─ ", "  ".repeat(depth.saturating_sub(1)))
        } else {
            format!("{}└─ ", "  ".repeat(depth.saturating_sub(1)))
        };
        let text = format!("{marker} {branch}{} [{:.0}]", node.label, node.value);
        let mut style = Style::fg(7);
        if focused && index == selected {
            style = style.reverse().bold();
        }
        grid.put_clipped(x, y + line as u16, w, &text, style);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_approval_form(
    grid: &mut Grid,
    summary: &str,
    scope: &[String],
    approve_action: &str,
    deny_action: &str,
    provenance: &str,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
    activated: Option<&str>,
) {
    let mut line = 0u16;
    let summary_lines = wrap_text(summary, w as usize);
    for text in summary_lines.iter().take(1) {
        if line < h {
            grid.put_clipped(x, y + line, w, text, Style::fg(7));
            line += 1;
        }
    }
    if let Some(item) = scope.get(0)
        && line < h
    {
        grid.put_clipped(x, y + line, w, &format!("• {item}"), Style::fg(8));
        line += 1;
    }
    if let Some(item) = scope.get(1)
        && line < h
    {
        grid.put_clipped(x, y + line, w, &format!("• {item}"), Style::fg(8));
        line += 1;
    }
    if line + 1 < h {
        let approve_selected = focused && selected == 0;
        let deny_selected = focused && selected != 0;
        let approve_style = if approve_selected {
            Style::fg(2).reverse().bold()
        } else {
            Style::fg(2)
        };
        let deny_style = if deny_selected {
            Style::fg(1).reverse().bold()
        } else {
            Style::fg(1)
        };
        let approve_marker = if approve_selected { ">" } else { " " };
        let deny_marker = if deny_selected { ">" } else { " " };
        let label_approve = format!("{approve_marker}[ Approve:{approve_action} ]");
        let label_deny = format!("{deny_marker}[ Deny:{deny_action} ]");
        let next = grid.write(x, y + line, " ", Style::fg(8), x + w);
        let next = grid.write(next, y + line, &label_approve, approve_style, x + w);
        grid.write(
            next.saturating_add(1).min(x + w),
            y + line,
            &label_deny,
            deny_style,
            x + w,
        );
        line += 1;
    }
    if line < h {
        let status = activated
            .map(|action| format!("local: {action} (fixture only; no live action)"))
            .unwrap_or_else(|| format!("pending · {provenance}"));
        grid.put_clipped(x, y + line, w, &status, Style::fg(3).faint());
    }
}

#[allow(clippy::too_many_arguments)]
fn render_command_palette(
    grid: &mut Grid,
    query: &str,
    results: &[canvas_widgets::CommandResult],
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    selected: usize,
    focused: bool,
    activated: Option<&str>,
) {
    grid.put_clipped(x, y, w, &format!("query: {query}"), Style::fg(6));
    let rows = h.saturating_sub(1) as usize;
    for (line, (index, result)) in results.iter().enumerate().take(rows).enumerate() {
        let marker = if focused && index == selected {
            ">"
        } else {
            " "
        };
        let mut style = Style::fg(7);
        if focused && index == selected {
            style = style.reverse().bold();
        }
        let text = format!(
            "{marker} {:<12} {} · {}",
            result.kind, result.label, result.id
        );
        grid.put_clipped(x, y + 1 + line as u16, w, &text, style);
    }
    if let Some(action) = activated {
        grid.put_clipped(x, y + h.saturating_sub(1), w, action, Style::fg(3).faint());
    }
}

#[allow(clippy::too_many_arguments)]
fn render_media(
    grid: &mut Grid,
    artist: &str,
    album: Option<&str>,
    source: Option<&str>,
    media_id: &str,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    kitty_ok: bool,
    fallback_reason: Option<&str>,
) {
    if kitty_ok {
        // Interior stays blank: the Kitty placement owns these cells.
        return;
    }
    let detail = album.unwrap_or(artist);
    let lines = [
        format!("[image: {media_id}] {artist}"),
        format!("{detail}"),
        format!(
            "source: {} · ANSI-only fallback",
            source.unwrap_or("fixture")
        ),
        fallback_reason
            .map(|reason| format!("kitty unavailable: {reason}"))
            .unwrap_or_else(|| "kitty disabled / not requested".into()),
    ];
    for (index, line) in lines.iter().take(h as usize).enumerate() {
        let style = if index == 0 {
            Style::fg(15).bold()
        } else if index == 3 {
            Style::fg(3).faint()
        } else {
            Style::fg(8)
        };
        grid.put_clipped(x, y + index as u16, w, line, style);
    }
}
