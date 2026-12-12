//! Shared session-resource contract for Canvas TV and native counterparts.
//!
//! This module owns the renderer-neutral seam between a *resource* (a stream,
//! desktop, game session, or local surface) and the *controller/view* attached
//! to it. It deliberately does not open sockets, spawn processes, call ADB, or
//! decode media. Platform adapters provide those effects; this contract decides
//! whether a launch/attach/detach is admitted and records the lease that makes
//! the decision auditable.
//!
//! The same contract is consumed by the Fire TV endpoint, the tvOS host ABI and
//! future PS5/Xbox adapters. Transport and codec support are declared, not
//! inferred. A licence gate is evaluated before any adapter can be selected:
//! linking GPL-3.0 Moonlight code into the proprietary Canvas shell is refused
//! even when the technical transport would work.
//!
//! Fail-closed rules:
//! - only explicit private IPv4 endpoints (or a local native surface) are valid;
//! - unknown licences and vendor-SDK adapters without evidence are denied;
//! - a controller lease is single-owner and generation/epoch fenced;
//! - an expired or recovered session is never reported as live;
//! - attaching never launches, migrates, or silently replaces a resource.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "canvas.session-resource.v1";
pub const MAX_ID: usize = 128;
pub const MAX_TEXT: usize = 512;
pub const MAX_URL: usize = 2048;
pub const MAX_CONTROLLERS: usize = 4;
pub const MAX_SESSIONS: usize = 32;
pub const DEFAULT_LEASE_MS: u64 = 30_000;
pub const MAX_LEASE_MS: u64 = 300_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionError {
    pub code: String,
    pub message: String,
}

impl SessionError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for SessionError {}

type Result<T> = std::result::Result<T, SessionError>;

fn bounded(label: &str, value: &str, max: usize) -> Result<()> {
    if value.is_empty()
        || value.len() > max
        || value.chars().any(|c| c.is_control() || c == '\u{7f}')
    {
        return Err(SessionError::new(
            "invalid_field",
            format!("{label} is empty, too long, or contains control characters"),
        ));
    }
    Ok(())
}

fn private_ipv4(text: &str) -> Result<std::net::Ipv4Addr> {
    let address = text.parse::<std::net::Ipv4Addr>().map_err(|_| {
        SessionError::new(
            "private_endpoint_required",
            "endpoint must be an IPv4 address",
        )
    })?;
    let octets = address.octets();
    let carrier_grade_nat = octets[0] == 100 && (64..=127).contains(&octets[1]);
    if !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || carrier_grade_nat)
    {
        return Err(SessionError::new(
            "private_endpoint_required",
            "session endpoints must be private, loopback, link-local, or overlay IPv4 addresses",
        ));
    }
    Ok(address)
}

fn private_http_url(text: &str) -> Result<()> {
    bounded("stream url", text, MAX_URL)?;
    if text.contains('@') || text.contains('#') {
        return Err(SessionError::new(
            "invalid_stream_url",
            "stream URL may not contain credentials or fragments",
        ));
    }
    let rest = text.strip_prefix("http://").ok_or_else(|| {
        SessionError::new("invalid_stream_url", "stream URL must use explicit http://")
    })?;
    let authority = rest.split('/').next().unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .map_or(authority, |(host, _)| host)
        .trim_matches(['[', ']']);
    private_ipv4(host)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceScope {
    pub desktop_id: String,
    pub project_id: String,
    pub resource_kind: String,
    pub resource_id: String,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub content_id: Option<String>,
}

impl ResourceScope {
    pub fn validate(&self) -> Result<()> {
        for (label, value) in [
            ("desktop id", &self.desktop_id),
            ("project id", &self.project_id),
            ("resource kind", &self.resource_kind),
            ("resource id", &self.resource_id),
        ] {
            bounded(label, value, MAX_ID)?;
        }
        if let Some(content_id) = &self.content_id {
            bounded("content id", content_id, MAX_TEXT)?;
        }
        if (self.revision.is_some() || self.content_id.is_some()) && self.resource_id.is_empty() {
            return Err(SessionError::new(
                "invalid_scope",
                "a resource revision or content id requires a resource id",
            ));
        }
        Ok(())
    }

    fn same_resource(&self, other: &Self) -> bool {
        self.desktop_id == other.desktop_id
            && self.project_id == other.project_id
            && self.resource_kind == other.resource_kind
            && self.resource_id == other.resource_id
            && self.revision == other.revision
            && self.content_id == other.content_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Transport {
    /// Existing LAN HLS projection. Platform media player owns decoding.
    Hls { url: String },
    /// RFB/VNC raster transport. The platform paints frames; no video codec.
    Vnc { host: String, port: u16, tls: bool },
    /// GameStream/Moonlight-compatible transport. The licence gate decides
    /// whether the selected adapter may speak it.
    Moonlight {
        host: String,
        app: String,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
    },
    /// A platform-owned local surface (tvOS scene, Android activity, future
    /// console shell). No network endpoint is created by this contract.
    Native { surface: String },
}

impl Transport {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Hls { url } => private_http_url(url),
            Self::Vnc { host, port, .. } => {
                if *port == 0 {
                    return Err(SessionError::new(
                        "invalid_port",
                        "VNC port must be non-zero",
                    ));
                }
                private_ipv4(host)?;
                Ok(())
            }
            Self::Moonlight {
                host,
                app,
                width,
                height,
                fps,
                bitrate_kbps,
            } => {
                private_ipv4(host)?;
                bounded("application", app, MAX_ID)?;
                if !(160..=7680).contains(width)
                    || !(90..=4320).contains(height)
                    || !(1..=240).contains(fps)
                    || !(256..=200_000).contains(bitrate_kbps)
                {
                    return Err(SessionError::new(
                        "invalid_moonlight_profile",
                        "Moonlight geometry, frame rate, or bitrate is outside the bounded range",
                    ));
                }
                Ok(())
            }
            Self::Native { surface } => bounded("native surface", surface, MAX_ID),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Hls { .. } => "hls",
            Self::Vnc { .. } => "vnc",
            Self::Moonlight { .. } => "moonlight",
            Self::Native { .. } => "native",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecodeBackend {
    /// Android MediaCodec / tvOS VideoToolbox / console hardware decoder.
    PlatformNative,
    /// Deliberately software; never accepted for low-latency game transports.
    Software,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    H264,
    Hevc,
    Av1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodeProfile {
    pub backend: DecodeBackend,
    pub codecs: Vec<VideoCodec>,
    pub hardware_required: bool,
    pub low_latency: bool,
    pub max_width: u32,
    pub max_height: u32,
}

impl Default for DecodeProfile {
    fn default() -> Self {
        Self {
            backend: DecodeBackend::PlatformNative,
            codecs: vec![VideoCodec::H264, VideoCodec::Hevc],
            hardware_required: true,
            low_latency: true,
            max_width: 1920,
            max_height: 1080,
        }
    }
}

impl DecodeProfile {
    pub fn validate(&self) -> Result<()> {
        if self.codecs.is_empty() || self.codecs.len() > 4 {
            return Err(SessionError::new(
                "invalid_decode_profile",
                "decode profile must declare one to four codecs",
            ));
        }
        if !(16..=7680).contains(&self.max_width) || !(16..=4320).contains(&self.max_height) {
            return Err(SessionError::new(
                "invalid_decode_profile",
                "decode dimensions are outside the bounded range",
            ));
        }
        Ok(())
    }

    fn admits(&self, transport: &Transport) -> Result<()> {
        self.validate()?;
        match transport {
            Transport::Moonlight { width, height, .. } => {
                if self.backend != DecodeBackend::PlatformNative
                    || !self.hardware_required
                    || !self.low_latency
                {
                    return Err(SessionError::new(
                        "native_decode_required",
                        "Moonlight sessions require platform-native, hardware-required, low-latency decode",
                    ));
                }
                if self.max_width < *width || self.max_height < *height {
                    return Err(SessionError::new(
                        "decode_dimensions_exceeded",
                        "requested stream exceeds the declared native decode dimensions",
                    ));
                }
                if !self
                    .codecs
                    .iter()
                    .any(|codec| matches!(codec, VideoCodec::H264 | VideoCodec::Hevc))
                {
                    return Err(SessionError::new(
                        "decode_codec_unsupported",
                        "Moonlight requires H.264 or HEVC native decode",
                    ));
                }
                Ok(())
            }
            Transport::Vnc { .. } => Ok(()),
            Transport::Hls { .. } | Transport::Native { .. } => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerProfile {
    TvRemote,
    Gamepad,
    Keyboard,
    KeyboardMouse,
    Touch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerAction {
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Confirm,
    Back,
    Menu,
    PlayPause,
    Home,
    Mute,
    PointerMove,
    PointerButton,
    Scroll,
}

pub fn controller_actions(profile: ControllerProfile) -> &'static [ControllerAction] {
    use ControllerAction::*;
    match profile {
        ControllerProfile::TvRemote => &[
            DpadUp, DpadDown, DpadLeft, DpadRight, Confirm, Back, Menu, PlayPause, Home, Mute,
        ],
        ControllerProfile::Gamepad => &[
            DpadUp, DpadDown, DpadLeft, DpadRight, Confirm, Back, Menu, PlayPause, Mute,
        ],
        ControllerProfile::Keyboard => &[
            DpadUp, DpadDown, DpadLeft, DpadRight, Confirm, Back, Menu, PlayPause, Home, Mute,
        ],
        ControllerProfile::KeyboardMouse => &[
            DpadUp,
            DpadDown,
            DpadLeft,
            DpadRight,
            Confirm,
            Back,
            Menu,
            PlayPause,
            Home,
            Mute,
            PointerMove,
            PointerButton,
            Scroll,
        ],
        ControllerProfile::Touch => &[
            DpadUp, DpadDown, DpadLeft, DpadRight, Confirm, Back, PlayPause, Mute,
        ],
    }
}

// ---------------------------------------------------------------------------
// Licence gate
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    /// Canvas is distributed under its proprietary licence.
    Proprietary,
    /// A deliberately GPL-3.0-compatible build.
    Gpl3Compatible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Android,
    MacOs,
    TvOs,
    Ps5,
    Xbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationMode {
    /// Source linked into the app process.
    Linked,
    /// Embedded source/binary at build time but behind a narrow ABI.
    Embedded,
    /// A separately distributed executable speaking a documented protocol.
    ExternalProcess,
    /// The user already installed the vendor/GPL client; Canvas only routes to it.
    UserInstalled,
    /// Canvas speaks a wire protocol without distributing the implementation.
    ProtocolOnly,
    /// Vendor SDK supplied under a separate commercial/NDA licence.
    VendorSdk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseStatus {
    Cleared,
    Unknown,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseEvidence {
    pub status: LicenseStatus,
    /// SPDX expression or a `LicenseRef-*` identifier. Never a URL.
    pub spdx: String,
    /// Short human-readable basis. Not a substitute for the licence text.
    pub basis: String,
    /// Whether a separate-process boundary is actually enforced.
    #[serde(default)]
    pub process_boundary: bool,
    /// Whether the distributor can satisfy the GPL source-offer obligation.
    #[serde(default)]
    pub source_offer: bool,
}

impl LicenseEvidence {
    pub fn validate(&self) -> Result<()> {
        bounded("licence expression", &self.spdx, MAX_TEXT)?;
        bounded("licence basis", &self.basis, MAX_TEXT)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterDescriptor {
    pub id: String,
    pub platform: Platform,
    pub integration: IntegrationMode,
    pub license: LicenseEvidence,
}

impl AdapterDescriptor {
    pub fn validate(&self) -> Result<()> {
        bounded("adapter id", &self.id, MAX_ID)?;
        self.license.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum LicenseGate {
    Cleared { spdx: String, basis: String },
    Denied { code: String, reason: String },
}

impl LicenseGate {
    pub fn is_cleared(&self) -> bool {
        matches!(self, Self::Cleared { .. })
    }
}

fn copyleft_expression(spdx: &str) -> bool {
    let upper = spdx.to_ascii_uppercase();
    upper.contains("GPL-3.0") || upper.contains("GPLV3") || upper.contains("AGPL-3.0")
}

/// The only place that decides whether an adapter may be selected. It fails
/// closed: missing evidence is not permission, and a separate-process claim is
/// believed only when the descriptor says the boundary is enforced.
pub fn license_gate(adapter: &AdapterDescriptor, distribution: Distribution) -> LicenseGate {
    if let Err(error) = adapter.validate() {
        return LicenseGate::Denied {
            code: error.code,
            reason: error.message,
        };
    }
    match adapter.license.status {
        LicenseStatus::Unknown => {
            return LicenseGate::Denied {
                code: "license_unknown".into(),
                reason: "adapter licence evidence is missing or unverified".into(),
            };
        }
        LicenseStatus::Denied => {
            return LicenseGate::Denied {
                code: "license_denied".into(),
                reason: "adapter licence evidence explicitly denies this use".into(),
            };
        }
        LicenseStatus::Cleared => {}
    }
    let spdx = adapter.license.spdx.as_str();
    match adapter.integration {
        IntegrationMode::Linked | IntegrationMode::Embedded => {
            if copyleft_expression(spdx) {
                if distribution != Distribution::Gpl3Compatible || !adapter.license.source_offer {
                    return LicenseGate::Denied {
                        code: "copyleft_linking_denied".into(),
                        reason: format!(
                            "{spdx} may not be linked or embedded in a proprietary Canvas build without a GPL-3.0-compatible distribution and an explicit source offer"
                        ),
                    };
                }
            }
            if spdx.starts_with("LicenseRef-Proprietary")
                && distribution != Distribution::Proprietary
            {
                return LicenseGate::Denied {
                    code: "proprietary_linking_denied".into(),
                    reason: "proprietary adapter code requires a proprietary distribution".into(),
                };
            }
        }
        IntegrationMode::ExternalProcess => {
            if !adapter.license.process_boundary {
                return LicenseGate::Denied {
                    code: "process_boundary_required".into(),
                    reason:
                        "external-process integration must declare an enforced process boundary"
                            .into(),
                };
            }
        }
        IntegrationMode::UserInstalled | IntegrationMode::ProtocolOnly => {}
        IntegrationMode::VendorSdk => {
            if !spdx.starts_with("LicenseRef-") {
                return LicenseGate::Denied {
                    code: "vendor_license_required".into(),
                    reason: "vendor SDK use requires explicit LicenseRef evidence, not an inferred open-source licence".into(),
                };
            }
        }
    }
    LicenseGate::Cleared {
        spdx: adapter.license.spdx.clone(),
        basis: adapter.license.basis.clone(),
    }
}

/// Adapter descriptors that the audit in
/// `docs/audits/session-transport-licensing-20261212.md` discusses. These are
/// policy records, not proof of a deployed integration.
pub fn builtin_adapters() -> Vec<AdapterDescriptor> {
    use IntegrationMode::*;
    use LicenseStatus::*;
    vec![
        AdapterDescriptor {
            id: "firetv-hls-native".into(),
            platform: Platform::Android,
            integration: Linked,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "LicenseRef-Proprietary".into(),
                basis: "first-party Canvas adapter; Android MediaPlayer owns decoding".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "android-moonlight-linked".into(),
            platform: Platform::Android,
            integration: Linked,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "GPL-3.0-only".into(),
                basis: "Moonlight Android and moonlight-common-c are GPL-3.0-only".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "android-moonlight-user-installed".into(),
            platform: Platform::Android,
            integration: UserInstalled,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "GPL-3.0-only".into(),
                basis: "user-installed Moonlight app; Canvas only routes an intent".into(),
                process_boundary: true,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "android-moonlight-external".into(),
            platform: Platform::Android,
            integration: ExternalProcess,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "GPL-3.0-only".into(),
                basis: "separately distributed Moonlight-derived bridge over a documented protocol"
                    .into(),
                process_boundary: true,
                source_offer: true,
            },
        },
        AdapterDescriptor {
            id: "canvas-vnc-private".into(),
            platform: Platform::Android,
            integration: ProtocolOnly,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "LicenseRef-Proprietary".into(),
                basis: "first-party RFB/VNC client over an existing private endpoint".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "tvos-native".into(),
            platform: Platform::TvOs,
            integration: Linked,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "LicenseRef-Proprietary".into(),
                basis: "first-party Canvas tvOS host; VideoToolbox/AVPlayer own decode".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "macos-videotoolbox-native".into(),
            platform: Platform::MacOs,
            integration: Linked,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "LicenseRef-Proprietary".into(),
                basis: "first-party Canvas macOS shell; VideoToolbox owns native decode".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "macos-moonlight-linked".into(),
            platform: Platform::MacOs,
            integration: Linked,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "GPL-3.0-only".into(),
                basis: "Moonlight Qt is GPL-3.0-only; linking it into Canvas is refused".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "macos-moonlight-user-installed".into(),
            platform: Platform::MacOs,
            integration: UserInstalled,
            license: LicenseEvidence {
                status: Cleared,
                spdx: "GPL-3.0-only".into(),
                basis: "user-installed /Applications/Moonlight.app; Canvas only hands off".into(),
                process_boundary: true,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "ps5-remote-play".into(),
            platform: Platform::Ps5,
            integration: VendorSdk,
            license: LicenseEvidence {
                status: Unknown,
                spdx: "LicenseRef-Sony-PS5-SDK".into(),
                basis: "no Sony interactive-entertainment SDK licence evidence is present".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
        AdapterDescriptor {
            id: "xbox-remote-play".into(),
            platform: Platform::Xbox,
            integration: VendorSdk,
            license: LicenseEvidence {
                status: Unknown,
                spdx: "LicenseRef-Microsoft-GDK".into(),
                basis: "no Microsoft GDK/remote-play licence evidence is present".into(),
                process_boundary: false,
                source_offer: false,
            },
        },
    ]
}

// ---------------------------------------------------------------------------
// Session state machine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Resource admitted; a platform launch may be in flight.
    Ready,
    /// At least one display/controller is attached.
    Attached,
    /// Nobody is attached; the resource is retained until lease expiry.
    Detached,
    /// Lease elapsed. Reattach is refused; a new launch is required.
    Expired,
    /// Admission or platform failure. The record is retained for inspection.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachMode {
    DisplayOnly,
    Controller,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub scope: ResourceScope,
    pub transport: Transport,
    pub decode: DecodeProfile,
    pub adapter_id: String,
    pub controllers: Vec<ControllerProfile>,
    #[serde(default)]
    pub lease_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub session_id: String,
    pub generation: u64,
    pub controller: ControllerProfile,
    pub mode: AttachMode,
    #[serde(default)]
    pub takeover: bool,
    #[serde(default)]
    pub observed_controller_epoch: Option<u64>,
    #[serde(default)]
    pub lease_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub session_id: String,
    pub generation: u64,
    #[serde(default)]
    pub binding_id: Option<String>,
    #[serde(default)]
    pub all_controllers: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerBinding {
    pub id: String,
    pub profile: ControllerProfile,
    pub mode: AttachMode,
    pub lease_epoch: u64,
    pub attached_at_ms: u64,
    pub lease_expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionResource {
    pub schema: String,
    pub id: String,
    pub scope: ResourceScope,
    pub transport: Transport,
    pub decode: DecodeProfile,
    pub adapter_id: String,
    pub generation: u64,
    pub lease_epoch: u64,
    pub state: SessionState,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub lease_expires_at_ms: u64,
    pub controllers: Vec<ControllerBinding>,
    #[serde(default)]
    pub allowed_controllers: Vec<ControllerProfile>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub recovered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchReceipt {
    pub created: bool,
    pub session: SessionResource,
    pub license: LicenseGate,
    pub launch_plan: LaunchPlan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchPlan {
    pub package: String,
    pub activity: String,
    pub session_id: String,
    pub generation: u64,
    /// Controller-friendly extras the platform adapter may pass to the app.
    pub intent_extras: BTreeMap<String, String>,
    /// Informational only; this contract does not execute ADB.
    pub transport: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachReceipt {
    pub session: SessionResource,
    pub binding: ControllerBinding,
    pub actions: Vec<ControllerAction>,
    pub license: LicenseGate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachReceipt {
    pub session: SessionResource,
    pub detached: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionProjection {
    pub schema: String,
    pub distribution: Distribution,
    pub sessions: Vec<SessionResource>,
    pub adapters: Vec<AdapterProjection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterProjection {
    pub id: String,
    pub platform: Platform,
    pub integration: IntegrationMode,
    pub license: LicenseGate,
}

#[derive(Debug, Clone)]
pub struct SessionRegistry {
    distribution: Distribution,
    adapters: BTreeMap<String, AdapterDescriptor>,
    sessions: BTreeMap<String, SessionResource>,
    next_id: u64,
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self::new(Distribution::Proprietary, builtin_adapters())
    }
}

impl SessionRegistry {
    pub fn new(distribution: Distribution, adapters: Vec<AdapterDescriptor>) -> Self {
        Self {
            distribution,
            adapters: adapters
                .into_iter()
                .map(|adapter| (adapter.id.clone(), adapter))
                .collect(),
            sessions: BTreeMap::new(),
            next_id: 1,
        }
    }

    pub fn distribution(&self) -> Distribution {
        self.distribution
    }

    pub fn set_distribution(&mut self, distribution: Distribution) {
        self.distribution = distribution;
    }

    pub fn projection(&self, now_ms: u64) -> SessionProjection {
        let mut sessions: Vec<_> = self.sessions.values().cloned().collect();
        for session in &mut sessions {
            if session.lease_expires_at_ms <= now_ms && session.state != SessionState::Failed {
                session.state = SessionState::Expired;
            }
        }
        SessionProjection {
            schema: SCHEMA.into(),
            distribution: self.distribution,
            sessions,
            adapters: self
                .adapters
                .values()
                .map(|adapter| AdapterProjection {
                    id: adapter.id.clone(),
                    platform: adapter.platform,
                    integration: adapter.integration,
                    license: license_gate(adapter, self.distribution),
                })
                .collect(),
        }
    }

    pub fn get(&self, session_id: &str) -> Option<&SessionResource> {
        self.sessions.get(session_id)
    }

    fn expire(&mut self, session_id: &str, now_ms: u64) {
        if let Some(session) = self.sessions.get_mut(session_id)
            && session.lease_expires_at_ms <= now_ms
            && session.state != SessionState::Failed
        {
            session.state = SessionState::Expired;
            session.controllers.clear();
            session.updated_at_ms = now_ms;
        }
    }

    fn lease_ms(requested: Option<u64>) -> Result<u64> {
        let lease = requested.unwrap_or(DEFAULT_LEASE_MS);
        if !(1_000..=MAX_LEASE_MS).contains(&lease) {
            return Err(SessionError::new(
                "invalid_lease",
                format!("lease must be between 1000 and {MAX_LEASE_MS} ms"),
            ));
        }
        Ok(lease)
    }

    pub fn launch(&mut self, request: &LaunchRequest, now_ms: u64) -> Result<LaunchReceipt> {
        if request.schema_version != 1 {
            return Err(SessionError::new(
                "unsupported_schema",
                "launch schema must be version 1",
            ));
        }
        bounded("request id", &request.request_id, MAX_ID)?;
        request.scope.validate()?;
        request.transport.validate()?;
        request.decode.admits(&request.transport)?;
        if request.controllers.is_empty() || request.controllers.len() > MAX_CONTROLLERS {
            return Err(SessionError::new(
                "invalid_controllers",
                format!("declare between 1 and {MAX_CONTROLLERS} controller profiles"),
            ));
        }
        let adapter = self
            .adapters
            .get(&request.adapter_id)
            .ok_or_else(|| SessionError::new("unknown_adapter", "adapter is not registered"))?;
        let gate = license_gate(adapter, self.distribution);
        if !gate.is_cleared() {
            return Err(SessionError::new(
                "license_gate_denied",
                format!(
                    "{} is not admitted: {}",
                    adapter.id,
                    match gate {
                        LicenseGate::Denied { reason, .. } => reason,
                        LicenseGate::Cleared { .. } => String::new(),
                    }
                ),
            ));
        }
        let lease_ms = Self::lease_ms(request.lease_ms)?;

        if let Some(existing) = self
            .sessions
            .values()
            .find(|session| session.scope.same_resource(&request.scope))
        {
            if matches!(existing.state, SessionState::Failed | SessionState::Expired) {
                // Retain the record but allow an explicit new generation.
            } else {
                if existing.transport != request.transport
                    || existing.decode != request.decode
                    || existing.adapter_id != request.adapter_id
                    || existing.allowed_controllers != request.controllers
                {
                    return Err(SessionError::new(
                        "resource_conflict",
                        "resource scope is already admitted with a different transport, decode profile, adapter, or controller set",
                    ));
                }
                return Ok(LaunchReceipt {
                    created: false,
                    session: existing.clone(),
                    license: gate,
                    launch_plan: launch_plan(existing),
                });
            }
        }
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(SessionError::new(
                "too_many_sessions",
                format!("retain at most {MAX_SESSIONS} sessions"),
            ));
        }
        let id = format!("sess-{}", self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let resource = SessionResource {
            schema: SCHEMA.into(),
            id: id.clone(),
            scope: request.scope.clone(),
            transport: request.transport.clone(),
            decode: request.decode.clone(),
            adapter_id: request.adapter_id.clone(),
            generation: 1,
            lease_epoch: 1,
            state: SessionState::Ready,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            lease_expires_at_ms: now_ms.saturating_add(lease_ms),
            controllers: Vec::new(),
            allowed_controllers: request.controllers.clone(),
            last_error: None,
            recovered: false,
        };
        self.sessions.insert(id, resource.clone());
        Ok(LaunchReceipt {
            created: true,
            session: resource.clone(),
            license: gate,
            launch_plan: launch_plan(&resource),
        })
    }

    pub fn attach(&mut self, request: &AttachRequest, now_ms: u64) -> Result<AttachReceipt> {
        if request.schema_version != 1 {
            return Err(SessionError::new(
                "unsupported_schema",
                "attach schema must be version 1",
            ));
        }
        bounded("request id", &request.request_id, MAX_ID)?;
        self.expire(&request.session_id, now_ms);
        let session = self
            .sessions
            .get_mut(&request.session_id)
            .ok_or_else(|| SessionError::new("unknown_session", "session is not declared"))?;
        if session.generation != request.generation {
            return Err(SessionError::new(
                "generation_mismatch",
                "attach generation does not match the authoritative session",
            ));
        }
        if session.state == SessionState::Expired {
            return Err(SessionError::new(
                "session_expired",
                "session lease elapsed; launch a new generation instead of attaching",
            ));
        }
        if session.state == SessionState::Failed {
            return Err(SessionError::new(
                "session_failed",
                "session failed; inspect the retained error and launch a new generation",
            ));
        }
        if !session.allowed_controllers.contains(&request.controller) {
            return Err(SessionError::new(
                "controller_not_allowed",
                "launch did not admit this controller profile",
            ));
        }
        if session.controllers.len() >= MAX_CONTROLLERS {
            return Err(SessionError::new(
                "too_many_attachments",
                format!("at most {MAX_CONTROLLERS} controller/display attachments are admitted"),
            ));
        }
        if request.mode == AttachMode::Controller {
            let active = session
                .controllers
                .iter()
                .find(|binding| binding.mode == AttachMode::Controller)
                .cloned();
            if let Some(active) = active {
                if !request.takeover {
                    return Err(SessionError::new(
                        "controller_busy",
                        format!(
                            "controller lease is held by {} at epoch {}",
                            active.id, active.lease_epoch
                        ),
                    ));
                }
                if request.observed_controller_epoch != Some(active.lease_epoch) {
                    return Err(SessionError::new(
                        "controller_epoch_mismatch",
                        "takeover requires the observed controller lease epoch",
                    ));
                }
                session
                    .controllers
                    .retain(|binding| binding.id != active.id);
            }
        }
        let lease_ms = Self::lease_ms(request.lease_ms)?;
        session.lease_epoch = session.lease_epoch.saturating_add(1);
        let sequence = session.controllers.len() + 1;
        let binding = ControllerBinding {
            id: format!("binding-{sequence}"),
            profile: request.controller,
            mode: request.mode,
            lease_epoch: session.lease_epoch,
            attached_at_ms: now_ms,
            lease_expires_at_ms: now_ms.saturating_add(lease_ms),
        };
        session.controllers.push(binding.clone());
        session.state = SessionState::Attached;
        session.updated_at_ms = now_ms;
        session.lease_expires_at_ms = now_ms.saturating_add(lease_ms);
        let adapter = self.adapters.get(&session.adapter_id);
        let gate = adapter.map_or(
            LicenseGate::Denied {
                code: "unknown_adapter".into(),
                reason: "session adapter is no longer registered".into(),
            },
            |adapter| license_gate(adapter, self.distribution),
        );
        let session = session.clone();
        Ok(AttachReceipt {
            actions: controller_actions(binding.profile).to_vec(),
            session,
            binding,
            license: gate,
        })
    }

    pub fn detach(&mut self, request: &DetachRequest, now_ms: u64) -> Result<DetachReceipt> {
        if request.schema_version != 1 {
            return Err(SessionError::new(
                "unsupported_schema",
                "detach schema must be version 1",
            ));
        }
        bounded("request id", &request.request_id, MAX_ID)?;
        if request.binding_id.is_none() && !request.all_controllers {
            return Err(SessionError::new(
                "detach_target_required",
                "detach requires a binding id or all_controllers=true",
            ));
        }
        self.expire(&request.session_id, now_ms);
        let session = self
            .sessions
            .get_mut(&request.session_id)
            .ok_or_else(|| SessionError::new("unknown_session", "session is not declared"))?;
        if session.generation != request.generation {
            return Err(SessionError::new(
                "generation_mismatch",
                "detach generation does not match the authoritative session",
            ));
        }
        if session.state == SessionState::Expired {
            return Err(SessionError::new(
                "session_expired",
                "session already expired; nothing is attached",
            ));
        }
        let before = session.controllers.len();
        if request.all_controllers {
            session.controllers.clear();
        } else if let Some(binding_id) = &request.binding_id {
            session
                .controllers
                .retain(|binding| &binding.id != binding_id);
        }
        if session.controllers.len() == before {
            return Err(SessionError::new(
                "binding_unknown",
                "no matching controller/display binding was attached",
            ));
        }
        let detached: Vec<String> = if request.all_controllers {
            vec!["all".into()]
        } else {
            request.binding_id.iter().cloned().collect()
        };
        session.lease_epoch = session.lease_epoch.saturating_add(1);
        session.state = if session.controllers.is_empty() {
            SessionState::Detached
        } else {
            SessionState::Attached
        };
        session.updated_at_ms = now_ms;
        session.lease_expires_at_ms = now_ms.saturating_add(DEFAULT_LEASE_MS);
        Ok(DetachReceipt {
            session: session.clone(),
            detached,
        })
    }

    /// Restore admitted records after a process restart without pretending the
    /// old platform session is still live. Callers must attach again.
    pub fn restore_projection(&mut self, projection: SessionProjection, now_ms: u64) -> Result<()> {
        if projection.schema != SCHEMA {
            return Err(SessionError::new(
                "invalid_checkpoint",
                "session projection schema is not recognised",
            ));
        }
        if projection.distribution != self.distribution {
            return Err(SessionError::new(
                "invalid_checkpoint",
                "session projection distribution does not match this build",
            ));
        }
        if projection.sessions.len() > MAX_SESSIONS {
            return Err(SessionError::new(
                "invalid_checkpoint",
                "session projection exceeds the retention bound",
            ));
        }
        let mut sessions = BTreeMap::new();
        for mut session in projection.sessions {
            let prior = session.state;
            session.controllers.clear();
            session.state = match prior {
                SessionState::Expired => SessionState::Expired,
                SessionState::Failed => SessionState::Failed,
                _ => SessionState::Detached,
            };
            session.recovered = true;
            session.updated_at_ms = now_ms;
            if !matches!(session.state, SessionState::Expired | SessionState::Failed) {
                session.lease_expires_at_ms = now_ms.saturating_add(DEFAULT_LEASE_MS);
            }
            sessions.insert(session.id.clone(), session);
        }
        let next = sessions
            .keys()
            .filter_map(|id| id.strip_prefix("sess-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.next_id = next;
        self.sessions = sessions;
        Ok(())
    }
}

fn launch_plan(session: &SessionResource) -> LaunchPlan {
    let mut extras = BTreeMap::new();
    extras.insert("canvas_session_id".into(), session.id.clone());
    extras.insert(
        "canvas_session_generation".into(),
        session.generation.to_string(),
    );
    extras.insert(
        "canvas_session_transport".into(),
        session.transport.kind().into(),
    );
    match &session.transport {
        Transport::Hls { url } => {
            extras.insert("stream_url".into(), url.clone());
        }
        Transport::Vnc { host, port, .. } => {
            extras.insert("canvas_vnc_endpoint".into(), format!("{host}:{port}"));
        }
        Transport::Moonlight { host, app, .. } => {
            extras.insert("canvas_game_host".into(), host.clone());
            extras.insert("canvas_game_app".into(), app.clone());
        }
        Transport::Native { surface } => {
            extras.insert("canvas_native_surface".into(), surface.clone());
        }
    }
    LaunchPlan {
        package: "dev.fpl.canvas.tv".into(),
        activity: "dev.fpl.canvas.TvActivity".into(),
        session_id: session.id.clone(),
        generation: session.generation,
        intent_extras: extras,
        transport: session.transport.kind().into(),
    }
}

/// Native macOS decode declaration. VideoToolbox owns the actual decode; this
/// contract records the capability and never claims a codec was negotiated.
pub fn macos_native_decode() -> DecodeProfile {
    DecodeProfile {
        backend: DecodeBackend::PlatformNative,
        codecs: vec![VideoCodec::H264, VideoCodec::Hevc],
        hardware_required: true,
        low_latency: true,
        max_width: 3840,
        max_height: 2160,
    }
}

/// External Moonlight handoff for macOS. The user-installed app remains the
/// GPL client; Canvas only creates the shared resource record and launch plan.
pub fn macos_moonlight_handoff(host: &str, app: &str) -> Result<LaunchRequest> {
    Ok(LaunchRequest {
        schema_version: 1,
        request_id: "macos-moonlight-handoff".into(),
        scope: ResourceScope {
            desktop_id: "fpl".into(),
            project_id: "studio".into(),
            resource_kind: "game".into(),
            resource_id: format!("moonlight:{host}/{app}"),
            revision: Some(1),
            content_id: None,
        },
        transport: Transport::Moonlight {
            host: host.into(),
            app: app.into(),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
        },
        decode: macos_native_decode(),
        adapter_id: "macos-moonlight-user-installed".into(),
        controllers: vec![ControllerProfile::KeyboardMouse, ControllerProfile::Gamepad],
        lease_ms: Some(120_000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> ResourceScope {
        ResourceScope {
            desktop_id: "fpl".into(),
            project_id: "studio".into(),
            resource_kind: "game".into(),
            resource_id: "rogue-tower".into(),
            revision: Some(3),
            content_id: None,
        }
    }

    fn launch(adapter_id: &str, transport: Transport) -> LaunchRequest {
        LaunchRequest {
            schema_version: 1,
            request_id: "launch-1".into(),
            scope: scope(),
            transport,
            decode: DecodeProfile::default(),
            adapter_id: adapter_id.into(),
            controllers: vec![ControllerProfile::TvRemote, ControllerProfile::Gamepad],
            lease_ms: Some(60_000),
        }
    }

    fn moonlight() -> Transport {
        Transport::Moonlight {
            host: "192.168.2.67".into(),
            app: "Desktop".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
        }
    }

    #[test]
    fn linked_moonlight_is_refused_for_proprietary_distribution() {
        let mut registry = SessionRegistry::default();
        let error = registry
            .launch(&launch("android-moonlight-linked", moonlight()), 1_000)
            .unwrap_err();
        assert_eq!(error.code, "license_gate_denied");
        assert!(
            registry
                .launch(
                    &launch("android-moonlight-user-installed", moonlight()),
                    1_000
                )
                .is_ok()
        );
    }

    #[test]
    fn gpl_build_can_link_only_with_source_offer() {
        let adapters = builtin_adapters();
        let linked = adapters
            .iter()
            .find(|adapter| adapter.id == "android-moonlight-linked")
            .unwrap();
        assert!(license_gate(linked, Distribution::Proprietary).is_cleared() == false);
        assert!(license_gate(linked, Distribution::Gpl3Compatible).is_cleared() == false);
        let mut with_offer = linked.clone();
        with_offer.license.source_offer = true;
        assert!(license_gate(&with_offer, Distribution::Gpl3Compatible).is_cleared());
    }

    #[test]
    fn vendor_adapters_fail_closed_until_evidence_exists() {
        let adapters = builtin_adapters();
        for id in ["ps5-remote-play", "xbox-remote-play"] {
            let adapter = adapters.iter().find(|adapter| adapter.id == id).unwrap();
            assert!(matches!(
                license_gate(adapter, Distribution::Proprietary),
                LicenseGate::Denied { .. }
            ));
        }
        let mut ps5 = adapters
            .iter()
            .find(|adapter| adapter.id == "ps5-remote-play")
            .unwrap()
            .clone();
        ps5.license.status = LicenseStatus::Cleared;
        assert!(license_gate(&ps5, Distribution::Proprietary).is_cleared());
    }

    #[test]
    fn moonlight_requires_native_low_latency_decode() {
        let mut registry = SessionRegistry::default();
        let mut request = launch("android-moonlight-user-installed", moonlight());
        request.decode.backend = DecodeBackend::Software;
        let error = registry.launch(&request, 1_000).unwrap_err();
        assert_eq!(error.code, "native_decode_required");
        request.decode.backend = DecodeBackend::PlatformNative;
        request.decode.hardware_required = false;
        assert_eq!(
            registry.launch(&request, 1_000).unwrap_err().code,
            "native_decode_required"
        );
        request.decode.hardware_required = true;
        request.decode.max_width = 1280;
        assert_eq!(
            registry.launch(&request, 1_000).unwrap_err().code,
            "decode_dimensions_exceeded"
        );
    }

    #[test]
    fn launch_is_idempotent_for_the_same_resource_scope() {
        let mut registry = SessionRegistry::default();
        let first = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                1_000,
            )
            .unwrap();
        assert!(first.created);
        let second = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                2_000,
            )
            .unwrap();
        assert!(!second.created);
        assert_eq!(first.session.id, second.session.id);
    }

    #[test]
    fn same_scope_with_a_different_transport_is_a_conflict() {
        let mut registry = SessionRegistry::default();
        let request = launch(
            "firetv-hls-native",
            Transport::Hls {
                url: "http://192.168.2.67:18089/komo4.m3u8".into(),
            },
        );
        registry.launch(&request, 1_000).unwrap();
        let mut changed = request;
        changed.transport = Transport::Hls {
            url: "http://192.168.2.67:18089/other.m3u8".into(),
        };
        assert_eq!(
            registry.launch(&changed, 2_000).unwrap_err().code,
            "resource_conflict"
        );
    }

    #[test]
    fn controller_lease_is_single_owner_and_epoch_fenced() {
        let mut registry = SessionRegistry::default();
        let launched = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                1_000,
            )
            .unwrap();
        let session_id = launched.session.id.clone();
        let attach = |controller, mode, takeover, epoch| AttachRequest {
            schema_version: 1,
            request_id: "attach".into(),
            session_id: session_id.clone(),
            generation: 1,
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
                2_000,
            )
            .unwrap();
        assert_eq!(display.binding.mode, AttachMode::DisplayOnly);
        let first = registry
            .attach(
                &attach(
                    ControllerProfile::Gamepad,
                    AttachMode::Controller,
                    false,
                    None,
                ),
                3_000,
            )
            .unwrap();
        assert!(first.actions.contains(&ControllerAction::DpadUp));
        assert_eq!(
            registry
                .attach(
                    &attach(
                        ControllerProfile::TvRemote,
                        AttachMode::Controller,
                        false,
                        None
                    ),
                    4_000
                )
                .unwrap_err()
                .code,
            "controller_busy"
        );
        assert_eq!(
            registry
                .attach(
                    &attach(
                        ControllerProfile::TvRemote,
                        AttachMode::Controller,
                        true,
                        Some(999)
                    ),
                    4_000
                )
                .unwrap_err()
                .code,
            "controller_epoch_mismatch"
        );
        let takeover = registry
            .attach(
                &attach(
                    ControllerProfile::TvRemote,
                    AttachMode::Controller,
                    true,
                    Some(first.binding.lease_epoch),
                ),
                5_000,
            )
            .unwrap();
        assert_eq!(takeover.binding.profile, ControllerProfile::TvRemote);
    }

    #[test]
    fn detach_releases_only_named_binding_then_expiry_fails_closed() {
        let mut registry = SessionRegistry::default();
        let launched = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                1_000,
            )
            .unwrap();
        let session_id = launched.session.id.clone();
        let attached = registry
            .attach(
                &AttachRequest {
                    schema_version: 1,
                    request_id: "attach".into(),
                    session_id: session_id.clone(),
                    generation: 1,
                    controller: ControllerProfile::TvRemote,
                    mode: AttachMode::Controller,
                    takeover: false,
                    observed_controller_epoch: None,
                    lease_ms: Some(5_000),
                },
                2_000,
            )
            .unwrap();
        let detached = registry
            .detach(
                &DetachRequest {
                    schema_version: 1,
                    request_id: "detach".into(),
                    session_id: session_id.clone(),
                    generation: 1,
                    binding_id: Some(attached.binding.id.clone()),
                    all_controllers: false,
                },
                3_000,
            )
            .unwrap();
        assert_eq!(detached.session.state, SessionState::Detached);
        assert_eq!(
            registry
                .attach(
                    &AttachRequest {
                        schema_version: 1,
                        request_id: "late".into(),
                        session_id: session_id.clone(),
                        generation: 1,
                        controller: ControllerProfile::TvRemote,
                        mode: AttachMode::DisplayOnly,
                        takeover: false,
                        observed_controller_epoch: None,
                        lease_ms: None,
                    },
                    40_000
                )
                .unwrap_err()
                .code,
            "session_expired"
        );
    }

    #[test]
    fn restore_marks_recovered_sessions_detached_not_live() {
        let mut registry = SessionRegistry::default();
        let launched = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                1_000,
            )
            .unwrap();
        let projection = registry.projection(2_000);
        let mut restored = SessionRegistry::default();
        restored.restore_projection(projection, 3_000).unwrap();
        let session = restored.get(&launched.session.id).unwrap();
        assert_eq!(session.state, SessionState::Detached);
        assert!(session.recovered);
        assert!(session.controllers.is_empty());
    }

    #[test]
    fn endpoints_must_be_private_and_explicit() {
        let mut registry = SessionRegistry::default();
        let mut request = launch(
            "firetv-hls-native",
            Transport::Hls {
                url: "https://example.com/a.m3u8".into(),
            },
        );
        assert_eq!(
            registry.launch(&request, 1_000).unwrap_err().code,
            "invalid_stream_url"
        );
        request.transport = Transport::Hls {
            url: "http://8.8.8.8/a.m3u8".into(),
        };
        assert_eq!(
            registry.launch(&request, 1_000).unwrap_err().code,
            "private_endpoint_required"
        );
        request.transport = Transport::Vnc {
            host: "192.168.2.67".into(),
            port: 5901,
            tls: false,
        };
        assert!(registry.launch(&request, 1_000).is_ok());
    }

    #[test]
    fn restart_does_not_revive_an_expired_or_failed_session() {
        let mut registry = SessionRegistry::default();
        let launched = registry
            .launch(
                &launch(
                    "firetv-hls-native",
                    Transport::Hls {
                        url: "http://192.168.2.67:18089/komo4.m3u8".into(),
                    },
                ),
                1_000,
            )
            .unwrap();
        let projection = registry.projection(99_000);
        assert_eq!(projection.sessions[0].state, SessionState::Expired);
        let mut restored = SessionRegistry::default();
        restored.restore_projection(projection, 100_000).unwrap();
        let session = restored.get(&launched.session.id).unwrap();
        assert_eq!(session.state, SessionState::Expired);
        assert!(session.recovered);
        assert!(
            restored
                .attach(
                    &AttachRequest {
                        schema_version: 1,
                        request_id: "late".into(),
                        session_id: launched.session.id,
                        generation: 1,
                        controller: ControllerProfile::TvRemote,
                        mode: AttachMode::DisplayOnly,
                        takeover: false,
                        observed_controller_epoch: None,
                        lease_ms: None,
                    },
                    100_001
                )
                .is_err()
        );
    }

    #[test]
    fn macos_videotoolbox_and_external_moonlight_handoff_are_explicit() {
        let adapters = builtin_adapters();
        let native = adapters
            .iter()
            .find(|adapter| adapter.id == "macos-videotoolbox-native")
            .unwrap();
        assert!(license_gate(native, Distribution::Proprietary).is_cleared());
        let linked = adapters
            .iter()
            .find(|adapter| adapter.id == "macos-moonlight-linked")
            .unwrap();
        assert!(matches!(
            license_gate(linked, Distribution::Proprietary),
            LicenseGate::Denied { .. }
        ));
        let external = adapters
            .iter()
            .find(|adapter| adapter.id == "macos-moonlight-user-installed")
            .unwrap();
        assert!(license_gate(external, Distribution::Proprietary).is_cleared());
        let request =
            macos_moonlight_handoff("100.80.85.86", "RetroArch 2048 (public domain)").unwrap();
        assert_eq!(request.adapter_id, "macos-moonlight-user-installed");
        assert_eq!(request.decode.backend, DecodeBackend::PlatformNative);
        assert!(
            request
                .controllers
                .contains(&ControllerProfile::KeyboardMouse)
        );
        let receipt = SessionRegistry::default().launch(&request, 1_000).unwrap();
        assert_eq!(receipt.launch_plan.transport, "moonlight");
    }

    #[test]
    fn controller_profiles_are_bounded_and_semantic() {
        assert!(controller_actions(ControllerProfile::TvRemote).contains(&ControllerAction::Home));
        assert!(!controller_actions(ControllerProfile::Touch).contains(&ControllerAction::Home));
    }
}
