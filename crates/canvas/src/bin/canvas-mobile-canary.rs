//! Loopback-only mobile canary for the Hysteresis attention views.
//!
//! This server deliberately has no authentication of its own. It binds to
//! loopback and is meant to sit behind the existing Frontdoor + Tailscale Serve
//! ingress, which owns identity and TLS. It reads the same generated
//! `SharedViewDocument` files the native Canvas uses; there is no second
//! dashboard data path.

use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const INDEX: &str = include_str!("../../../canvas-web/mobile/index.html");
const STYLES: &str = include_str!("../../../canvas-web/mobile/styles.css");
const APP: &str = include_str!("../../../canvas-web/mobile/app.js");

const VIEW_FILES: &[(&str, &str)] = &[
    ("mission_control", "mission-control.json"),
    ("desktop", "desktop.json"),
    ("project", "project.json"),
    ("resource", "resource.json"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut bind = "127.0.0.1:8790".to_string();
    let mut views = env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config/dock/canvas/views/hysteresis");

    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--bind" => {
                index += 1;
                bind = args.get(index).ok_or("--bind requires an address")?.clone();
            }
            "--views" => {
                index += 1;
                views = PathBuf::from(args.get(index).ok_or("--views requires a path")?);
            }
            other => return Err(format!("unknown argument {other}").into()),
        }
        index += 1;
    }

    if !bind.starts_with("127.0.0.1:") && !bind.starts_with("localhost:") {
        return Err("refusing non-loopback bind; Frontdoor owns ingress".into());
    }

    let listener = TcpListener::bind(&bind)?;
    println!(
        "canvas-mobile-canary listening on http://{bind} views={}",
        views.display()
    );
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let views = views.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, &views);
                });
            }
            Err(error) => eprintln!("accept: {error}"),
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, views: &Path) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buffer = [0u8; 8192];
    let read = stream.read(&mut buffer)?;
    if read == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buffer[..read]);
    let line = request.lines().next().unwrap_or_default();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or("/");

    if method != "GET" {
        return respond(
            &mut stream,
            405,
            "text/plain; charset=utf-8",
            b"method not allowed",
            false,
        );
    }

    match path {
        "/" | "/index.html" => respond(
            &mut stream,
            200,
            "text/html; charset=utf-8",
            INDEX.as_bytes(),
            false,
        ),
        "/styles.css" => respond(
            &mut stream,
            200,
            "text/css; charset=utf-8",
            STYLES.as_bytes(),
            false,
        ),
        "/app.js" => respond(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            APP.as_bytes(),
            false,
        ),
        "/api/views" => {
            let (body, missing) = views_bundle(views)?;
            let code = if missing.len() == VIEW_FILES.len() {
                503
            } else {
                200
            };
            respond(
                &mut stream,
                code,
                "application/json; charset=utf-8",
                body.as_bytes(),
                false,
            )
        }
        "/health" => {
            let (_, missing) = views_bundle(views)?;
            let body = json!({
                "ok": missing.is_empty(),
                "views": VIEW_FILES.len() - missing.len(),
                "missing": missing,
                "auth": "Frontdoor/Tailscale",
            })
            .to_string();
            respond(
                &mut stream,
                200,
                "application/json; charset=utf-8",
                body.as_bytes(),
                false,
            )
        }
        _ => respond(
            &mut stream,
            404,
            "text/plain; charset=utf-8",
            b"not found",
            false,
        ),
    }
}

fn views_bundle(views: &Path) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    let mut bundle = serde_json::Map::new();
    let mut missing = Vec::new();
    for (key, file) in VIEW_FILES {
        match fs::read_to_string(views.join(file)) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => {
                    bundle.insert((*key).to_string(), value);
                }
                Err(error) => {
                    eprintln!("invalid view {file}: {error}");
                    missing.push((*file).to_string());
                }
            },
            Err(error) => {
                eprintln!("missing view {file}: {error}");
                missing.push((*file).to_string());
            }
        }
    }
    let generated_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let body = json!({
        "generated_at_ms": generated_at_ms,
        "views": bundle,
        "missing": missing,
    })
    .to_string();
    Ok((body, missing))
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let reason = match status {
        200 => "OK",
        405 => "Method Not Allowed",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()?;
    Ok(())
}
