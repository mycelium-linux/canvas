use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use ghostty_vt::key::{self, Key as GhosttyKey, Mods};
use ghostty_vt::kitty::graphics::{
    ImageFormat, PlacementIterator, RustPngDecoder, set_png_decoder,
};
use ghostty_vt::mouse::{
    self, Button as GhosttyMouseButton, Encoder as MouseEncoder, Event as MouseEvent,
};
use ghostty_vt::render::{CellIterator, RenderState, RowIterator};
use ghostty_vt::terminal::{Event, Options, ScrollViewport, Terminal as GhosttyTerminal};

/// Cell geometry in pixels reported to libghostty. The renderer's logical cell
/// metrics are `TERMINAL_CELL_WIDTH`/`TERMINAL_LINE_HEIGHT`; libghostty uses
/// integer pixels for Kitty placement and mouse coordinate conversion.
pub(crate) const CELL_PIXEL_WIDTH: u32 = 8;
pub(crate) const CELL_PIXEL_HEIGHT: u32 = 16;

/// Kitty graphics storage budget for a terminal surface. Journals media is
/// bounded to 8 MiB per asset; 32 MiB leaves room for a few placed stills while
/// refusing an unbounded image stream.
const KITTY_IMAGE_STORAGE_LIMIT: u64 = 32 * 1024 * 1024;
const KITTY_APC_MAX_BYTES: usize = 12 * 1024 * 1024;

/// Read a terminal's output forever, handing each chunk to `sink`.
pub fn pump(
    mut reader: Box<dyn std::io::Read + Send>,
    surface_id: String,
    sink: tokio::sync::mpsc::UnboundedSender<(String, Vec<u8>)>,
) {
    std::thread::Builder::new()
        .name(format!("terminal-{surface_id}"))
        .spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => return,
                    Ok(read) => {
                        let bytes = buffer[..read].to_vec();
                        if sink.send((surface_id.clone(), bytes)).is_err() {
                            return;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return,
                }
            }
        })
        .ok();
}

/// A real pseudo-terminal.
pub struct Pty {
    master: std::sync::Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    _child: Box<dyn portable_pty::Child + Send + Sync>,
    writer: std::sync::Mutex<Box<dyn std::io::Write + Send>>,
    size: std::sync::Mutex<(u16, u16)>,
}

impl std::fmt::Debug for Pty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pty").finish_non_exhaustive()
    }
}

impl Pty {
    pub fn spawn(shell: &str, cols: u16, rows: u16) -> Result<std::sync::Arc<Self>, String> {
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};

        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: (CELL_PIXEL_WIDTH as u16).saturating_mul(cols),
                pixel_height: (CELL_PIXEL_HEIGHT as u16).saturating_mul(rows),
            })
            .map_err(|error| format!("open a pty: {error}"))?;
        let mut command = if shell.contains(char::is_whitespace) {
            let mut cmd = CommandBuilder::new("/bin/sh");
            cmd.arg("-c");
            cmd.arg(shell);
            cmd
        } else {
            CommandBuilder::new(shell)
        };
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "canvas");
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("spawn {shell}: {error}"))?;
        drop(pair.slave);
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| format!("pty writer: {error}"))?;
        Ok(std::sync::Arc::new(Self {
            master: std::sync::Mutex::new(pair.master),
            _child: child,
            writer: std::sync::Mutex::new(writer),
            size: std::sync::Mutex::new((cols, rows)),
        }))
    }

    pub fn reader(&self) -> Result<Box<dyn std::io::Read + Send>, String> {
        self.master
            .lock()
            .map_err(|_| "pty lock poisoned".to_string())?
            .try_clone_reader()
            .map_err(|error| format!("pty reader: {error}"))
    }

    pub fn write(&self, bytes: &[u8]) {
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.write_all(bytes);
            let _ = writer.flush();
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let Ok(mut size) = self.size.lock() else {
            return;
        };
        if *size == (cols, rows) {
            return;
        }
        let Ok(master) = self.master.lock() else {
            return;
        };
        let _ = master.resize(portable_pty::PtySize {
            rows,
            cols,
            pixel_width: (CELL_PIXEL_WIDTH as u16).saturating_mul(cols),
            pixel_height: (CELL_PIXEL_HEIGHT as u16).saturating_mul(rows),
        });
        *size = (cols, rows);
    }
}

/// A colour as it arrives from the terminal, before theme fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl From<ghostty_vt::style::RgbColor> for Rgb {
    fn from(value: ghostty_vt::style::RgbColor) -> Self {
        Self {
            r: value.r,
            g: value.g,
            b: value.b,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub faint: bool,
    pub inverse: bool,
    pub wide_tail: bool,
    pub selected: bool,
}

/// One Kitty graphic stored by libghostty, ready to draw with iced's retained
/// image atlas. The handle is created once per published grid, not per frame.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct KittyImage {
    pub id: u32,
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub handle: iced::widget::image::Handle,
}

/// One resolved placement of a Kitty image, in viewport grid coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KittyPlacement {
    pub image_id: u32,
    pub placement_id: u32,
    pub col: i32,
    pub row: i32,
    pub x_offset: u32,
    pub y_offset: u32,
    pub cols: u32,
    pub rows: u32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scroll {
    pub offset: u64,
    pub total: u64,
    pub len: u64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Snapshot {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
    pub cursor: Option<(u16, u16)>,
    pub title: String,
    pub bells: u64,
    pub scroll: Option<Scroll>,
    pub mouse_tracking: bool,
    pub kitty_images: Vec<KittyImage>,
    pub kitty_placements: Vec<KittyPlacement>,
}

impl Snapshot {
    pub fn empty(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            cells: vec![Cell::default(); usize::from(cols) * usize::from(rows)],
            cursor: None,
            title: String::new(),
            bells: 0,
            scroll: None,
            mouse_tracking: false,
            kitty_images: Vec::new(),
            kitty_placements: Vec::new(),
        }
    }

    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        if x >= self.cols || y >= self.rows {
            return None;
        }
        self.cells
            .get(usize::from(y) * usize::from(self.cols) + usize::from(x))
    }

    pub fn row_text(&self, y: u16) -> String {
        let mut out = String::new();
        for x in 0..self.cols {
            match self.cell(x, y) {
                Some(cell) if !cell.text.is_empty() => out.push_str(&cell.text),
                Some(_) => out.push(' '),
                None => break,
            }
        }
        out.trim_end().to_owned()
    }
}

#[derive(Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<ghostty_vt::error::Error> for Error {
    fn from(value: ghostty_vt::error::Error) -> Self {
        Self(value.to_string())
    }
}

/// A key press translated from iced into the plain data libghostty's key
/// encoder consumes on the emulator thread.
#[derive(Debug, Clone)]
pub(crate) struct KeyInput {
    pub key: GhosttyKey,
    pub action: key::Action,
    pub mods: Mods,
    pub text: Option<String>,
}

/// A mouse event translated from iced into the geometry libghostty's mouse
/// encoder consumes. Coordinates are in terminal-surface logical pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MouseInput {
    pub action: MouseAction,
    pub button: Option<MouseButton>,
    pub mods: Mods,
    pub x: f32,
    pub y: f32,
    pub screen_width: u32,
    pub screen_height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MouseAction {
    Press,
    Release,
    Motion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MouseButton {
    Left,
    Right,
    Middle,
    WheelUp,
    WheelDown,
}

struct Session {
    terminal: GhosttyTerminal,
    bells: u64,
    responses: Vec<u8>,
    render: RenderState,
    rows: RowIterator,
    cells: CellIterator,
    key_encoder: key::Encoder,
    mouse_encoder: MouseEncoder,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    fn new(cols: u16, rows: u16, scrollback_lines: usize) -> Result<Self, Error> {
        if cols == 0 || rows == 0 {
            return Err(Error("a terminal needs at least one cell".into()));
        }
        // libghostty's Kitty storage starts disabled and PNG decoding is opt-in
        // per thread. Enable the bounded stream path Journals uses; refuse the
        // file/temp/shared-memory media so terminal output cannot read host
        // files by path.
        let _ = set_png_decoder(Some(Box::new(RustPngDecoder::new())));
        let mut terminal = GhosttyTerminal::new(Options {
            cols,
            rows,
            max_scrollback: scrollback_lines
                .saturating_mul(usize::from(cols))
                .saturating_mul(16),
        })
        .map_err(|e| Error(format!("terminal new: {e}")))?;
        terminal
            .set_kitty_image_storage_limit(KITTY_IMAGE_STORAGE_LIMIT)
            .map_err(|e| Error(format!("kitty limit: {e}")))?;
        // Medium-file/temp/shm media are left at libghostty's compiled
        // defaults; the Journals presentation path only emits stream media.
        // The wrapper's bool setters currently return an error from libghostty,
        // so they are deliberately not called (documented gap).
        terminal
            .set_apc_max_bytes_kitty(Some(KITTY_APC_MAX_BYTES))
            .map_err(|e| Error(format!("apc: {e}")))?;
        terminal
            .resize(cols, rows, CELL_PIXEL_WIDTH, CELL_PIXEL_HEIGHT)
            .map_err(|e| Error(format!("resize: {e}")))?;
        terminal.set_clipboard_write_policy(ghostty_vt::terminal::ClipboardWritePolicy::Deny);
        let mut session = Self {
            terminal,
            bells: 0,
            responses: Vec::new(),
            render: RenderState::new().map_err(|e| Error(format!("render: {e}")))?,
            rows: RowIterator::new().map_err(|e| Error(format!("rows: {e}")))?,
            cells: CellIterator::new().map_err(|e| Error(format!("cells: {e}")))?,
            key_encoder: key::Encoder::new().map_err(|e| Error(format!("keyenc: {e}")))?,
            mouse_encoder: MouseEncoder::new().map_err(|e| Error(format!("mouseenc: {e}")))?,
        };
        session.pump_events();
        Ok(session)
    }

    fn write(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
        self.pump_events();
    }

    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), Error> {
        if cols == 0 || rows == 0 {
            return Err(Error("a terminal needs at least one cell".into()));
        }
        self.terminal
            .resize(cols, rows, CELL_PIXEL_WIDTH, CELL_PIXEL_HEIGHT)?;
        self.pump_events();
        Ok(())
    }

    fn scroll(&mut self, delta: isize) {
        self.terminal.scroll_viewport(ScrollViewport::Delta(delta));
    }

    fn drain_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    fn pump_events(&mut self) {
        for event in self.terminal.events() {
            match event {
                Event::Bell => self.bells = self.bells.saturating_add(1),
                Event::PtyWrite(bytes) => self.responses.extend_from_slice(&bytes),
                _ => {}
            }
        }
    }

    fn encode_key(&mut self, input: &KeyInput) -> Vec<u8> {
        let mut out = Vec::new();
        let Ok(mut event) = key::Event::new() else {
            return out;
        };
        event
            .set_action(input.action)
            .set_key(input.key)
            .set_mods(input.mods);
        if let Some(text) = input.text.as_deref() {
            event.set_utf8(Some(text));
        }
        self.key_encoder.set_options_from_terminal(&self.terminal);
        let _ = self.key_encoder.encode_to_vec(&event, &mut out);
        out
    }

    fn encode_mouse(&mut self, input: &MouseInput) -> Vec<u8> {
        let mut out = Vec::new();
        if !self.terminal.is_mouse_tracking().unwrap_or(false) {
            return out;
        }
        let Ok(mut event) = MouseEvent::new() else {
            return out;
        };
        let action = match input.action {
            MouseAction::Press => mouse::Action::Press,
            MouseAction::Release => mouse::Action::Release,
            MouseAction::Motion => mouse::Action::Motion,
        };
        let button = match input.button {
            Some(MouseButton::Left) => Some(GhosttyMouseButton::Left),
            Some(MouseButton::Right) => Some(GhosttyMouseButton::Right),
            Some(MouseButton::Middle) => Some(GhosttyMouseButton::Middle),
            Some(MouseButton::WheelUp) => Some(GhosttyMouseButton::Four),
            Some(MouseButton::WheelDown) => Some(GhosttyMouseButton::Five),
            None => None,
        };
        event
            .set_action(action)
            .set_button(button)
            .set_mods(input.mods)
            .set_position(mouse::Position {
                x: input.x,
                y: input.y,
            });
        self.mouse_encoder.set_options_from_terminal(&self.terminal);
        self.mouse_encoder.set_size(mouse::EncoderSize {
            screen_width: input.screen_width.max(1),
            screen_height: input.screen_height.max(1),
            cell_width: CELL_PIXEL_WIDTH,
            cell_height: CELL_PIXEL_HEIGHT,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        });
        let _ = self.mouse_encoder.encode_to_vec(&event, &mut out);
        out
    }

    fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let cols = self.terminal.cols().unwrap_or(0);
        let rows = self.terminal.rows().unwrap_or(0);
        let title = self.terminal.title().unwrap_or_default().to_owned();
        let viewport_active = self.terminal.is_viewport_active().unwrap_or(true);
        let cursor =
            (viewport_active && self.terminal.is_cursor_visible().unwrap_or(false)).then(|| {
                (
                    self.terminal.cursor_x().unwrap_or(0),
                    self.terminal.cursor_y().unwrap_or(0),
                )
            });
        let scroll = self.terminal.scrollbar().ok().map(|bar| Scroll {
            offset: bar.offset,
            total: bar.total,
            len: bar.len,
        });
        let mouse_tracking = self.terminal.is_mouse_tracking().unwrap_or(false);

        let mut cells = vec![Cell::default(); usize::from(cols) * usize::from(rows)];
        {
            let snapshot = self.render.update(&self.terminal)?;
            let mut row_iteration = self.rows.update(&snapshot)?;
            let mut y = 0u16;
            while let Some(row) = row_iteration.next() {
                let mut cell_iteration = self.cells.update(row)?;
                let mut x = 0u16;
                while let Some(cell) = cell_iteration.next() {
                    if x < cols && y < rows {
                        cells[usize::from(y) * usize::from(cols) + usize::from(x)] =
                            read_cell(cell)?;
                    }
                    x = x.saturating_add(1);
                }
                y = y.saturating_add(1);
            }
        }

        let (kitty_images, kitty_placements) = read_kitty(&self.terminal)?;
        Ok(Snapshot {
            cols,
            rows,
            cells,
            cursor,
            title,
            bells: self.bells,
            scroll,
            mouse_tracking,
            kitty_images,
            kitty_placements,
        })
    }
}

fn read_kitty(terminal: &GhosttyTerminal) -> Result<(Vec<KittyImage>, Vec<KittyPlacement>), Error> {
    let graphics = terminal.kitty_graphics()?;
    let mut iterator = PlacementIterator::new()?;
    let mut images = BTreeMap::<u32, KittyImage>::new();
    let mut placements = Vec::new();
    let mut iteration = iterator.update(&graphics)?;
    while let Some(placement) = iteration.next() {
        let image_id = placement.image_id()?;
        if placement.is_virtual().unwrap_or(false) {
            continue;
        }
        let Some(image) = graphics.image(image_id) else {
            continue;
        };
        let info = placement.placement_render_info(&image, terminal)?;
        if !info.viewport_visible {
            continue;
        }
        if !images.contains_key(&image_id) {
            let width = image.width()?;
            let height = image.height()?;
            let format = image.format()?;
            let data = image.data()?;
            let rgba = decode_kitty_pixels(format, width, height, data);
            images.insert(
                image_id,
                KittyImage {
                    id: image_id,
                    generation: image.generation()?,
                    width,
                    height,
                    handle: iced::widget::image::Handle::from_rgba(width, height, rgba),
                },
            );
        }
        placements.push(KittyPlacement {
            image_id,
            placement_id: placement.placement_id()?,
            col: info.viewport_col,
            row: info.viewport_row,
            x_offset: placement.x_offset()?,
            y_offset: placement.y_offset()?,
            cols: info.grid_cols,
            rows: info.grid_rows,
            pixel_width: info.pixel_width,
            pixel_height: info.pixel_height,
            source_x: info.source_x,
            source_y: info.source_y,
            source_width: info.source_width,
            source_height: info.source_height,
            z: placement.z()?,
        });
    }
    placements.sort_by_key(|placement| placement.z);
    Ok((images.into_values().collect(), placements))
}

fn decode_kitty_pixels(format: ImageFormat, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let pixels = width as usize * height as usize;
    let mut out = vec![0u8; pixels.saturating_mul(4)];
    // libghostty's PNG decoder returns RGBA8; direct RGB/RGBA/Gray transfers
    // arrive in their declared format. Unknown future formats stay transparent
    // instead of drawing garbage.
    match format {
        ImageFormat::Rgba | ImageFormat::Png => {
            let expected = out.len();
            if data.len() >= expected {
                out.copy_from_slice(&data[..expected]);
            } else if data.len() == pixels * 3 {
                expand_rgb(data, &mut out);
            }
        }
        ImageFormat::Rgb => expand_rgb(data, &mut out),
        ImageFormat::Gray => {
            for (index, value) in data.iter().take(pixels).enumerate() {
                let at = index * 4;
                out[at] = *value;
                out[at + 1] = *value;
                out[at + 2] = *value;
                out[at + 3] = 255;
            }
        }
        ImageFormat::GrayAlpha => {
            for (index, pair) in data.chunks_exact(2).take(pixels).enumerate() {
                let at = index * 4;
                out[at] = pair[0];
                out[at + 1] = pair[0];
                out[at + 2] = pair[0];
                out[at + 3] = pair[1];
            }
        }
        _ => {}
    }
    out
}

fn expand_rgb(data: &[u8], out: &mut [u8]) {
    for (index, rgb) in data.chunks_exact(3).take(out.len() / 4).enumerate() {
        let at = index * 4;
        out[at] = rgb[0];
        out[at + 1] = rgb[1];
        out[at + 2] = rgb[2];
        out[at + 3] = 255;
    }
}

fn read_cell(cell: &ghostty_vt::render::CellIteration<'_>) -> Result<Cell, Error> {
    let mut text = String::new();
    cell.graphemes_utf8(&mut text)?;
    let style = cell.style()?;
    Ok(Cell {
        text,
        fg: cell.fg_color()?.map(Rgb::from),
        bg: cell.bg_color()?.map(Rgb::from),
        bold: style.bold,
        italic: style.italic,
        underline: style.underline != ghostty_vt::style::Underline::None,
        faint: style.faint,
        inverse: style.inverse,
        wide_tail: cell.raw_cell()?.wide()? == ghostty_vt::screen::CellWide::SpacerTail,
        selected: cell.is_selected()?,
    })
}

enum EngineCommand {
    Write(Vec<u8>),
    Resize(u16, u16),
    Scroll(isize),
    DrainResponses(Sender<Vec<u8>>),
    EncodeKey(KeyInput, Sender<Vec<u8>>),
    EncodeMouse(MouseInput, Sender<Vec<u8>>),
    Shutdown,
}

/// The host's end of a terminal. The emulator stays on its own thread because
/// libghostty handles are `!Send`; snapshots are published as `Arc`s so a frame
/// that has not changed costs a refcount increment.
#[derive(Clone)]
pub struct Host {
    commands: Sender<EngineCommand>,
    latest: Arc<Mutex<Arc<Snapshot>>>,
    generation: Arc<AtomicU64>,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

impl Host {
    pub fn spawn(cols: u16, rows: u16, scrollback: usize) -> Result<Self, Error> {
        let latest = Arc::new(Mutex::new(Arc::new(Snapshot::empty(cols, rows))));
        let generation = Arc::new(AtomicU64::new(0));
        let shared = Arc::clone(&latest);
        let published = Arc::clone(&generation);
        let (commands, receiver) = channel();
        let (ready, started) = channel();
        std::thread::Builder::new()
            .name("canvas-terminal".into())
            .spawn(move || {
                let mut session = match Session::new(cols, rows, scrollback) {
                    Ok(session) => session,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    }
                };
                if let Ok(snapshot) = session.snapshot()
                    && let Ok(mut guard) = shared.lock()
                {
                    *guard = Arc::new(snapshot);
                    published.fetch_add(1, Ordering::Release);
                }
                let _ = ready.send(Ok(()));
                while let Ok(command) = receiver.recv() {
                    match command {
                        EngineCommand::Write(bytes) => session.write(&bytes),
                        EngineCommand::Resize(cols, rows) => {
                            if session.resize(cols, rows).is_err() {
                                continue;
                            }
                        }
                        EngineCommand::Scroll(delta) => session.scroll(delta),
                        EngineCommand::DrainResponses(reply) => {
                            let _ = reply.send(session.drain_responses());
                            continue;
                        }
                        EngineCommand::EncodeKey(input, reply) => {
                            let _ = reply.send(session.encode_key(&input));
                            continue;
                        }
                        EngineCommand::EncodeMouse(input, reply) => {
                            let _ = reply.send(session.encode_mouse(&input));
                            continue;
                        }
                        EngineCommand::Shutdown => return,
                    }
                    if let Ok(snapshot) = session.snapshot()
                        && let Ok(mut guard) = shared.lock()
                    {
                        *guard = Arc::new(snapshot);
                        published.fetch_add(1, Ordering::Release);
                    }
                }
            })
            .map_err(|error| Error(error.to_string()))?;

        match started.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(Error(error)),
            Err(error) => return Err(Error(error.to_string())),
        }

        Ok(Self {
            commands,
            latest,
            generation,
        })
    }

    pub fn write(&self, bytes: &[u8]) {
        let _ = self.commands.send(EngineCommand::Write(bytes.to_vec()));
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.commands.send(EngineCommand::Resize(cols, rows));
    }

    pub fn scroll(&self, delta: isize) {
        let _ = self.commands.send(EngineCommand::Scroll(delta));
    }

    pub fn drain_responses(&self) -> Vec<u8> {
        let (sender, receiver) = channel();
        if self
            .commands
            .send(EngineCommand::DrainResponses(sender))
            .is_err()
        {
            return Vec::new();
        }
        receiver.recv().unwrap_or_default()
    }

    pub fn encode_key(&self, event: &iced::keyboard::Event) -> Vec<u8> {
        let Some(input) = key_input(event) else {
            return Vec::new();
        };
        let (sender, receiver) = channel();
        if self
            .commands
            .send(EngineCommand::EncodeKey(input, sender))
            .is_err()
        {
            return Vec::new();
        }
        receiver.recv().unwrap_or_default()
    }

    pub fn encode_mouse(&self, input: &MouseInput) -> Vec<u8> {
        let (sender, receiver) = channel();
        if self
            .commands
            .send(EngineCommand::EncodeMouse(*input, sender))
            .is_err()
        {
            return Vec::new();
        }
        receiver.recv().unwrap_or_default()
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.latest
            .lock()
            .map(|guard| Arc::clone(&guard))
            .unwrap_or_else(|poison| Arc::clone(&poison.into_inner()))
    }

    #[allow(dead_code)]
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    pub fn shutdown(&self) {
        let _ = self.commands.send(EngineCommand::Shutdown);
    }
}

/// Translate an iced key event into libghostty's key input model. Supports
/// named navigation keys, printable text, modifiers and Kitty keyboard
/// protocol negotiation via the emulator-thread encoder.
pub(crate) fn key_input(event: &iced::keyboard::Event) -> Option<KeyInput> {
    use iced::keyboard::{Event, Key, key::Named};
    let (action, key, text, modifiers) = match event {
        Event::KeyPressed {
            key,
            modifiers,
            text,
            ..
        } => (key::Action::Press, key, text.clone(), modifiers),
        Event::KeyReleased { key, modifiers, .. } => (key::Action::Release, key, None, modifiers),
        _ => return None,
    };
    let mods = {
        let mut mods = Mods::empty();
        if modifiers.shift() {
            mods |= Mods::SHIFT;
        }
        if modifiers.alt() {
            mods |= Mods::ALT;
        }
        if modifiers.control() {
            mods |= Mods::CTRL;
        }
        if modifiers.logo() {
            mods |= Mods::SUPER;
        }
        mods
    };
    let ghostty_key = match key {
        Key::Named(Named::Enter) => GhosttyKey::Enter,
        Key::Named(Named::Backspace) => GhosttyKey::Backspace,
        Key::Named(Named::Tab) => GhosttyKey::Tab,
        Key::Named(Named::Escape) => GhosttyKey::Escape,
        Key::Named(Named::Delete) => GhosttyKey::Delete,
        Key::Named(Named::Insert) => GhosttyKey::Insert,
        Key::Named(Named::Home) => GhosttyKey::Home,
        Key::Named(Named::End) => GhosttyKey::End,
        Key::Named(Named::PageUp) => GhosttyKey::PageUp,
        Key::Named(Named::PageDown) => GhosttyKey::PageDown,
        Key::Named(Named::ArrowUp) => GhosttyKey::ArrowUp,
        Key::Named(Named::ArrowDown) => GhosttyKey::ArrowDown,
        Key::Named(Named::ArrowLeft) => GhosttyKey::ArrowLeft,
        Key::Named(Named::ArrowRight) => GhosttyKey::ArrowRight,
        Key::Named(Named::Space) => GhosttyKey::Space,
        Key::Named(Named::F1) => GhosttyKey::F1,
        Key::Named(Named::F2) => GhosttyKey::F2,
        Key::Named(Named::F3) => GhosttyKey::F3,
        Key::Named(Named::F4) => GhosttyKey::F4,
        Key::Named(Named::F5) => GhosttyKey::F5,
        Key::Named(Named::F6) => GhosttyKey::F6,
        Key::Named(Named::F7) => GhosttyKey::F7,
        Key::Named(Named::F8) => GhosttyKey::F8,
        Key::Named(Named::F9) => GhosttyKey::F9,
        Key::Named(Named::F10) => GhosttyKey::F10,
        Key::Named(Named::F11) => GhosttyKey::F11,
        Key::Named(Named::F12) => GhosttyKey::F12,
        Key::Character(value) => character_key(value.chars().next()?),
        _ => GhosttyKey::Unidentified,
    };
    Some(KeyInput {
        key: ghostty_key,
        action,
        mods,
        text: text.as_ref().map(|value| value.to_string()),
    })
}

fn character_key(character: char) -> GhosttyKey {
    match character.to_ascii_lowercase() {
        'a' => GhosttyKey::A,
        'b' => GhosttyKey::B,
        'c' => GhosttyKey::C,
        'd' => GhosttyKey::D,
        'e' => GhosttyKey::E,
        'f' => GhosttyKey::F,
        'g' => GhosttyKey::G,
        'h' => GhosttyKey::H,
        'i' => GhosttyKey::I,
        'j' => GhosttyKey::J,
        'k' => GhosttyKey::K,
        'l' => GhosttyKey::L,
        'm' => GhosttyKey::M,
        'n' => GhosttyKey::N,
        'o' => GhosttyKey::O,
        'p' => GhosttyKey::P,
        'q' => GhosttyKey::Q,
        'r' => GhosttyKey::R,
        's' => GhosttyKey::S,
        't' => GhosttyKey::T,
        'u' => GhosttyKey::U,
        'v' => GhosttyKey::V,
        'w' => GhosttyKey::W,
        'x' => GhosttyKey::X,
        'y' => GhosttyKey::Y,
        'z' => GhosttyKey::Z,
        '0' => GhosttyKey::Digit0,
        '1' => GhosttyKey::Digit1,
        '2' => GhosttyKey::Digit2,
        '3' => GhosttyKey::Digit3,
        '4' => GhosttyKey::Digit4,
        '5' => GhosttyKey::Digit5,
        '6' => GhosttyKey::Digit6,
        '7' => GhosttyKey::Digit7,
        '8' => GhosttyKey::Digit8,
        '9' => GhosttyKey::Digit9,
        ' ' => GhosttyKey::Space,
        '-' => GhosttyKey::Minus,
        '=' => GhosttyKey::Equal,
        '[' => GhosttyKey::BracketLeft,
        ']' => GhosttyKey::BracketRight,
        '\\' => GhosttyKey::Backslash,
        ';' => GhosttyKey::Semicolon,
        '\'' => GhosttyKey::Quote,
        ',' => GhosttyKey::Comma,
        '.' => GhosttyKey::Period,
        '/' => GhosttyKey::Slash,
        '`' => GhosttyKey::Backquote,
        _ => GhosttyKey::Unidentified,
    }
}

pub(crate) fn mouse_mods(modifiers: iced::keyboard::Modifiers) -> Mods {
    let mut mods = Mods::empty();
    if modifiers.shift() {
        mods |= Mods::SHIFT;
    }
    if modifiers.alt() {
        mods |= Mods::ALT;
    }
    if modifiers.control() {
        mods |= Mods::CTRL;
    }
    if modifiers.logo() {
        mods |= Mods::SUPER;
    }
    mods
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(host: &Host, needle: &str) -> Arc<Snapshot> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let snapshot = host.snapshot();
            if (0..snapshot.rows).any(|y| snapshot.row_text(y).contains(needle)) {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {needle:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn cell_state_reflows_and_decodes_colours() {
        let mut session = Session::new(10, 3, 100).unwrap();
        session.write(b"\x1b[1;4;38;2;1;2;3mhello\x1b[0m");
        let snapshot = session.snapshot().unwrap();
        let cell = snapshot.cell(0, 0).unwrap();
        assert_eq!(cell.text, "h");
        assert!(cell.bold && cell.underline);
        assert_eq!(cell.fg, Some(Rgb { r: 1, g: 2, b: 3 }));
        session.resize(5, 4).unwrap();
        assert_eq!(session.snapshot().unwrap().cols, 5);
    }

    #[test]
    fn key_and_mouse_encoders_follow_terminal_state() {
        let mut session = Session::new(40, 8, 100).unwrap();
        let key = KeyInput {
            key: GhosttyKey::C,
            action: key::Action::Press,
            mods: Mods::CTRL,
            text: None,
        };
        let bytes = session.encode_key(&key);
        assert_eq!(bytes, vec![0x03], "Ctrl-C must encode as ETX");
        let enter = KeyInput {
            key: GhosttyKey::Enter,
            action: key::Action::Press,
            mods: Mods::empty(),
            text: None,
        };
        assert_eq!(session.encode_key(&enter), b"\r");
        // Enable SGR mouse tracking and ensure the encoder emits a report.
        session.write(b"\x1b[?1000h\x1b[?1006h");
        let mouse = MouseInput {
            action: MouseAction::Press,
            button: Some(MouseButton::Left),
            mods: Mods::empty(),
            x: 16.0,
            y: 16.0,
            screen_width: 320,
            screen_height: 128,
        };
        let report = session.encode_mouse(&mouse);
        assert!(
            String::from_utf8_lossy(&report).starts_with("\x1b[<0;"),
            "expected SGR mouse report, got {:?}",
            String::from_utf8_lossy(&report)
        );
    }

    #[test]
    fn journals_kitty_stream_is_parsed_into_pixels_and_placement() {
        let sequence = include_bytes!("../tests/fixtures/journals-kitty-presentation.ansi");
        let mut session = Session::new(60, 24, 100).unwrap();
        session.write(sequence);
        let snapshot = session.snapshot().unwrap();
        assert_eq!(snapshot.kitty_images.len(), 1, "one Kitty image expected");
        let image = &snapshot.kitty_images[0];
        assert_eq!((image.width, image.height), (160, 80));
        assert_eq!(snapshot.kitty_placements.len(), 1);
        let placement = snapshot.kitty_placements[0];
        assert_eq!(placement.image_id, image.id);
        assert!(placement.cols > 0 && placement.rows > 0);
        // The fixture is a known RGBA/PNG header produced by kitten icat.
        match &image.handle {
            iced::widget::image::Handle::Rgba { pixels, .. } => {
                assert_eq!(pixels.len(), 160 * 80 * 4);
                assert!(pixels[3] > 0);
            }
            other => panic!("expected RGBA handle, got {other:?}"),
        }
    }

    #[test]
    fn host_streams_output_across_threads() {
        let host = Host::spawn(30, 4, 100).expect("host");
        host.write(b"hello from the thread\r\n");
        let snapshot = wait_for(&host, "hello from the thread");
        assert_eq!(snapshot.row_text(0), "hello from the thread");
        assert!(host.generation() > 0);
    }
    #[test]
    fn real_pty_accepts_interactive_input_and_resize() {
        let pty = Pty::spawn("/bin/sh", 40, 8).expect("spawn pty shell");
        let mut reader = pty.reader().expect("pty reader");
        let host = Host::spawn(40, 8, 200).expect("terminal host");
        let writer_host = host.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => writer_host.write(&buffer[..n]),
                }
            }
        });
        pty.write(b"printf 'BBS_PTY_READY\\n'\n");
        wait_for(&host, "BBS_PTY_READY");
        pty.resize(60, 12);
        host.resize(60, 12);
        pty.write(b"stty size\n");
        let snapshot = wait_for(&host, "12 60");
        assert_eq!(snapshot.cols, 60);
        assert_eq!(snapshot.rows, 12);
        pty.write(b"printf 'BBS_PTY_INPUT_OK\\n'\n");
        wait_for(&host, "BBS_PTY_INPUT_OK");
    }
}
