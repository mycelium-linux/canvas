package dev.fpl.canvas;

public final class PageRotationTest {
    private static void expect(boolean ok) { if (!ok) throw new AssertionError(); }
    public static void main(String[] args) {
        PageRotation r = new PageRotation();
        expect(r.enter("lathe", 0, 5000));
        expect(r.due(4999, 5000, 2, 0) == -1);
        expect(r.due(5000, 5000, 2, 0) == 1);
        expect(r.due(10000, 5000, 2, 1) == 2);
        expect(r.due(15000, 5000, 2, 2) == 0);
        expect(r.due(30000, 0, 2, 0) == -1);
        expect(r.due(30000, 4999, 2, 0) == -1);
        expect(r.due(30000, 300001, 2, 0) == -1);
        expect(r.due(30000, 5000, 0, 0) == -1);
        expect(!r.enter("lathe", 16000, 5000));
        r.defer(19000, 5000);
        expect(r.due(23999, 5000, 2, 0) == -1);
        expect(r.due(24000, 5000, 2, 0) == 1);
        expect(r.enter("other", 25000, 5000));
        expect(r.due(29999, 5000, 2, 1) == -1);
        expect(r.due(30000, 5000, 2, 1) == 2);
        expect(r.enter("slow", 31000, 15000));
        expect(r.due(45999, 15000, 2, 0) == -1);
        expect(r.due(46000, 15000, 2, 0) == 1);
        r.defer(47000, 15000);
        expect(r.due(61999, 15000, 2, 1) == -1);
        expect(r.due(62000, 15000, 2, 1) == 2);
        // Kiosk pause/resume and D-pad/media override.
        expect(!r.paused());
        expect(r.step(1000, 12000, 4, 0, 1) == 1);
        expect(r.due(12999, 12000, 4, 1) == -1);
        expect(r.due(13000, 12000, 4, 1) == 2);
        expect(r.togglePause(14000, 12000));
        expect(r.paused());
        expect(r.due(30000, 12000, 4, 2) == -1);
        expect(!r.togglePause(30000, 12000));
        expect(!r.paused());
        expect(r.due(41999, 12000, 4, 2) == -1);
        expect(r.due(42000, 12000, 4, 2) == 3);
        expect(r.step(43000, 12000, 4, 0, -1) == 4);
        expect(r.step(44000, 9000, 4, 4, 1) == 0);
        expect(r.enter("reset", 45000, 12000));
        expect(!r.paused());
        expect(r.due(56999, 12000, 4, 0) == -1);
        expect(r.due(57000, 12000, 4, 0) == 1);
        System.out.println("Page rotation boundary, wrap, disable, manual defer, pause/resume, override, slow cadence and workspace reset passed");
    }
}
