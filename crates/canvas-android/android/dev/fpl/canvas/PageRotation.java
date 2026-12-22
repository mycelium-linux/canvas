package dev.fpl.canvas;

/** Monotonic presentation timing only. The shared endpoint owns page state. */
final class PageRotation {
    private String workspace = "";
    private long next;
    private boolean paused;

    boolean enter(String id, long now, int interval) {
        if (workspace.equals(id)) return false;
        workspace = id;
        paused = false;
        defer(now, interval);
        return true;
    }

    void defer(long now, int interval) { next = now + Math.max(5000, interval); }

    boolean paused() { return paused; }

    /** Explicit remote/control resume (also clears a stuck paused kiosk). */
    void setPaused(boolean value, long now, int interval) {
        if (paused == value) return;
        paused = value;
        if (!paused) defer(now, interval);
    }

    boolean togglePause(long now, int interval) {
        if (paused) {
            paused = false;
            defer(now, interval);
        } else {
            paused = true;
        }
        return paused;
    }

    int due(long now, int interval, int additionalPages, int current) {
        if (paused || interval < 5000 || interval > 300000 || additionalPages < 1 || now < next) return -1;
        defer(now, interval);
        return (current + 1) % (additionalPages + 1);
    }

    /** Caller-driven D-pad/media override: switch immediately and restart the dwell. */
    int step(long now, int interval, int additionalPages, int current, int direction) {
        if (interval < 5000 || interval > 300000 || additionalPages < 1) return -1;
        int count = additionalPages + 1;
        int delta = direction < 0 ? -1 : 1;
        defer(now, interval);
        return ((current + delta) % count + count) % count;
    }
}
