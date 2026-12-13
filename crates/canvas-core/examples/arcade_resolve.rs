//! Resolve a backend-independent Arcade game against a host session snapshot.
//!
//! This is the authoritative typed-resolution entry used by host launch
//! adapters. It prints a `ResolvedLaunch` JSON document. With `--exec` it runs
//! the resolved direct-title host command (never an emulator UI) and forwards
//! its exit status.

use std::process::Command;

fn arg(name: &str) -> Option<String> {
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == name {
            return it.next();
        }
        if let Some(v) = a.strip_prefix(&format!("{name}=")) {
            return Some(v.to_string());
        }
    }
    None
}

fn main() {
    let games_path = arg("--games").unwrap_or_else(|| {
        eprintln!("usage: arcade_resolve --games CATALOG --session SESSION --game ID [--local-node NODE] [--prefer-local] [--exec]");
        std::process::exit(2);
    });
    let session_path = arg("--session").expect("--session required");
    let game_id = arg("--game").expect("--game required");
    let local_node = arg("--local-node").unwrap_or_default();
    let prefer_local = std::env::args().any(|a| a == "--prefer-local");
    let exec = std::env::args().any(|a| a == "--exec");

    let games = std::fs::read_to_string(&games_path).expect("read games catalog");
    let session = std::fs::read_to_string(&session_path).expect("read session contract");
    let catalog = canvas_core::arcade::GameCatalog::parse(&games).unwrap_or_else(|e| {
        eprintln!("invalid game catalog: {e}");
        std::process::exit(1);
    });
    let host = canvas_core::arcade::HostBinding::from_session_json(&session).unwrap_or_else(|e| {
        eprintln!("invalid session contract: {e}");
        std::process::exit(1);
    });
    let resolved = canvas_core::arcade::resolve_launch(
        &catalog,
        &game_id,
        &host,
        &local_node,
        prefer_local,
    )
    .unwrap_or_else(|e| {
        eprintln!("resolution failed: {e}");
        std::process::exit(1);
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&resolved).expect("serialize resolution")
    );
    if exec {
        if resolved.host_command.is_empty() {
            eprintln!("resolved launch has no host command");
            std::process::exit(1);
        }
        eprintln!(
            "exec: {}",
            resolved.host_command.join(" ")
        );
        let mut cmd = Command::new(&resolved.host_command[0]);
        cmd.args(&resolved.host_command[1..]);
        if let Some(display) = host.display.as_deref() {
            cmd.env("DISPLAY", display);
        }
        let status = cmd.status().expect("spawn host command");
        std::process::exit(status.code().unwrap_or(1));
    }
}
