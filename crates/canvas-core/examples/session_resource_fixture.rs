//! Disposable host fixture for the shared session-resource contract.
//!
//! This exercises licence gates, launch idempotence, controller lease fencing,
//! detach and restart downgrade without a TV, emulator, ADB or vendor SDK.
use canvas_core::session_resource::{
    AttachMode, AttachRequest, ControllerProfile, DecodeProfile, DetachRequest, LaunchRequest,
    ResourceScope, SessionRegistry, Transport,
};
use serde_json::json;

fn main() {
    let mut registry = SessionRegistry::default();
    let scope = ResourceScope {
        desktop_id: "fpl".into(),
        project_id: "studio".into(),
        resource_kind: "stream".into(),
        resource_id: "komo4".into(),
        revision: Some(1),
        content_id: None,
    };
    let launch = LaunchRequest {
        schema_version: 1,
        request_id: "fixture-launch".into(),
        scope: scope.clone(),
        transport: Transport::Hls {
            url: "http://192.168.2.67:18089/komo4.m3u8".into(),
        },
        decode: DecodeProfile::default(),
        adapter_id: "firetv-hls-native".into(),
        controllers: vec![ControllerProfile::TvRemote, ControllerProfile::Gamepad],
        lease_ms: Some(60_000),
    };
    let launched = registry.launch(&launch, 1_000).expect("fixture launch");
    let idempotent = registry.launch(&launch, 2_000).expect("fixture repeat");
    let session_id = launched.session.id.clone();

    let moonlight = LaunchRequest {
        scope: ResourceScope {
            resource_kind: "game".into(),
            resource_id: "rogue-tower".into(),
            ..scope.clone()
        },
        transport: Transport::Moonlight {
            host: "192.168.2.67".into(),
            app: "Desktop".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
        },
        adapter_id: "android-moonlight-linked".into(),
        request_id: "fixture-moonlight-linked".into(),
        ..launch.clone()
    };
    let linked = registry.launch(&moonlight, 3_000);
    let user_installed = registry.launch(
        &LaunchRequest {
            adapter_id: "android-moonlight-user-installed".into(),
            request_id: "fixture-moonlight-user".into(),
            ..moonlight.clone()
        },
        4_000,
    );

    let attach = |controller, mode, takeover, epoch| AttachRequest {
        schema_version: 1,
        request_id: "fixture-attach".into(),
        session_id: session_id.clone(),
        generation: launched.session.generation,
        controller,
        mode,
        takeover,
        observed_controller_epoch: epoch,
        lease_ms: Some(60_000),
    };
    let display = registry
        .attach(
            &attach(
                ControllerProfile::TvRemote,
                AttachMode::DisplayOnly,
                false,
                None,
            ),
            5_000,
        )
        .expect("display attach");
    let gamepad = registry
        .attach(
            &attach(
                ControllerProfile::Gamepad,
                AttachMode::Controller,
                false,
                None,
            ),
            6_000,
        )
        .expect("gamepad attach");
    let busy = registry
        .attach(
            &attach(
                ControllerProfile::TvRemote,
                AttachMode::Controller,
                false,
                None,
            ),
            7_000,
        )
        .unwrap_err();
    let detached = registry
        .detach(
            &DetachRequest {
                schema_version: 1,
                request_id: "fixture-detach".into(),
                session_id: session_id.clone(),
                generation: launched.session.generation,
                binding_id: Some(gamepad.binding.id.clone()),
                all_controllers: false,
            },
            8_000,
        )
        .expect("detach");
    let projection = registry.projection(9_000);
    let mut restored = SessionRegistry::default();
    restored
        .restore_projection(projection.clone(), 10_000)
        .expect("restore");
    let restored_session = restored.get(&session_id).expect("restored session");

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "canvas.session-resource.fixture.v1",
            "epic": "mcp-5746c1b4a8c3398c",
            "launch": launched,
            "idempotent_repeat_created": idempotent.created,
            "moonlight_linked_refused": linked.as_ref().err(),
            "moonlight_user_installed_launch": user_installed.as_ref().ok(),
            "display_attach": display,
            "controller_attach": gamepad,
            "second_controller_refused": busy,
            "detach": detached,
            "restored": restored_session,
            "adapter_gates": projection.adapters,
            "not_claimed": [
                "no FireTV device was woken or installed to",
                "no Moonlight transport was executed",
                "no PS5/Xbox SDK or vendor licence is present",
                "screenshots are disposable host fixtures, not device captures"
            ]
        }))
        .expect("fixture JSON")
    );
}
