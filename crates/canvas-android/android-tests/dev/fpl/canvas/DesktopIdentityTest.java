package dev.fpl.canvas;

public final class DesktopIdentityTest {
    private static void expect(boolean ok) { if (!ok) throw new AssertionError(); }
    public static void main(String[] args) {
        // Registered desktops (MCP desktops_list 2026-12-20) plus Avery's
        // planned Ohm/Puget tenants.
        expect(DesktopIdentity.normalize("fpl").equals("fpl"));
        expect(DesktopIdentity.normalize("Mycelium").equals("mycelium"));
        expect(DesktopIdentity.normalize("personal").equals("personal"));
        expect(DesktopIdentity.normalize("ohm").equals("ohm"));
        expect(DesktopIdentity.normalize("puget").equals("puget"));
        expect(DesktopIdentity.normalize("puget-audio").equals("puget"));
        expect(DesktopIdentity.normalize("ohm-os").equals("ohm"));
        // "Studio" is a host, never a desktop: legacy values fall back.
        expect(DesktopIdentity.normalize("Studio Desktop").equals("fpl"));
        expect(DesktopIdentity.normalize("studio").equals("fpl"));
        expect(DesktopIdentity.normalize(null).equals("fpl"));
        expect(DesktopIdentity.normalize("").equals("fpl"));
        expect(DesktopIdentity.normalize("nonsense").equals("fpl"));
        expect(DesktopIdentity.barLabel("fpl").equals("FPL DESKTOP"));
        expect(DesktopIdentity.barLabel("puget").equals("PUGET AUDIO DESKTOP"));
        expect(DesktopIdentity.backgroundAsset("ohm", ".png")
            .equals("desktop-backgrounds/ohm.png"));
        expect(DesktopIdentity.backgroundDrawable("mycelium")
            .equals("desktop_mycelium"));
        System.out.println("DesktopIdentityTest ok");
    }
}
