//! Private offscreen qualification harness for Canvas.
//!
//! Runs the real `App`, real `view`, real Lua shell scenes and real control
//! socket with a `wgpu` headless renderer. No AppKit window is opened, no live
//! socket/state/cache is touched, and no display server or focus is required.
//! The caller supplies `CANVAS_CONFIG_DIR`, `CANVAS_WORKSPACE_STORE_PATH`,
//! `CANVAS_VIRTUAL_DISPLAYS` and `CANVAS_HEADLESS=1` in the child environment.

use super::*;
use iced::advanced::renderer::Headless;
use iced_runtime::user_interface::{Cache as UiCache, UserInterface};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Deserialize)]
struct Scenario {
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Debug, Deserialize, Clone)]
struct Step {
    label: String,
    #[serde(default)]
    cmd: Option<String>,
    /// How long to keep capturing frames after the command returns.
    #[serde(default = "default_capture_ms")]
    capture_ms: u64,
    #[serde(default = "default_interval_ms")]
    interval_ms: u64,
    /// Time the driver waits after the command before starting the next step.
    #[serde(default = "default_hold_ms")]
    hold_ms: u64,
    /// Time to let asynchronous producers (PTY, decoders) settle before the
    /// driver releases the capture for this step.
    #[serde(default)]
    settle_ms: u64,
    /// Save a desk-wide stitched image for the first frame of this step.
    #[serde(default)]
    stitch: bool,
}

fn default_capture_ms() -> u64 {
    400
}
fn default_interval_ms() -> u64 {
    40
}
fn default_hold_ms() -> u64 {
    600
}

enum DriverMsg {
    StepStart { label: String, capture_ms: u64, interval_ms: u64 },
    CommandDone { label: String, cmd: Option<String>, ok: bool, output: String, capture_ms: u64, interval_ms: u64, stitch: bool },
    Done,
}

#[derive(Debug, Serialize, Clone)]
struct FrameTrace {
    seq: u64,
    label: String,
    phase: String,
    t_ms: u64,
    project_id: String,
    document_id: String,
    document_revision: u64,
    runtime_revision: u64,
    transition_active: bool,
    transition_factor_start: Option<f32>,
    transition_factor_end: Option<f32>,
    window_count: usize,
    aggregate_wall_ms: f64,
    aggregate_render_ms: f64,
    frames: Vec<DisplayFrameTrace>,
    rss_bytes: u64,
    cpu_user_ms: f64,
    cpu_system_ms: f64,
}

#[derive(Debug, Serialize, Clone)]
struct DisplayFrameTrace {
    display_id: String,
    display_name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    png: String,
    sha256: String,
    png_bytes: u64,
    ui_draw_ms: f64,
    offscreen_capture_ms: f64,
    render_ms: f64,
    bg_sentinel_fraction: f64,
    mean_rgb: [u8; 3],
    black_fraction: f64,
    unique_sample_colors: usize,
    duplicate_of_previous: bool,
}

#[derive(Debug, Serialize, Clone)]
struct StepResult {
    label: String,
    cmd: Option<String>,
    ok: bool,
    output: String,
}

fn sanitize_label(label: &str) -> String {
    label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn rss_bytes() -> u64 {
    let pid = sysinfo::Pid::from_u32(std::process::id());
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_memory(),
    );
    system
        .process(pid)
        .map(|process| process.memory())
        .unwrap_or(0)
}

fn cpu_times_ms() -> (f64, f64) {
    #[cfg(unix)]
    {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        let ok = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) == 0 };
        if ok {
            let usage = unsafe { usage.assume_init() };
            let to_ms = |time: libc::timeval| {
                time.tv_sec as f64 * 1000.0 + time.tv_usec as f64 / 1000.0
            };
            return (to_ms(usage.ru_utime), to_ms(usage.ru_stime));
        }
    }
    (0.0, 0.0)
}

fn analyze_pixels(bytes: &[u8], sentinel: [u8; 3]) -> (f64, [u8; 3], f64, usize) {
    let pixels = bytes.len() / 4;
    if pixels == 0 {
        return (0.0, [0, 0, 0], 1.0, 0);
    }
    let mut sums = [0u64; 3];
    let mut sentinel_count = 0u64;
    let mut black_count = 0u64;
    let mut samples = std::collections::BTreeSet::new();
    let stride = (pixels / 4096).max(1);
    let mut sampled = 0usize;
    for index in (0..pixels).step_by(stride) {
        let o = index * 4;
        let r = bytes[o];
        let g = bytes[o + 1];
        let b = bytes[o + 2];
        sums[0] += u64::from(r);
        sums[1] += u64::from(g);
        sums[2] += u64::from(b);
        let close = |a: u8, b: u8| a.abs_diff(b) <= 6;
        if close(r, sentinel[0]) && close(g, sentinel[1]) && close(b, sentinel[2]) {
            sentinel_count += 1;
        }
        if r < 3 && g < 3 && b < 3 {
            black_count += 1;
        }
        samples.insert((r / 16, g / 16, b / 16));
        sampled += 1;
    }
    let n = sampled.max(1) as u64;
    let mean = [
        (sums[0] / n) as u8,
        (sums[1] / n) as u8,
        (sums[2] / n) as u8,
    ];
    (
        sentinel_count as f64 / n as f64,
        mean,
        black_count as f64 / n as f64,
        samples.len(),
    )
}

fn write_png(path: &Path, bytes: &[u8], width: u32, height: u32) -> Result<(), String> {
    let image = image::RgbaImage::from_raw(width, height, bytes.to_vec())
        .ok_or_else(|| "RGBA frame size mismatch".to_string())?;
    let mut file = std::fs::File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    image
        .write_to(&mut file, image::ImageFormat::Png)
        .map_err(|e| format!("encode {}: {e}", path.display()))?;
    Ok(())
}

fn stitch(
    desk_origin: (i32, i32),
    desk_size: (u32, u32),
    frames: &[(i32, i32, u32, u32, Vec<u8>)],
) -> Vec<u8> {
    let mut out = vec![0u8; (desk_size.0 as usize) * (desk_size.1 as usize) * 4];
    for i in 3..out.len() {
        if i % 4 == 3 {
            out[i] = 255;
        }
    }
    for (x, y, width, height, bytes) in frames {
        let ox = (*x - desk_origin.0).max(0) as u32;
        let oy = (*y - desk_origin.1).max(0) as u32;
        for row in 0..*height {
            let dst_y = oy + row;
            if dst_y >= desk_size.1 {
                break;
            }
            let src_start = (row * *width * 4) as usize;
            let dst_start = ((dst_y * desk_size.0 + ox) * 4) as usize;
            let copy_w = (*width).min(desk_size.0.saturating_sub(ox));
            if copy_w == 0 {
                continue;
            }
            out[dst_start..dst_start + (copy_w * 4) as usize]
                .copy_from_slice(&bytes[src_start..src_start + (copy_w * 4) as usize]);
        }
    }
    out
}

struct RenderSample {
    bytes: Vec<u8>,
    ui_draw_ms: f64,
    offscreen_capture_ms: f64,
    render_ms: f64,
}

fn render_one(
    app: &App,
    renderer: &mut iced::Renderer,
    cache: &mut UiCache,
    window: iced::window::Id,
    frame: Rect,
    sentinel: Color,
) -> Result<RenderSample, String> {
    let size = Size::new(frame.width as f32, frame.height as f32);
    let started = Instant::now();
    let element = app.view(window);
    let theme = app.theme();
    let mut ui = UserInterface::build(element, size, std::mem::replace(cache, UiCache::new()), renderer);
    ui.draw(
        renderer,
        &theme,
        &iced::advanced::renderer::Style::default(),
        iced::mouse::Cursor::Unavailable,
    );
    *cache = ui.into_cache();
    let ui_draw_ms = started.elapsed().as_secs_f64() * 1000.0;
    let capture_started = Instant::now();
    // Fully-qualified: with tiny-skia unified in by other workspace members
    // iced::Renderer is the fallback renderer (trait method only), while a
    // wgpu-only build resolves the inherent viewport method instead.
    let bytes = <iced::Renderer as Headless>::screenshot(
        renderer,
        Size::new(frame.width, frame.height),
        1.0,
        sentinel,
    );
    let offscreen_capture_ms = capture_started.elapsed().as_secs_f64() * 1000.0;
    let render_ms = started.elapsed().as_secs_f64() * 1000.0;
    if bytes.len() != (frame.width as usize) * (frame.height as usize) * 4 {
        return Err(format!(
            "screenshot returned {} bytes for {}x{}",
            bytes.len(),
            frame.width,
            frame.height
        ));
    }
    Ok(RenderSample {
        bytes,
        ui_draw_ms,
        offscreen_capture_ms,
        render_ms,
    })
}

fn run_driver(
    steps: Vec<Step>,
    sender: mpsc::Sender<DriverMsg>,
    ack: mpsc::Receiver<()>,
    socket: PathBuf,
    canvasctl: PathBuf,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !socket.exists() {
        if Instant::now() >= deadline {
            let _ = sender.send(DriverMsg::Done);
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for step in steps {
        let _ = sender.send(DriverMsg::StepStart {
            label: step.label.clone(),
            capture_ms: step.capture_ms,
            interval_ms: step.interval_ms,
        });
        if step.settle_ms > 0 {
            std::thread::sleep(Duration::from_millis(step.settle_ms));
        }
        let (ok, output) = if let Some(command) = &step.cmd {
            let child = std::process::Command::new(&canvasctl)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();
            match child {
                Ok(mut child) => {
                    use std::io::Write;
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(command.as_bytes());
                        let _ = stdin.write_all(b"\n");
                    }
                    match child.wait_with_output() {
                        Ok(output) => (
                            output.status.success(),
                            format!(
                                "{}{}",
                                String::from_utf8_lossy(&output.stdout),
                                String::from_utf8_lossy(&output.stderr)
                            )
                            .trim()
                            .to_string(),
                        ),
                        Err(error) => (false, format!("canvasctl wait failed: {error}")),
                    }
                }
                Err(error) => (false, format!("canvasctl spawn failed: {error}")),
            }
        } else {
            (true, String::new())
        };
        let _ = sender.send(DriverMsg::CommandDone {
            label: step.label.clone(),
            cmd: step.cmd.clone(),
            ok,
            output,
            capture_ms: step.capture_ms,
            interval_ms: step.interval_ms,
            stitch: step.stitch,
        });
        let _ = ack.recv_timeout(Duration::from_secs(10));
        let _ = step.hold_ms;
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = sender.send(DriverMsg::Done);
}

fn percentile(sorted: &[f64], percent: usize) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    // Nearest-rank percentile: ceil(percent / 100 * n) - 1, clamped.
    let rank = ((percent * sorted.len()).div_ceil(100)).max(1).min(sorted.len());
    sorted.get(rank - 1).copied()
}

fn summarize(values: &[f64]) -> serde_json::Value {
    if values.is_empty() {
        return serde_json::json!({
            "count": 0, "mean": null, "p50": null, "p95": null, "p99": null, "min": null, "max": null,
            "unit": "milliseconds"
        });
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    serde_json::json!({
        "count": sorted.len(),
        "mean": mean,
        "p50": percentile(&sorted, 50),
        "p95": percentile(&sorted, 95),
        "p99": percentile(&sorted, 99),
        "min": sorted.first().copied(),
        "max": sorted.last().copied(),
        "unit": "milliseconds",
    })
}

fn duplicate_classification(trace: &[FrameTrace]) -> (usize, usize, usize, Vec<serde_json::Value>) {
    let mut expected_transition = 0usize;
    let mut expected_steady = 0usize;
    let mut stalls = 0usize;
    let mut samples = Vec::new();
    for pair in trace.windows(2) {
        let previous = &pair[0];
        let current = &pair[1];
        let state_changed = previous.project_id != current.project_id
            || previous.document_id != current.document_id
            || previous.document_revision != current.document_revision
            || previous.runtime_revision != current.runtime_revision;
        for (index, frame) in current.frames.iter().enumerate() {
            if !frame.duplicate_of_previous {
                continue;
            }
            let same_window_previous = previous
                .frames
                .get(index)
                .is_some_and(|prior| prior.sha256 == frame.sha256);
            if !same_window_previous {
                continue;
            }
            let class = if current.phase == "transition"
                && previous.phase == "transition"
                && !state_changed
            {
                expected_transition += 1;
                "expected_transition_quantization_or_no_visual_delta"
            } else if current.phase == "steady"
                && previous.phase == "steady"
                && !state_changed
            {
                expected_steady += 1;
                "expected_steady_repeat"
            } else {
                stalls += 1;
                "stall_or_stale_frame_after_state_change"
            };
            if samples.len() < 32 {
                samples.push(serde_json::json!({
                    "seq": current.seq,
                    "label": current.label,
                    "display_index": index + 1,
                    "class": class,
                    "state_changed": state_changed,
                    "previous_seq": previous.seq,
                    "previous_label": previous.label,
                }));
            }
        }
    }
    (expected_transition, expected_steady, stalls, samples)
}

fn preload_headless_live_images(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let media_viewport = app.media_viewport();
    let media_scale = app.scale_factor;
    for (surface_id, surface) in app.decoded.iter_mut() {
        let ContentSource::LiveImage { path, .. } = &surface.source else {
            continue;
        };
        let already_loaded = matches!(
            &surface.handle,
            iced::widget::image::Handle::Rgba { width, height, .. } if *width > 1 || *height > 1
        );
        if already_loaded || !path.is_file() {
            continue;
        }
        let source = format!("live:{surface_id}");
        let (handle, _media_type, source_px, plan) =
            prepare_raster(path, source, media_viewport, media_scale)
                .map_err(|failure| failure.message)?;
        surface.handle = handle;
        surface.source_pixels = source_px;
        surface.upload_pixels = [plan.target_px.width, plan.target_px.height];
        surface.media_plan = plan;
        eprintln!("Canvas headless preloaded live image {surface_id} {source_px:?}");
    }
    Ok(())
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let mut scenario_path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut canvasctl_path: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scenario" => scenario_path = args.next().map(PathBuf::from),
            "--out" => out_dir = args.next().map(PathBuf::from),
            "--canvasctl" => canvasctl_path = args.next().map(PathBuf::from),
            other => return Err(format!("unknown --headless-qualify argument: {other}").into()),
        }
    }
    let scenario_path = scenario_path.ok_or("--scenario is required")?;
    let out_dir = out_dir.ok_or("--out is required")?;
    let canvasctl_path = canvasctl_path.unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|parent| parent.join("canvasctl")))
            .unwrap_or_else(|| PathBuf::from("canvasctl"))
    });
    let scenario: Scenario = serde_json::from_slice(&std::fs::read(&scenario_path)?)?;
    std::fs::create_dir_all(&out_dir)?;

    // Isolation gate: refuse to run unless the caller supplied a private
    // runtime root, store, topology and headless flag.
    let config_dir = std::env::var_os("CANVAS_CONFIG_DIR")
        .map(PathBuf::from)
        .ok_or("CANVAS_CONFIG_DIR is required for headless qualification")?;
    let store_path = std::env::var_os("CANVAS_WORKSPACE_STORE_PATH")
        .map(PathBuf::from)
        .ok_or("CANVAS_WORKSPACE_STORE_PATH is required for headless qualification")?;
    let topology_raw = std::env::var("CANVAS_VIRTUAL_DISPLAYS")
        .map_err(|_| "CANVAS_VIRTUAL_DISPLAYS is required for headless qualification")?;
    if std::env::var_os("CANVAS_HEADLESS").is_none() {
        return Err("CANVAS_HEADLESS=1 is required for headless qualification".into());
    }
    let displays = platform::parse_virtual_displays(&topology_raw)?;
    let socket = ::canvas::control::socket_path()?;
    if !socket.starts_with(&config_dir) {
        return Err(format!(
            "control socket {} escaped private root {}",
            socket.display(),
            config_dir.display()
        )
        .into());
    }

    let initial_frame = displays
        .iter()
        .fold(None::<(i32, i32, i32, i32)>, |acc, display| {
            let x0 = display.frame.x;
            let y0 = display.frame.y;
            let x1 = x0 + display.frame.width as i32;
            let y1 = y0 + display.frame.height as i32;
            Some(match acc {
                None => (x0, y0, x1, y1),
                Some((ax, ay, ax1, ay1)) => (ax.min(x0), ay.min(y0), ax1.max(x1), ay1.max(y1)),
            })
        })
        .map(|(x0, y0, x1, y1)| Rect {
            x: x0,
            y: y0,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        })
        .unwrap_or(Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        });

    match ::canvas::runtime_config::load_appearance() {
        Ok(appearance) => {
            eprintln!(
                "Canvas headless appearance: scale {:.2}, transition {}ms, background {} fps, idle {} ms",
                appearance.density.scale,
                appearance.motion.transition_ms,
                appearance.motion.background_max_fps,
                appearance.motion.idle_tick_ms,
            );
        }
        Err(error) => return Err(format!("appearance.json rejected: {error}").into()),
    }
    let (receiver, socket_guard, _wake) = start_server()?;
    let mut app = App::new(receiver, socket_guard, initial_frame, store_path, false, false)?;
    if let Ok(path) = std::env::var("CANVAS_QUALIFY_PRELOAD_UNDERGROWTH") {
        let path = PathBuf::from(path);
        let (handle, media_type, source_px) = decode_image(&path).map_err(|failure| failure.message)?;
        let sha256 = super::hash_file(&path).map_err(|failure| failure.message)?;
        let byte_length = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        app.background_assets.insert(sha256.clone(), handle);
        app.background_sizes.insert(sha256.clone(), source_px);
        let _ = (media_type, byte_length);
        eprintln!("Canvas headless preloaded background image {sha256} {source_px:?}");
    }
    preload_headless_live_images(&mut app)?;
    // The normal iced daemon feeds terminal chunks through a subscription.
    // The headless harness drives App::update itself, so take the same receiver
    // and drain it in the capture loop.
    let mut terminal_chunks = TERMINAL_CHUNKS.lock().ok().and_then(|mut slot| slot.take());
    if app.displays != displays {
        return Err(format!(
            "App display inventory drifted from virtual topology: {} vs {}",
            app.displays.len(),
            displays.len()
        )
        .into());
    }
    if app.selected_display_ids.len() != displays.len() {
        return Err(format!(
            "expected {} selected displays, got {} — fixture must select all displays",
            displays.len(),
            app.selected_display_ids.len()
        )
        .into());
    }

    // Insert deterministic window viewports without opening AppKit windows.
    let mut window_specs = Vec::new();
    for display_id in &app.selected_display_ids {
        let display = app
            .displays
            .iter()
            .find(|display| &display.id == display_id)
            .ok_or("selected display missing from inventory")?
            .clone();
        let frame = if app.kiosk {
            display.frame
        } else {
            display.usable_frame()
        };
        let window = iced::window::Id::unique();
        app.windows.insert(window, frame);
        window_specs.push((window, display, frame, UiCache::new()));
    }
    app.refresh_desktop_bar(true);
    app.reset_background_animation();

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let renderer_result = runtime.block_on(
        <iced::Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(16.0), Some("wgpu")),
    );
    let mut renderer = renderer_result.ok_or("wgpu headless renderer unavailable")?;

    // Report actual GPU adapter used for the offscreen device.
    let adapter_info = runtime.block_on(async {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY),
            flags: wgpu::InstanceFlags::empty(),
            ..wgpu::InstanceDescriptor::default()
        });
        instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .ok()
            .map(|adapter| {
                let info = adapter.get_info();
                serde_json::json!({
                    "name": info.name,
                    "backend": format!("{:?}", info.backend),
                    "device_type": format!("{:?}", info.device_type),
                    "driver": info.driver,
                    "driver_info": info.driver_info,
                })
            })
    });
    if adapter_info.as_ref().is_some_and(|info| info["device_type"] == "Cpu") {
        return Err("headless qualification refused a CPU/fallback adapter".into());
    }

    let sentinel_rgb = [230u8, 150, 30];
    let sentinel = Color::from_rgb8(sentinel_rgb[0], sentinel_rgb[1], sentinel_rgb[2]);
    let desk_origin = (initial_frame.x, initial_frame.y);
    let desk_size = (initial_frame.width, initial_frame.height);

    // Driver runs actual canvasctl processes against the private control socket.
    let (driver_sender, driver_receiver) = mpsc::channel();
    let (ack_sender, ack_receiver) = mpsc::channel();
    let driver_steps = scenario.steps.clone();
    let driver_socket = socket.clone();
    let driver_thread = std::thread::spawn(move || {
        run_driver(driver_steps, driver_sender, ack_receiver, driver_socket, canvasctl_path);
    });

    let mut trace = Vec::<FrameTrace>::new();
    let mut step_results = Vec::<StepResult>::new();
    let mut seq = 0u64;
    let mut current_label = "cold".to_string();
    let mut frame_label = "cold".to_string();
    let mut interval_ms = default_interval_ms();
    let mut capture_until = Instant::now();
    let mut next_capture = Instant::now();
    let mut pending_stitch = true;
    let mut pending_steady = false;
    let mut capturing_transition = false;
    let mut transition_queue = std::collections::VecDeque::<(f32, String)>::new();
    let mut transition_base: Option<(Instant, Duration)> = None;
    let mut last_transition_start: Option<Instant> = None;
    let mut last_hashes: Vec<String> = Vec::new();
    let mut last_phase = String::new();
    let mut last_label = String::new();
    let mut done = false;
    let mut awaiting_ack = false;
    let started = Instant::now();
    let mut command_renders = 0u64;
    const TRANSITION_FRACTIONS: [f32; 6] = [0.0, 0.15, 0.3, 0.45, 0.6, 1.0];

    while !done {
        // Handle driver messages.
        loop {
            match driver_receiver.try_recv() {
                Ok(DriverMsg::StepStart { label, capture_ms: _, interval_ms: step_interval }) => {
                    current_label = label;
                    frame_label = current_label.clone();
                    interval_ms = step_interval.max(10);
                    pending_stitch = true;
                }
                Ok(DriverMsg::CommandDone { label, cmd, ok, output, capture_ms: _, interval_ms: step_interval, stitch }) => {
                    step_results.push(StepResult { label: label.clone(), cmd, ok, output });
                    current_label = label;
                    frame_label = current_label.clone();
                    interval_ms = step_interval.max(10);
                    pending_steady = true;
                    awaiting_ack = true;
                    capture_until = Instant::now();
                    if stitch {
                        pending_stitch = true;
                    }
                }
                Ok(DriverMsg::Done) => {
                    done = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }

        // Feed terminal PTY output into the real App state. The subscription
        // is not mounted in headless mode, so this is the same wake-up path
        // driven from the capture loop.
        let mut terminal_changed = false;
        if let Some(receiver) = terminal_chunks.as_mut() {
            for _ in 0..256 {
                match receiver.try_recv() {
                    Ok((surface_id, bytes)) => {
                        drop(app.update(Message::TerminalChunk(surface_id, bytes)));
                        terminal_changed = true;
                    }
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                    Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
                }
            }
        }
        if terminal_changed {
            pending_steady = true;
            next_capture = Instant::now();
        }
        // Execute any pending control requests and answer them.
        let before_revision = app.runtime_revision;
        let _task = app.drain_commands();
        // A workspace switch resets decoded surfaces and re-hydrates them from
        // the document; keep deterministic live-image fixtures loaded without
        // an async executor.
        preload_headless_live_images(&mut app)?;
        if app.runtime_revision != before_revision {
            command_renders += 1;
            pending_steady = true;
        }

        // New transition: freeze its clock into deterministic progress frames
        // so a switch is captured at exact 0/25/50/75/100% even when rendering
        // three 1920px displays takes longer than the 280 ms transition.
        if let Some(transition) = app.transition.as_ref() {
            let start = transition.started;
            if !capturing_transition
                && last_transition_start != Some(start)
                && !transition.duration.is_zero()
            {
                last_transition_start = Some(start);
                let duration = transition.duration;
                let base = Instant::now();
                transition_base = Some((base, duration));
                transition_queue.clear();
                for fraction in TRANSITION_FRACTIONS {
                    let pct = (fraction * 100.0).round() as u32;
                    transition_queue.push_back((fraction, format!("-t{pct:03}")));
                }
                capturing_transition = true;
                pending_steady = false;
            }
        }

        let mut forced_fraction: Option<f32> = None;
        if let Some((fraction, suffix)) = transition_queue.pop_front() {
            forced_fraction = Some(fraction);
            frame_label = format!("{current_label}{suffix}");
            if let Some((_base, _duration)) = transition_base {
                if let Some(transition) = app.transition.as_mut() {
                    // Freeze progress for this capture pass: a 1-hour virtual
                    // duration means rendering three displays (hundreds of ms)
                    // cannot advance the factor beyond the requested frame.
                    let frozen = Duration::from_secs(3600);
                    transition.duration = frozen;
                    transition.started = Instant::now()
                        .checked_sub(Duration::from_secs_f64(frozen.as_secs_f64() * f64::from(fraction)))
                        .unwrap_or_else(Instant::now);
                }
            }
            if transition_queue.is_empty() {
                pending_steady = false;
            }
        } else {
            frame_label = current_label.clone();
            app.tick_transition();
        }

        let now = Instant::now();
        let transition_active = app.transition.is_some();
        let transition_factor_start = app.transition.as_ref().map(|t| t.factor());
        let force_capture = forced_fraction.is_some() || (pending_steady && now >= next_capture) || (now < capture_until && now >= next_capture);
        if force_capture {
            seq += 1;
            let (cpu_user, cpu_system) = cpu_times_ms();
            let rss = rss_bytes();
            let mut frame_traces = Vec::new();
            let mut stitch_frames = Vec::new();
            let mut any_duplicate = false;
            let pass_started = Instant::now();
            for (index, (window, display, frame, cache)) in window_specs.iter_mut().enumerate() {
                let sample = render_one(&app, &mut renderer, cache, *window, *frame, sentinel)?;
                let RenderSample { bytes, ui_draw_ms, offscreen_capture_ms, render_ms } = sample;
                let sha = sha256_hex(&bytes);
                let previous = last_hashes.get(index).cloned();
                let duplicate = previous.as_deref() == Some(sha.as_str());
                if duplicate {
                    any_duplicate = true;
                }
                if last_hashes.len() <= index {
                    last_hashes.push(sha.clone());
                } else {
                    last_hashes[index] = sha.clone();
                }
                let (sentinel_fraction, mean_rgb, black_fraction, unique) =
                    analyze_pixels(&bytes, sentinel_rgb);
                let safe = sanitize_label(&frame_label);
                let png_name = format!("frame-{seq:04}-{safe}-d{}.png", index + 1);
                let png_path = out_dir.join(&png_name);
                write_png(&png_path, &bytes, frame.width, frame.height)?;
                let png_bytes = std::fs::metadata(&png_path).map(|m| m.len()).unwrap_or(0);
                frame_traces.push(DisplayFrameTrace {
                    display_id: display.id.clone(),
                    display_name: display.name.clone(),
                    x: frame.x,
                    y: frame.y,
                    width: frame.width,
                    height: frame.height,
                    png: png_name,
                    sha256: sha,
                    png_bytes,
                    ui_draw_ms,
                    offscreen_capture_ms,
                    render_ms,
                    bg_sentinel_fraction: sentinel_fraction,
                    mean_rgb,
                    black_fraction,
                    unique_sample_colors: unique,
                    duplicate_of_previous: duplicate,
                });
                stitch_frames.push((frame.x, frame.y, frame.width, frame.height, bytes));
            }
            if pending_stitch || forced_fraction.is_some() {
                let stitched = stitch(desk_origin, desk_size, &stitch_frames);
                let safe = sanitize_label(&frame_label);
                let name = format!("stitched-{seq:04}-{safe}.png");
                write_png(&out_dir.join(&name), &stitched, desk_size.0, desk_size.1)?;
                pending_stitch = false;
            }
            let aggregate_wall_ms = pass_started.elapsed().as_secs_f64() * 1000.0;
            let aggregate_render_ms = frame_traces.iter().map(|frame| frame.render_ms).sum();
            let phase = if forced_fraction.is_some() || transition_factor_start.is_some_and(|f| f < 1.0) { "transition" } else { "steady" };
            trace.push(FrameTrace {
                seq,
                label: frame_label.clone(),
                phase: phase.into(),
                t_ms: started.elapsed().as_millis() as u64,
                project_id: app.document.project_id.clone(),
                document_id: app.document.id.clone(),
                document_revision: app.document.revision,
                runtime_revision: app.runtime_revision,
                transition_active,
                transition_factor_start,
                transition_factor_end: app.transition.as_ref().map(|t| t.factor()),
                window_count: window_specs.len(),
                aggregate_wall_ms,
                aggregate_render_ms,
                frames: frame_traces,
                rss_bytes: rss,
                cpu_user_ms: cpu_user,
                cpu_system_ms: cpu_system,
            });
            if forced_fraction.is_none() {
                pending_steady = false;
            }
            if forced_fraction == Some(1.0) {
                app.transition = None;
                capturing_transition = false;
                pending_steady = false;
            }
            last_phase = phase.to_string();
            last_label = frame_label.clone();
            next_capture = Instant::now() + Duration::from_millis(interval_ms);
        }
        if transition_queue.is_empty() && forced_fraction.is_none() && transition_active {
            // All deterministic frames captured; clear the transition once
            // its frozen clock reaches the end.
            app.tick_transition();
        }
        if awaiting_ack
            && !capturing_transition
            && transition_queue.is_empty()
            && !pending_steady
            && app.transition.is_none()
        {
            let _ = ack_sender.send(());
            awaiting_ack = false;
        }
        let _ = (&last_phase, &last_label);
        std::thread::sleep(Duration::from_millis(4));
    }
    let _ = driver_thread.join();

    // Final settled frame after all steps.
    let (cpu_user, cpu_system) = cpu_times_ms();
    let rss = rss_bytes();
    let mut final_frames = Vec::new();
    let mut stitch_frames = Vec::new();
    let final_pass_started = Instant::now();
    for (window, display, frame, cache) in window_specs.iter_mut() {
        let sample = render_one(&app, &mut renderer, cache, *window, *frame, sentinel)?;
        let RenderSample { bytes, ui_draw_ms, offscreen_capture_ms, render_ms } = sample;
        let sha = sha256_hex(&bytes);
        let (sentinel_fraction, mean_rgb, black_fraction, unique) =
            analyze_pixels(&bytes, sentinel_rgb);
        seq += 1;
        let png_name = format!("frame-{seq:04}-final-d{}.png", final_frames.len() + 1);
        let png_path = out_dir.join(&png_name);
        write_png(&png_path, &bytes, frame.width, frame.height)?;
        let png_bytes = std::fs::metadata(&png_path).map(|m| m.len()).unwrap_or(0);
        final_frames.push(DisplayFrameTrace {
            display_id: display.id.clone(),
            display_name: display.name.clone(),
            x: frame.x,
            y: frame.y,
            width: frame.width,
            height: frame.height,
            png: png_name,
            sha256: sha,
            png_bytes,
            ui_draw_ms,
            offscreen_capture_ms,
            render_ms,
            bg_sentinel_fraction: sentinel_fraction,
            mean_rgb,
            black_fraction,
            unique_sample_colors: unique,
            duplicate_of_previous: false,
        });
        stitch_frames.push((frame.x, frame.y, frame.width, frame.height, bytes));
    }
    let stitched = stitch(desk_origin, desk_size, &stitch_frames);
    write_png(&out_dir.join("stitched-final.png"), &stitched, desk_size.0, desk_size.1)?;
    let final_aggregate_wall_ms = final_pass_started.elapsed().as_secs_f64() * 1000.0;
    let final_aggregate_render_ms = final_frames.iter().map(|frame| frame.render_ms).sum();
    trace.push(FrameTrace {
        seq,
        label: "final".into(),
        phase: "steady".into(),
        t_ms: started.elapsed().as_millis() as u64,
        project_id: app.document.project_id.clone(),
        document_id: app.document.id.clone(),
        document_revision: app.document.revision,
        runtime_revision: app.runtime_revision,
        transition_active: false,
        transition_factor_start: None,
        transition_factor_end: None,
        window_count: window_specs.len(),
        aggregate_wall_ms: final_aggregate_wall_ms,
        aggregate_render_ms: final_aggregate_render_ms,
        frames: final_frames,
        rss_bytes: rss,
        cpu_user_ms: cpu_user,
        cpu_system_ms: cpu_system,
    });
    let final_sentinel: f64 = trace
        .last()
        .map(|frame| frame.frames.iter().map(|f| f.bg_sentinel_fraction).sum::<f64>() / frame.frames.len().max(1) as f64)
        .unwrap_or(0.0);
    let bad_frames = trace
        .iter()
        .flat_map(|entry| entry.frames.iter())
        .filter(|frame| frame.bg_sentinel_fraction > 0.01 || frame.black_fraction > 0.98)
        .count();
    let duplicate_frames = trace
        .iter()
        .flat_map(|entry| entry.frames.iter())
        .filter(|frame| frame.duplicate_of_previous)
        .count();
    let duplicate_switch_frames = trace
        .windows(2)
        .flat_map(|pair| {
            let state_changed = pair[0].project_id != pair[1].project_id
                || pair[0].document_id != pair[1].document_id
                || pair[0].document_revision != pair[1].document_revision;
            pair[1].frames.iter().filter(move |frame| {
                frame.duplicate_of_previous && (pair[1].phase == "transition" || state_changed)
            })
        })
        .count();
    let transition_frames = trace.iter().filter(|entry| entry.phase == "transition").count();
    let sentinel_frames = trace
        .iter()
        .flat_map(|entry| entry.frames.iter())
        .filter(|frame| frame.bg_sentinel_fraction > 0.01)
        .count();
    let all_display_frames = trace.iter().flat_map(|entry| entry.frames.iter()).collect::<Vec<_>>();
    let mut overall_render = Vec::new();
    let mut overall_draw = Vec::new();
    let mut overall_capture = Vec::new();
    let mut per_display_values: std::collections::BTreeMap<String, (Vec<f64>, Vec<f64>, Vec<f64>)> = std::collections::BTreeMap::new();
    for frame in &all_display_frames {
        overall_render.push(frame.render_ms);
        overall_draw.push(frame.ui_draw_ms);
        overall_capture.push(frame.offscreen_capture_ms);
        let entry = per_display_values
            .entry(frame.display_id.clone())
            .or_default();
        entry.0.push(frame.render_ms);
        entry.1.push(frame.ui_draw_ms);
        entry.2.push(frame.offscreen_capture_ms);
    }
    let mut per_display = serde_json::Map::new();
    for (display_id, (render, draw, capture)) in per_display_values {
        per_display.insert(
            display_id.clone(),
            serde_json::json!({
                "display_id": display_id,
                "render_ms": summarize(&render),
                "ui_draw_ms": summarize(&draw),
                "offscreen_capture_ms": summarize(&capture),
            }),
        );
    }
    let aggregate_wall = trace.iter().map(|entry| entry.aggregate_wall_ms).collect::<Vec<_>>();
    let aggregate_sum = trace.iter().map(|entry| entry.aggregate_render_ms).collect::<Vec<_>>();
    let transition_wall = trace.iter().filter(|entry| entry.phase == "transition").map(|entry| entry.aggregate_wall_ms).collect::<Vec<_>>();
    let steady_wall = trace.iter().filter(|entry| entry.phase == "steady").map(|entry| entry.aggregate_wall_ms).collect::<Vec<_>>();
    let transition_display = trace.iter().filter(|entry| entry.phase == "transition").flat_map(|entry| entry.frames.iter()).map(|frame| frame.render_ms).collect::<Vec<_>>();
    let steady_display = trace.iter().filter(|entry| entry.phase == "steady").flat_map(|entry| entry.frames.iter()).map(|frame| frame.render_ms).collect::<Vec<_>>();
    let (dup_expected_transition, dup_expected_steady, dup_stalls, dup_samples) =
        duplicate_classification(&trace);
    let performance = serde_json::json!({
        "clock": "serial offscreen pass: UI layout+widget draw, then wgpu Metal headless screenshot (prepare+submit+GPU completion+readback)",
        "percentile_method": "sorted nearest-rank ceil(p*n)-1 clamped",
        "per_display": per_display,
        "all_displays": {
            "render_ms": summarize(&overall_render),
            "ui_draw_ms": summarize(&overall_draw),
            "offscreen_capture_ms": summarize(&overall_capture),
        },
        "aggregate_per_frame": {
            "frame_wall_ms": summarize(&aggregate_wall),
            "sum_display_render_ms": summarize(&aggregate_sum),
            "transition_frame_wall_ms": summarize(&transition_wall),
            "steady_frame_wall_ms": summarize(&steady_wall),
        },
        "by_phase": {
            "transition_display_render_ms": summarize(&transition_display),
            "steady_display_render_ms": summarize(&steady_display),
        },
        "gpu_backend": {
            "api": "wgpu headless (iced_wgpu Renderer::screenshot)",
            "adapter": adapter_info,
            "window_surface": false,
            "appkit_window_opened": false,
            "note": "offscreen_capture_ms includes CPU encode, wgpu submission, wait for GPU completion, sRGB conversion blit and readback; it is not a hardware GPU timestamp query or pure shader time.",
        },
    });
    let duplicate_analysis = serde_json::json!({
        "total_duplicate_display_frames": duplicate_frames,
        "expected_transition_quantization_or_no_visual_delta": dup_expected_transition,
        "expected_steady_repeat": dup_expected_steady,
        "stall_or_stale_frame_after_state_change": dup_stalls,
        "rule": "a duplicate between two consecutive transition frames of the same document/revision with progressing deterministic factor is expected quantization/no-visual-delta; a duplicate on a state change or a transition frame equal to the pre-switch frame is a stall. Any steady duplicate with changed state is a stall.",
        "samples": dup_samples,
    });
    let report = serde_json::json!({
        "schema_version": 1,
        "harness": "canvas --headless-qualify",
        "renderer": {
            "adapter": adapter_info,
            "offscreen": true,
            "appkit_window_opened": false,
            "capture_sentinel_rgb": sentinel_rgb,
            "sentinel_note": "clear color simulates the macOS Studio wallpaper behind a transparent Canvas window; any sentinel pixel means the Canvas ground failed to cover the window",
        },
        "isolation": {
            "canvas_config_dir": config_dir,
            "workspace_store_path": std::env::var_os("CANVAS_WORKSPACE_STORE_PATH").map(PathBuf::from),
            "control_socket": socket,
            "socket_within_private_root": socket.starts_with(&config_dir),
            "virtual_displays": displays.iter().map(|d| serde_json::json!({
                "id": d.id, "name": d.name, "x": d.frame.x, "y": d.frame.y,
                "width": d.frame.width, "height": d.frame.height, "primary": d.primary
            })).collect::<Vec<_>>(),
            "live_socket_touched": false,
            "appkit_window_opened": false,
            "global_hotkeys_registered": false,
            "display_reconfiguration_observer_registered": false,
        },
        "desk": { "x": desk_origin.0, "y": desk_origin.1, "width": desk_size.0, "height": desk_size.1 },
        "steps": step_results,
        "metrics": {
            "frames": trace.len(),
            "display_frames": trace.iter().map(|entry| entry.frames.len()).sum::<usize>(),
            "bad_or_blank_frames": bad_frames,
            "sentinel_exposed_display_frames": sentinel_frames,
            "transition_frames": transition_frames,
            "duplicate_frames": duplicate_frames,
            "duplicate_transition_or_switch_frames": duplicate_switch_frames,
            "final_sentinel_fraction": final_sentinel,
            "final_rss_bytes": rss,
            "final_cpu_user_ms": cpu_user,
            "final_cpu_system_ms": cpu_system,
            "command_renders": command_renders,
            "mean_render_ms": trace.iter().flat_map(|entry| entry.frames.iter()).map(|f| f.render_ms).sum::<f64>() / trace.iter().map(|entry| entry.frames.len()).sum::<usize>().max(1) as f64,
            "duplicate_expected_transition_quantization": dup_expected_transition,
            "duplicate_expected_steady_repeat": dup_expected_steady,
            "duplicate_stalls": dup_stalls,
        },
        "duplicate_analysis": duplicate_analysis,
        "performance": performance,
        "frames": trace,
    });
    let report_path = out_dir.join("trace.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    // Machine-readable manifest with hashes for VFS publication.
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&out_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "manifest.json" {
            continue;
        }
        files.push(serde_json::json!({
            "path": name,
            "bytes": bytes.len(),
            "sha256": sha256_hex(&bytes),
        }));
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let manifest = serde_json::json!({
        "schema_version": 1,
        "artifacts": files,
        "report": "trace.json",
    });
    std::fs::write(out_dir.join("manifest.json"), serde_json::to_vec_pretty(&manifest)?)?;
    println!(
        "headless qualification wrote {} frames ({} display frames), bad={}, duplicate={}, final_sentinel={:.4}",
        trace.len(),
        trace.iter().map(|entry| entry.frames.len()).sum::<usize>(),
        bad_frames,
        duplicate_frames,
        final_sentinel
    );
    if bad_frames > 0 {
        eprintln!("headless qualification: {bad_frames} blank/sentinel-exposed display frames");
    }
    Ok(())
}
