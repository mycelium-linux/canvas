package dev.fpl.canvas;

import java.util.Locale;

/**
 * Desktop identity for the Canvas shell.
 *
 * A desktop is a tenant (a company or a life), not a host. "Studio" is the
 * Mac Studio host the TV workspace was authored on; it is not a registered
 * desktop (MCP desktops_list, 2026-12-20: fpl, mycelium, personal) and must
 * never be shown as one. Avery's desktops are FPL, Mycelium, Ohm, and Puget
 * Audio, plus personal. Ohm and Puget are not registered yet, so selecting
 * them changes identity/background only; it grants no data access.
 *
 * Backgrounds live in VFS, not in the APK (Avery, 2026-12-20): canonical
 * brand assets are ingested to {@code vfs://fpl/brand/} (FPL logo SVG path +
 * font versions) and per-desktop backgrounds to
 * {@code vfs://fpl/canvas/backgrounds/<id>.png}, fetched over the overlay
 * from hysteresis.myc and cached on device. Packaged assets / drawables /
 * Undergrowth remain offline fallbacks only.
 */
final class DesktopIdentity {
    static final String DEFAULT_ID = "mycelium";
    static final String[] IDS = {"fpl", "mycelium", "ohm", "puget", "personal"};

    private DesktopIdentity() {}

    /** Normalize any configured/persisted value to a known desktop id. */
    static String normalize(String raw) {
        if (raw == null) return DEFAULT_ID;
        String id = raw.trim().toLowerCase(Locale.US).replace('_', '-');
        // Legacy host label, not a desktop: fall back to the default tenant.
        if (id.equals("studio") || id.equals("studio-desktop") || id.equals("mac-studio")) {
            return DEFAULT_ID;
        }
        if (id.equals("puget-audio")) return "puget";
        if (id.equals("ohm-os") || id.equals("ohmos")) return "ohm";
        for (String known : IDS) {
            if (known.equals(id)) return id;
        }
        return DEFAULT_ID;
    }

    static boolean isKnown(String raw) {
        if (raw == null) return false;
        String id = raw.trim().toLowerCase(Locale.US);
        for (String known : IDS) {
            if (known.equals(id)) return true;
        }
        return false;
    }

    static String label(String id) {
        switch (normalize(id)) {
            case "mycelium": return "Mycelium";
            case "ohm": return "Ohm";
            case "puget": return "Puget Audio";
            case "personal": return "Personal";
            default: return "FPL";
        }
    }

    /** Top-bar identity, e.g. "FPL DESKTOP". Never a host name. */
    static String barLabel(String id) {
        return label(id).toUpperCase(Locale.US) + " DESKTOP";
    }

    static String backgroundAsset(String id, String extension) {
        return "desktop-backgrounds/" + normalize(id) + extension;
    }

    static String backgroundDrawable(String id) {
        return "desktop_" + normalize(id);
    }

    /** Canonical VFS path for this desktop's background image. */
    static String backgroundVfsPath(String id) {
        String normalized = normalize(id);
        // Puget treeline at puget.png was rejected (Avery, 2026-12-20);
        // VFS writes are create-only, so the pointer moves to the
        // replacement mixing-desk image instead of overwriting in place.
        if (normalized.equals("puget")) {
            return "canvas/backgrounds/puget-mixing-desk.png";
        }
        return "canvas/backgrounds/" + normalized + ".png";
    }

    /** Overlay URL serving the VFS background (hysteresis VFS route). */
    static String backgroundVfsUrl(String id) {
        return "https://hysteresis.myc/vfs/fpl/" + backgroundVfsPath(id);
    }
}
