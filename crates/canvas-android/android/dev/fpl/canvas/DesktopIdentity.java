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
 * Background convention, keyed by desktop id: packaged asset
 * {@code assets/desktop-backgrounds/<id>.png} (or .jpg), else drawable
 * {@code desktop_<id>}, else the bundled Undergrowth theme wallpaper.
 */
final class DesktopIdentity {
    static final String DEFAULT_ID = "fpl";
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
}
