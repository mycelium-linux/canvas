//! Desktop Canvas runtime. Portable documents live in `canvas-workspace`.

pub mod backend;
pub mod background_picker;
#[cfg(feature = "lua-scenes")]
pub mod briefing;
pub mod bus;
pub mod chart;
#[cfg(feature = "lua-scenes")]
pub mod chrome_regions;
pub mod compose;
pub mod control;
pub mod display;
pub mod display_layout;
#[cfg(unix)]
pub mod external_surface_binding;
pub mod hud;
pub mod interaction;
pub mod layout_tree;
#[cfg(unix)]
pub mod loopback;
#[cfg(feature = "lua-scenes")]
pub mod lua_module;
#[cfg(feature = "lua-scenes")]
pub mod lua_scene;
pub mod map;
#[cfg(all(feature = "mcp", unix))]
pub mod mcp;
pub mod media;
#[cfg(feature = "lua-scenes")]
pub mod module_bus;
#[cfg(all(unix, feature = "lua-scenes"))]
pub mod native_switcher;
pub mod operational_views;
pub mod performance;
pub mod project_picker;
pub mod project_switcher;
pub mod reconcile;
pub mod runtime_config;
pub mod screensaver;
pub mod shell_dock;
pub mod shell_geometry;
pub mod shell_launcher;
#[cfg(feature = "lua-scenes")]
pub mod shell_presentation;
pub mod spore_catalog;
#[cfg(feature = "lua-scenes")]
pub mod stream_binding;
pub mod stream_contract;
pub mod stream_geometry;
pub mod theme_pack;
pub mod theme_picker;
pub mod view;
pub mod window_cycle;
pub mod workspace_mirror;
pub mod workspace_store;

pub const DESKTOP_BAR_HEIGHT: u32 = fpl_gfx::chrome::BAR_HEIGHT;

/// The same sans family the Android shell resolves (`sans-serif` /
/// `sans-serif-medium`): Roboto, bundled into desktop Canvas so macOS does not
/// fall back to San Francisco and split the shared visual system.
pub const UI_FONT_FAMILY: &str = "Roboto";
pub const UI_FONT: iced::Font = iced::Font::with_name(UI_FONT_FAMILY);

pub use canvas_workspace::*;
