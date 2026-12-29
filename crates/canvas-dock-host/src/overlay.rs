//! Tile overlay NSView (U59a, macOS): CAMetalLayer-backed wgpu
//! surface composited above the Mu WKWebView at the intent rect,
//! IOSurface NV12 import, stats corner mark, honest error/stale
//! state, and key/mouse forwarding to the tile's stdin.
//!
//! Chrome reference: RetroArch shelf / Colosseum carousel calm —
//! one small cyan stats line on black, no ribbon chrome. Tokens:
//! cyan #22d3ee on black (Jarvis HUD), never white.
//!
//! Lifecycle: hidden until a moonlight launch or soil show intent
//! with a rect for this screen (NV12 and BGRA frames respectively;
//! one tile hub-wide, replacement kills the previous child).
//! Selector show keeps the overlay hidden (the
//! selector engine's --windowed-host presents itself, unchanged).
//! Esc hides the tile and cancels the tile process; it never exits
//! fullscreen and never leaves DockCanvas. Focus stays with the
//! DockCanvas window; the overlay only becomes first responder
//! inside that window while visible.

use crate::present::{BgraSink, Nv12Sink, Plane};
use crate::tile::{self, TileHub, TileKind};
use objc2::rc::Retained;
use objc2::{declare_class, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::{NSColor, NSEvent, NSFont, NSTextAlignment, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::CAMetalLayer;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

// ---- IOSurface FFI (frame import by id from the tile process) ----
#[link(name = "IOSurface", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceLookup(id: u32) -> *mut c_void;
    fn IOSurfaceLock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetPlaneCount(surface: *mut c_void) -> usize;
    fn IOSurfaceGetWidth(surface: *mut c_void) -> usize;
    fn IOSurfaceGetHeight(surface: *mut c_void) -> usize;
    fn IOSurfaceGetBaseAddressOfPlane(surface: *mut c_void, plane: usize) -> *mut c_void;
    fn IOSurfaceGetBytesPerRowOfPlane(surface: *mut c_void, plane: usize) -> usize;
    fn IOSurfaceGetPixelFormat(surface: *mut c_void) -> u32;
    fn CFRelease(cf: *const c_void);
}

const IOSURFACE_LOCK_READ_ONLY: u32 = 1;
/// 'BGRA' fourcc: single-plane 32-bit BGRA (Soil tile frames).
const IOSURFACE_PIXEL_FORMAT_BGRA: u32 = 0x4247_5241;
/// Frame stale threshold: honest dark state past this, no fake frame.
const STALE_MS: u128 = 2000;

struct Inner {
    // Kept alive for the surface's lifetime.
    _instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    surface: wgpu::Surface<'static>,
    sink: Nv12Sink,
    /// BGRA sink for Soil tile frames, created lazily on the same
    /// device/queue as `sink` at the first BGRA frame.
    bgra: Option<BgraSink>,
    config: wgpu::SurfaceConfiguration,
}

pub struct Ivars {
    hub: Arc<TileHub>,
    screen: String,
    layer: RefCell<Option<Retained<CAMetalLayer>>>,
    stats_label: RefCell<Option<Retained<NSTextField>>>,
    error_label: RefCell<Option<Retained<NSTextField>>>,
    inner: RefCell<Option<Inner>>,
    was_visible: Cell<bool>,
    shown_at: Cell<Option<Instant>>,
    black_drawn: Cell<bool>,
    last_stats_text: RefCell<String>,
    last_mouse: Cell<Option<(f64, f64)>>,
    /// Last presented frame size: mouse deltas/positions scale to
    /// this, not a hardcoded stream size. Moonlight nominal until
    /// the first frame lands.
    last_frame_size: Cell<(u32, u32)>,
}

declare_class!(
    pub struct TileView;

    unsafe impl ClassType for TileView {
        type Super = NSView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "CanvasTileView";
    }

    impl DeclaredClass for TileView {
        type Ivars = Ivars;
    }

    unsafe impl TileView {
        #[method(acceptsFirstResponder)]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        // Flipped: label/mouse coordinates are top-left origin,
        // matching Mu-page rects and stream pixel space.
        #[method(isFlipped)]
        fn is_flipped(&self) -> bool {
            true
        }

        #[method(tick:)]
        fn tick(&self, _timer: &objc2_foundation::NSTimer) {
            self.on_tick();
        }

        #[method(keyDown:)]
        fn key_down(&self, event: &NSEvent) {
            self.on_key(event, true);
        }

        #[method(keyUp:)]
        fn key_up(&self, event: &NSEvent) {
            self.on_key(event, false);
        }

        #[method(mouseMoved:)]
        fn mouse_moved(&self, event: &NSEvent) {
            self.on_mouse(event, "move", 0);
        }

        #[method(mouseDragged:)]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.on_mouse(event, "move", 1);
        }

        #[method(mouseDown:)]
        fn mouse_down(&self, event: &NSEvent) {
            self.grab_focus();
            self.on_mouse(event, "down", 1);
        }

        #[method(mouseUp:)]
        fn mouse_up(&self, event: &NSEvent) {
            self.on_mouse(event, "up", 1);
        }

        #[method(rightMouseDown:)]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.grab_focus();
            self.on_mouse(event, "down", 3);
        }

        #[method(rightMouseUp:)]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.on_mouse(event, "up", 3);
        }

        #[method(otherMouseDown:)]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.grab_focus();
            self.on_mouse(event, "down", 2);
        }

        #[method(otherMouseUp:)]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.on_mouse(event, "up", 2);
        }

        #[method(scrollWheel:)]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.on_scroll(event);
        }
    }
);

fn cyan() -> Retained<NSColor> {
        unsafe {
    // Token: cyan #22d3ee (Jarvis HUD) on black.
    NSColor::colorWithSRGBRed_green_blue_alpha(0x22 as f64 / 255.0, 0xD3 as f64 / 255.0, 0xEE as f64 / 255.0, 1.0)
        }
    }

fn make_label(mtm: MainThreadMarker, size: f64, align: NSTextAlignment) -> Retained<NSTextField> {
        unsafe {
    let label: Retained<NSTextField> = NSTextField::initWithFrame(
        mtm.alloc(),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 20.0)),
    );
    label.setEditable(false);
    label.setSelectable(false);
    label.setBezeled(false);
    label.setBordered(false);
    label.setDrawsBackground(true);
    label.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.82)));
    label.setTextColor(Some(&cyan()));
    label.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        size,
        objc2_app_kit::NSFontWeightRegular,
    )));
    label.setAlignment(align);
    label.setHidden(true);
    label
        }
    }

impl TileView {
    pub fn new(
        mtm: MainThreadMarker,
        hub: Arc<TileHub>,
        screen: String,
        frame: NSRect,
    ) -> Retained<Self> {
        unsafe {
        let this = mtm.alloc::<Self>().set_ivars(Ivars {
            hub,
            screen,
            layer: RefCell::new(None),
            stats_label: RefCell::new(None),
            error_label: RefCell::new(None),
            inner: RefCell::new(None),
            was_visible: Cell::new(false),
            shown_at: Cell::new(None),
            black_drawn: Cell::new(false),
            last_stats_text: RefCell::new(String::new()),
            last_mouse: Cell::new(None),
            last_frame_size: Cell::new((1920, 1080)),
        });
        let view: Retained<Self> = unsafe { objc2::msg_send_id![super(this), initWithFrame: frame] };
        // CAMetalLayer backing: wgpu surface is created lazily on
        // first show so hidden overlays cost no GPU device.
        let layer: Retained<CAMetalLayer> = unsafe {
            let cls = objc2::runtime::AnyClass::get("CAMetalLayer").expect("CAMetalLayer class");
            objc2::msg_send_id![cls, new]
        };
        layer.setOpaque(true);
        view.setWantsLayer(true);
        view.setLayer(Some(&layer));
        *view.ivars().layer.borrow_mut() = Some(layer);
        view.setHidden(true);
        // Stats corner mark + honest error label, above the metal layer.
        let stats = make_label(mtm, 11.0, NSTextAlignment::Right);
        view.addSubview(&stats);
        *view.ivars().stats_label.borrow_mut() = Some(stats);
        let error = make_label(mtm, 15.0, NSTextAlignment::Center);
        error.setWantsLayer(true);
        if let Some(el) = error.layer() {
            el.setCornerRadius(12.0);
            el.setBorderWidth(1.0);
            let cg: *const c_void = objc2::msg_send![&*cyan(), CGColor];
            let _: () = objc2::msg_send![&*el, setBorderColor: cg];
        }
        view.addSubview(&error);
        *view.ivars().error_label.borrow_mut() = Some(error);
        // Mouse-move tracking over the visible rect.
        unsafe {
            let options = objc2_app_kit::NSTrackingAreaOptions::NSTrackingMouseMoved
                | objc2_app_kit::NSTrackingAreaOptions::NSTrackingActiveInKeyWindow
                | objc2_app_kit::NSTrackingAreaOptions::NSTrackingInVisibleRect;
            let owner: &objc2::runtime::AnyObject =
                &*(Retained::as_ptr(&view) as *const objc2::runtime::AnyObject);
            let area = objc2_app_kit::NSTrackingArea::initWithRect_options_owner_userInfo(
                mtm.alloc(),
                view.bounds(),
                options,
                Some(owner),
                None,
            );
            view.addTrackingArea(&area);
        }
        // 60 Hz main-thread tick: drain frame slot, show/hide,
        // stale/error state. Never blocks the intent server.
        unsafe {
            let timer: Retained<objc2_foundation::NSTimer> = objc2::msg_send_id![
                objc2_foundation::NSTimer::class(),
                scheduledTimerWithTimeInterval: 1.0f64 / 60.0,
                target: &*view,
                selector: sel!(tick:),
                userInfo: std::ptr::null::<objc2_foundation::NSObject>(),
                repeats: true
            ];
            std::mem::forget(timer);
        }
        view
            }
    }

    fn grab_focus(&self) {
        unsafe {
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self));
        }
            }
    }

    fn tile_kind(&self) -> Option<TileKind> {
        let st = self.ivars().hub.state.lock().unwrap();
        if st.visible && st.screen == self.ivars().screen {
            st.kind
        } else {
            None
        }
    }

    fn tile_active(&self) -> bool {
        matches!(self.tile_kind(), Some(TileKind::Moonlight | TileKind::Soil))
    }

    fn on_key(&self, event: &NSEvent, down: bool) {
        unsafe {
        if !self.tile_active() {
            return;
        }
        let code = event.keyCode();
        // Esc: hide tile + cancel tile process. Consumed here, so it
        // never exits fullscreen or leaves DockCanvas.
        if code == 53 {
            if down {
                self.ivars().hub.cancel();
                self.setHidden(true);
                self.ivars().was_visible.set(false);
                eprintln!("canvas-mu-host tile: Esc -> cancel {}", self.ivars().screen);
            }
            return;
        }
        let mods = tile::modifiers_to_moonlight(event.modifierFlags().bits() as u64);
        match self.tile_kind() {
            Some(TileKind::Soil) => {
                if let Some(key) = tile::mac_keycode_to_key_name(code) {
                    // Typed text rides along for single printable keys
                    // so guest text fields see characters, not just
                    // key names. The soil side reads it optionally.
                    self.ivars()
                        .hub
                        .send_input(&tile::soil_key_input_json(key, down, mods));
                }
            }
            _ => {
                if let Some(vk) = tile::mac_keycode_to_vk(code) {
                    self.ivars()
                        .hub
                        .send_input(&tile::key_input_json(vk, down, mods));
                }
            }
        }
            }
    }

    fn on_mouse(&self, event: &NSEvent, action: &str, button: u8) {
        unsafe {
        if !self.tile_active() {
            return;
        }
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        let b = self.bounds();
        let x = p.x.clamp(0.0, b.size.width);
        let y = p.y.clamp(0.0, b.size.height);
        let (dx, dy) = match self.ivars().last_mouse.get() {
            Some((lx, ly)) => (x - lx, y - ly),
            None => (0.0, 0.0),
        };
        self.ivars().last_mouse.set(Some((x, y)));
        // Scale rect points to the last presented frame's pixels
        // (1200x1920 portrait for Weeper, stream size for Moonlight)
        // — never a hardcoded 1920x1080.
        let (fw, fh) = self.ivars().last_frame_size.get();
        let sx = if b.size.width > 0.0 { fw as f64 / b.size.width } else { 1.0 };
        let sy = if b.size.height > 0.0 { fh as f64 / b.size.height } else { 1.0 };
        match self.tile_kind() {
            // Soil guests take absolute surface-pixel positions.
            Some(TileKind::Soil) => self.ivars().hub.send_input(&tile::soil_mouse_input_json(
                action,
                x * sx,
                y * sy,
                button,
            )),
            _ => self.ivars().hub.send_input(&tile::mouse_input_json(
                action,
                dx * sx,
                dy * sy,
                b.size.width,
                b.size.height,
                button,
            )),
        }
            }
    }

    fn on_scroll(&self, event: &NSEvent) {
        unsafe {
        // Scroll is a Soil-guest input; Moonlight tiles ignore it.
        if self.tile_kind() != Some(TileKind::Soil) {
            return;
        }
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        let b = self.bounds();
        let (fw, fh) = self.ivars().last_frame_size.get();
        let sx = if b.size.width > 0.0 { fw as f64 / b.size.width } else { 1.0 };
        let sy = if b.size.height > 0.0 { fh as f64 / b.size.height } else { 1.0 };
        // NSEvent deltaY is positive scrolling up (towards earlier
        // content), matching soil InputEvent::Scrolled lines.
        let lines = event.deltaY();
        if lines != 0.0 {
            self.ivars().hub.send_input(&tile::soil_scroll_input_json(
                p.x.clamp(0.0, b.size.width) * sx,
                p.y.clamp(0.0, b.size.height) * sy,
                lines,
            ));
        }
            }
    }

    fn ensure_inner(&self, width_px: u32, height_px: u32) -> Result<(), String> {
        if self.ivars().inner.borrow().is_some() {
            return Ok(());
        }
        let layer = self
            .ivars()
            .layer
            .borrow()
            .clone()
            .ok_or("tile layer missing")?;
        let instance = wgpu::Instance::default();
        // SAFETY: layer is retained by the view + ivars for the
        // overlay's lifetime; surface is dropped with Inner.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(
                Retained::as_ptr(&layer) as *mut c_void,
            ))
        }
        .map_err(|e| format!("wgpu surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            },
        ))
        .map_err(|e| format!("wgpu adapter: {e}"))?;
        let caps = surface.get_capabilities(&adapter);
        let format = if caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm) {
            wgpu::TextureFormat::Bgra8Unorm
        } else {
            *caps.formats.first().ok_or("surface has no formats")?
        };
        let sink = Nv12Sink::new_for_surface(&instance, &surface, format)
            .map_err(|e| format!("wgpu device: {e}"))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width_px.max(1),
            height: height_px.max(1),
            present_mode: if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
                wgpu::PresentMode::Mailbox
            } else {
                wgpu::PresentMode::Fifo
            },
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Opaque),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(sink.device(), &config);
        *self.ivars().inner.borrow_mut() = Some(Inner {
            _instance: instance,
            adapter,
            surface,
            sink,
            bgra: None,
            config,
        });
        eprintln!("canvas-mu-host tile: wgpu surface ready {}", self.ivars().screen);
        Ok(())
    }

    fn present_black(&self) {
        let mut inner_ref = self.ivars().inner.borrow_mut();
        let Some(inner) = inner_ref.as_mut() else { return };
        if let Ok(frame) = inner.surface.get_current_texture() {
            let view = frame.texture.create_view(&Default::default());
            inner.sink.draw_black(&view);
            frame.present();
        }
    }

    /// Import one IOSurface frame and present it. Errors are honest
    /// strings for the overlay error label, never a fake frame.
    fn present_frame(&self, msg: &tile::FrameMsg) -> Result<(), String> {
        if msg.format != "nv12" && msg.format != "bgra" {
            return Err(format!("unsupported frame format {}", msg.format));
        }
        // SAFETY: id comes from the supervised tile over loopback;
        // lookup retains, we lock read-only, copy planes out via
        // wgpu upload while locked, then unlock + release.
        unsafe {
            let surf = IOSurfaceLookup(msg.iosurface_id);
            if surf.is_null() {
                return Err(format!("IOSurface {} not found", msg.iosurface_id));
            }
            let result = (|| {
                let planes = IOSurfaceGetPlaneCount(surf);
                if msg.format == "nv12" && planes < 2 {
                    return Err("IOSurface is not bi-planar NV12".to_string());
                }
                if msg.format == "bgra" {
                    // Single-plane: plane count is 0 (non-planar) or 1
                    // depending on creation properties; bi-planar is
                    // a format lie and is refused.
                    if planes > 1 {
                        return Err("BGRA IOSurface is multi-planar".to_string());
                    }
                    let pf = IOSurfaceGetPixelFormat(surf);
                    if pf != IOSURFACE_PIXEL_FORMAT_BGRA {
                        return Err(format!("IOSurface pixel format {pf:#010x} is not BGRA"));
                    }
                }
                let (sw, sh) = (IOSurfaceGetWidth(surf) as u32, IOSurfaceGetHeight(surf) as u32);
                if sw == 0 || sh == 0 {
                    return Err("IOSurface has zero size".to_string());
                }
                if IOSurfaceLock(surf, IOSURFACE_LOCK_READ_ONLY, std::ptr::null_mut()) != 0 {
                    return Err("IOSurfaceLock failed".to_string());
                }
                let r = (|| {
                    let mut inner_ref = self.ivars().inner.borrow_mut();
                    let inner = inner_ref.as_mut().ok_or("wgpu surface not ready")?;
                    if msg.format == "bgra" {
                        let stride = {
                            let s = IOSurfaceGetBytesPerRowOfPlane(surf, 0);
                            if s == 0 { sw as usize * 4 } else { s }
                        };
                        let base = IOSurfaceGetBaseAddressOfPlane(surf, 0) as *const u8;
                        if base.is_null() {
                            return Err("IOSurface plane base is null".to_string());
                        }
                        let data = std::slice::from_raw_parts(base, stride * sh as usize);
                        if inner.bgra.is_none() {
                            inner.bgra = Some(BgraSink::new(
                                inner.sink.device().clone(),
                                inner.sink.queue().clone(),
                                inner.config.format,
                                sw,
                                sh,
                            ));
                        }
                        inner.bgra.as_mut().unwrap().upload(
                            msg.number,
                            msg.host_latency_ms,
                            sw,
                            sh,
                            &Plane { data, stride },
                        );
                    } else {
                        let y_stride = IOSurfaceGetBytesPerRowOfPlane(surf, 0);
                        let uv_stride = IOSurfaceGetBytesPerRowOfPlane(surf, 1);
                        let y_base = IOSurfaceGetBaseAddressOfPlane(surf, 0) as *const u8;
                        let uv_base = IOSurfaceGetBaseAddressOfPlane(surf, 1) as *const u8;
                        if y_base.is_null() || uv_base.is_null() {
                            return Err("IOSurface plane base is null".to_string());
                        }
                        let y = std::slice::from_raw_parts(y_base, y_stride * sh as usize);
                        let uv = std::slice::from_raw_parts(uv_base, uv_stride * (sh as usize / 2));
                        inner.sink.upload(
                            msg.number,
                            msg.host_latency_ms,
                            sw,
                            sh,
                            &[
                                Plane { data: y, stride: y_stride },
                                Plane { data: uv, stride: uv_stride },
                            ],
                        );
                    }
                    match inner.surface.get_current_texture() {
                        Ok(frame) => {
                            let view = frame.texture.create_view(&Default::default());
                            if msg.format == "bgra" {
                                inner.bgra.as_ref().unwrap().draw_to(&view);
                            } else {
                                inner.sink.draw_to(&view);
                            }
                            frame.present();
                            self.ivars().last_frame_size.set((sw, sh));
                            Ok(())
                        }
                        Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                            let (w, h) = (inner.config.width, inner.config.height);
                            inner.surface.configure(inner.sink.device(), &inner.config);
                            eprintln!("canvas-mu-host tile: surface reconfigured {w}x{h}");
                            Ok(())
                        }
                        Err(e) => Err(format!("surface frame: {e}")),
                    }
                })();
                IOSurfaceUnlock(surf, IOSURFACE_LOCK_READ_ONLY, std::ptr::null_mut());
                r
            })();
            CFRelease(surf);
            result
        }
    }

    fn set_error(&self, text: Option<&str>) {
        unsafe {
        if let Some(label) = self.ivars().error_label.borrow().as_ref() {
            match text {
                Some(t) => {
                    let b = self.bounds();
                    label.setFrame(NSRect::new(
                        NSPoint::new(40.0, (b.size.height / 2.0 - 32.0).max(8.0)),
                        NSSize::new((b.size.width - 80.0).max(120.0), 64.0),
                    ));
                    label.setStringValue(&NSString::from_str(t));
                    label.setHidden(false);
                }
                None => label.setHidden(true),
            }
        }
            }
    }

    fn on_tick(&self) {
        unsafe {
        let hub = &self.ivars().hub;
        let st = hub.state.lock().unwrap().clone();
        let active = st.visible
            && matches!(st.kind, Some(TileKind::Moonlight | TileKind::Soil))
            && st.screen == self.ivars().screen;
        if !active {
            if !self.isHidden() {
                self.setHidden(true);
            }
            self.ivars().was_visible.set(false);
            self.ivars().shown_at.set(None);
            return;
        }
        let Some(rect) = st.rect else { return };
        // Mu rect: CSS px, top-left origin. Container is bottom-left.
        let container_h = self
            .superview()
            .map(|s| s.bounds().size.height)
            .unwrap_or(rect.y + rect.h);
        let frame = NSRect::new(
            NSPoint::new(rect.x, container_h - rect.y - rect.h),
            NSSize::new(rect.w, rect.h),
        );
        if self.frame() != frame {
            self.setFrame(frame);
        }
        let scale = self
            .window()
            .map(|w| w.backingScaleFactor())
            .unwrap_or(2.0);
        if let Some(layer) = self.ivars().layer.borrow().as_ref() {
            layer.setContentsScale(scale);
        }
        let (px_w, px_h) = (
            (rect.w * scale).round().max(1.0) as u32,
            (rect.h * scale).round().max(1.0) as u32,
        );
        if let Err(e) = self.ensure_inner(px_w, px_h) {
            self.setHidden(false);
            self.set_error(Some(&format!("Tile unavailable — {e}\nEsc to return")));
            return;
        }
        // Surface resize follows the rect.
        {
            let mut inner_ref = self.ivars().inner.borrow_mut();
            if let Some(inner) = inner_ref.as_mut() {
                if inner.config.width != px_w || inner.config.height != px_h {
                    inner.config.width = px_w;
                    inner.config.height = px_h;
                    inner.surface.configure(inner.sink.device(), &inner.config);
                    self.ivars().black_drawn.set(false);
                }
                let _ = &inner.adapter;
            }
        }
        if !self.ivars().was_visible.get() {
            self.ivars().was_visible.set(true);
            self.ivars().shown_at.set(Some(Instant::now()));
            self.ivars().black_drawn.set(false);
            self.setHidden(false);
            self.present_black();
            self.ivars().black_drawn.set(true);
            self.grab_focus();
            eprintln!(
                "canvas-mu-host tile: overlay shown {} rect=({},{},{}x{}) app={:?}",
                self.ivars().screen,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                st.app
            );
        }
        self.setHidden(false);

        // Honest error state (missing binary / spawn failure).
        if let Some(err) = &st.error {
            if !self.ivars().black_drawn.get() {
                self.present_black();
                self.ivars().black_drawn.set(true);
            }
            self.set_error(Some(&format!("Tile unavailable — {err}\nEsc to return")));
            if let Some(l) = self.ivars().stats_label.borrow().as_ref() {
                l.setHidden(true);
            }
            return;
        }

        // Drain newest frame (drop-oldest already applied in hub).
        let mut presented = false;
        if let Some(msg) = hub.take_frame() {
            if msg.screen.is_empty() || msg.screen == self.ivars().screen {
                match self.present_frame(&msg) {
                    Ok(()) => {
                        presented = true;
                        self.ivars().black_drawn.set(false);
                        self.set_error(None);
                    }
                    Err(e) => {
                        eprintln!("canvas-mu-host tile: frame {} failed: {e}", msg.number);
                        self.set_error(Some(&format!("Tile frame error — {e}\nEsc to return")));
                    }
                }
            }
        }

        // Stale: no frame for >2s (or none since show) = dark +
        // waiting mark, never the last frame frozen as if live.
        let age = hub.frame_age_ms();
        let since_show = self
            .ivars()
            .shown_at
            .get()
            .map(|t| t.elapsed().as_millis())
            .unwrap_or(0);
        let stale = match age {
            Some(a) => a > STALE_MS,
            None => since_show > STALE_MS,
        };
        if stale && !presented {
            if !self.ivars().black_drawn.get() {
                self.present_black();
                self.ivars().black_drawn.set(true);
            }
            self.set_error(Some("Waiting for tile frames…\nEsc to return"));
        } else if presented {
            self.set_error(None);
        }

        // Stats corner mark: fps + host latency, small cyan on black.
        let (sink_fps, sink_lat) = {
            let inner_ref = self.ivars().inner.borrow();
            inner_ref
                .as_ref()
                .map(|i| match (&i.bgra, st.kind) {
                    (Some(bgra), Some(TileKind::Soil)) => {
                        (bgra.fps(), bgra.stats.last_host_latency_ms)
                    }
                    _ => (i.sink.fps(), i.sink.stats.last_host_latency_ms),
                })
                .unwrap_or((0.0, 0.0))
        };
        let hub_stats = *hub.stats.lock().unwrap();
        let fps = if sink_fps > 0.0 { sink_fps } else { hub_stats.fps };
        let lat = if sink_lat > 0.0 {
            sink_lat
        } else {
            hub_stats.host_latency_ms
        };
        if let Some(label) = self.ivars().stats_label.borrow().as_ref() {
            if fps > 0.0 || lat > 0.0 {
                let text = format!("{fps:.0} fps · {lat:.1} ms host");
                let b = self.bounds();
                label.setFrame(NSRect::new(
                    NSPoint::new((b.size.width - 198.0).max(8.0), (b.size.height - 30.0).max(8.0)),
                    NSSize::new(190.0, 18.0),
                ));
                if *self.ivars().last_stats_text.borrow() != text {
                    label.setStringValue(&NSString::from_str(&text));
                    *self.ivars().last_stats_text.borrow_mut() = text;
                }
                label.setHidden(false);
            } else {
                label.setHidden(true);
            }
        }
            }
    }
}
