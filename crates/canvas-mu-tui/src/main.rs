//! Interactive Mu TUI host for the shared Soil/Canvas dashboard model.
//!
//! This binary owns no terminal emulation: it writes ANSI cell diffs (and,
//! when enabled, the same `kitten icat --transfer-mode stream` Kitty stream the
//! Journals adapter uses). Canvas's libghostty terminal owns VT parsing, cells
//! and image placement.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use canvas_mu_tui::{
    Key, KittyPresenter, MuDashboard, MuSnapshot, RenderOptions, TuiApp, parse_key_bytes,
};

const USAGE: &str = "canvas-mu-tui --dashboard FILE [--cols N] [--rows N] [--plain] [--interactive] [--kitty|--no-kitty] [--kitten PATH] [--media-root DIR] [--snapshot FILE]";

#[derive(Debug)]
struct Options {
    dashboard: Option<PathBuf>,
    cols: Option<u16>,
    rows: Option<u16>,
    plain: bool,
    interactive: bool,
    kitty: bool,
    kitten: PathBuf,
    media_root: Option<PathBuf>,
    snapshot: Option<PathBuf>,
}

fn parse() -> Result<Options, String> {
    let mut options = Options {
        dashboard: None,
        cols: None,
        rows: None,
        plain: false,
        interactive: false,
        kitty: false,
        kitten: PathBuf::from("/Applications/kitty.app/Contents/MacOS/kitten"),
        media_root: None,
        snapshot: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dashboard" => {
                options.dashboard = Some(PathBuf::from(
                    args.next().ok_or("--dashboard needs a path")?,
                ));
            }
            "--cols" => {
                options.cols = Some(
                    args.next()
                        .ok_or("--cols needs a number")?
                        .parse()
                        .map_err(|_| "--cols must be a positive integer")?,
                );
            }
            "--rows" => {
                options.rows = Some(
                    args.next()
                        .ok_or("--rows needs a number")?
                        .parse()
                        .map_err(|_| "--rows must be a positive integer")?,
                );
            }
            "--plain" => options.plain = true,
            "--interactive" => options.interactive = true,
            "--kitty" => options.kitty = true,
            "--no-kitty" => options.kitty = false,
            "--kitten" => {
                options.kitten = PathBuf::from(args.next().ok_or("--kitten needs a path")?);
            }
            "--media-root" => {
                options.media_root = Some(PathBuf::from(
                    args.next().ok_or("--media-root needs a path")?,
                ));
            }
            "--snapshot" => {
                options.snapshot =
                    Some(PathBuf::from(args.next().ok_or("--snapshot needs a path")?));
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    if options.dashboard.is_none() {
        return Err(format!("--dashboard is required\n{USAGE}"));
    }
    Ok(options)
}

fn terminal_size(fallback_cols: u16, fallback_rows: u16) -> (u16, u16) {
    #[repr(C)]
    #[derive(Default)]
    struct Winsize {
        ws_row: u16,
        ws_col: u16,
        ws_xpixel: u16,
        ws_ypixel: u16,
    }
    let mut size = Winsize::default();
    let result = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    if result == 0 && size.ws_col > 0 && size.ws_row > 0 {
        (size.ws_col.max(20), size.ws_row.max(8))
    } else {
        (fallback_cols, fallback_rows)
    }
}

struct RawMode {
    original: Option<libc::termios>,
}

impl RawMode {
    fn enter() -> Self {
        let mut original = unsafe { std::mem::zeroed::<libc::termios>() };
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut original) } != 0 {
            return Self { original: None };
        }
        let mut raw = original;
        unsafe {
            libc::cfmakeraw(&mut raw);
        }
        raw.c_oflag |= libc::OPOST;
        if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) } != 0 {
            return Self { original: None };
        }
        Self {
            original: Some(original),
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if let Some(original) = &self.original {
            unsafe {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, original);
            }
        }
    }
}

fn snapshot_stamp(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

fn apply_snapshot_file(app: &mut TuiApp, path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    let snapshot: MuSnapshot =
        serde_json::from_str(&text).map_err(|error| format!("snapshot parse: {error}"))?;
    let changed = app.dashboard.apply_snapshot(&snapshot)?;
    if !changed.is_empty() {
        eprintln!(
            "mu-tui snapshot revision {} changed {}",
            snapshot.revision,
            changed.join(",")
        );
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("canvas-mu-tui: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let options = parse()?;
    let dashboard_path = options.dashboard.clone().expect("required");
    let dashboard = MuDashboard::from_file(&dashboard_path)?;
    let media_root = options
        .media_root
        .clone()
        .or_else(|| dashboard_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut app = TuiApp::new(dashboard, options.kitten.clone(), options.kitty);
    if let Some(snapshot) = &options.snapshot {
        apply_snapshot_file(&mut app, snapshot)?;
    }
    if options.plain {
        let cols = options.cols.unwrap_or(100);
        let rows = options.rows.unwrap_or(44);
        let result = app.render(&RenderOptions {
            cols,
            rows,
            media_root,
        });
        println!("{}", result.grid.to_plain());
        return Ok(());
    }
    if !options.interactive {
        let cols = options.cols.unwrap_or(100);
        let rows = options.rows.unwrap_or(44);
        let result = app.render(&RenderOptions {
            cols,
            rows,
            media_root,
        });
        let mut stdout = std::io::stdout();
        stdout
            .write_all(&result.ansi)
            .map_err(|error| error.to_string())?;
        stdout.flush().map_err(|error| error.to_string())?;
        return Ok(());
    }

    let _raw = RawMode::enter();
    let (mut cols, mut rows) =
        terminal_size(options.cols.unwrap_or(100), options.rows.unwrap_or(44));
    let mut stdout = std::io::stdout();
    let mut snapshot_watch = options
        .snapshot
        .as_ref()
        .and_then(|path| snapshot_stamp(path).map(|stamp| (path.clone(), stamp)));
    let snapshots = options.snapshot.clone();
    let mut last_snapshot_poll = Instant::now();

    let mut result = app.render(&RenderOptions {
        cols,
        rows,
        media_root: media_root.clone(),
    });
    write_render(&mut stdout, &result)?;
    let mut need_render = false;
    let mut quit = false;
    while !quit {
        let mut pollfd = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        let timeout = 50;
        let ready = unsafe { libc::poll(&mut pollfd, 1, timeout) };
        if ready > 0 && (pollfd.revents & libc::POLLIN) != 0 {
            let mut buffer = [0u8; 128];
            let count =
                unsafe { libc::read(libc::STDIN_FILENO, buffer.as_mut_ptr().cast(), buffer.len()) };
            if count <= 0 {
                break;
            }
            for key in parse_key_bytes(&buffer[..count as usize]) {
                if key == Key::Char('q') || key == Key::Escape {
                    quit = true;
                    break;
                }
                if app.state.apply_key(key, &app.dashboard) {
                    need_render = true;
                }
            }
        }
        let (new_cols, new_rows) = terminal_size(cols, rows);
        if (new_cols, new_rows) != (cols, rows) {
            cols = new_cols;
            rows = new_rows;
            need_render = true;
        }
        if let (Some(path), Some(watch)) = (&snapshots, snapshot_watch.as_mut())
            && last_snapshot_poll.elapsed() >= Duration::from_millis(120)
        {
            last_snapshot_poll = Instant::now();
            if let Some(stamp) = snapshot_stamp(path)
                && stamp != watch.1
            {
                watch.1 = stamp;
                if let Err(error) = apply_snapshot_file(&mut app, path) {
                    eprintln!("mu-tui snapshot refused: {error}");
                } else {
                    need_render = true;
                }
            }
        }
        if need_render {
            result = app.render(&RenderOptions {
                cols,
                rows,
                media_root: media_root.clone(),
            });
            write_render(&mut stdout, &result)?;
            need_render = false;
        }
    }
    let _ = KittyPresenter::command_args;
    Ok(())
}

fn write_render(
    stdout: &mut std::io::Stdout,
    result: &canvas_mu_tui::RenderResult,
) -> Result<(), String> {
    if result.kitty_cleared {
        stdout
            .write_all(b"\x1b_Ga=d\x1b\\")
            .map_err(|error| error.to_string())?;
    }
    stdout
        .write_all(&result.ansi)
        .map_err(|error| error.to_string())?;
    if let Some(kitty) = &result.kitty {
        stdout.write_all(kitty).map_err(|error| error.to_string())?;
    }
    stdout.flush().map_err(|error| error.to_string())
}
