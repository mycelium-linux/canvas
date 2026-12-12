//! macOS session-resource adapter.
//!
//! Canvas remains the shell. Native surfaces use VideoToolbox through the
//! platform; external Moonlight is a user-installed GPL application and is
//! handed off as a separate process, never linked into Canvas.
use canvas_core::session_resource::{
    ControllerProfile, DecodeProfile, LaunchRequest, macos_moonlight_handoff, macos_native_decode,
};
use std::process::Command;

pub const MOONLIGHT_APP: &str = "/Applications/Moonlight.app/Contents/MacOS/Moonlight";

pub fn native_decode() -> DecodeProfile {
    macos_native_decode()
}

pub fn moonlight_request(host: &str, app: &str) -> Result<LaunchRequest, String> {
    let request = macos_moonlight_handoff(host, app).map_err(|error| error.to_string())?;
    if !request
        .controllers
        .contains(&ControllerProfile::KeyboardMouse)
    {
        return Err("macOS handoff must admit keyboard/mouse control".into());
    }
    Ok(request)
}

/// Direct Moonlight Qt CLI handoff. The app is user-installed; no Moonlight
/// source or library is linked into Canvas.
pub fn moonlight_command(host: &str, app: &str) -> Command {
    let mut command = Command::new(MOONLIGHT_APP);
    command.args([
        "stream",
        host,
        app,
        "--1080",
        "--fps",
        "60",
        "--bitrate",
        "20000",
        "--display-mode",
        "windowed",
        "--video-codec",
        "HEVC",
        "--video-decoder",
        "hardware",
    ]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_decode_is_videotoolbox_capable_and_handoff_is_external() {
        let decode = native_decode();
        assert!(decode.hardware_required);
        assert!(decode.low_latency);
        assert_eq!(decode.max_width, 3840);
        let request = moonlight_request("100.80.85.86", "RetroArch 2048 (public domain)").unwrap();
        assert_eq!(request.adapter_id, "macos-moonlight-user-installed");
        let command = moonlight_command("100.80.85.86", "Desktop");
        assert_eq!(command.get_program(), MOONLIGHT_APP);
        let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy()).collect();
        assert!(args.iter().any(|a| a == "stream"));
        assert!(args.iter().any(|a| a == "HEVC"));
    }
}
