package dev.fpl.canvas;

import android.util.Log;

/** JNI boundary for the userspace iroh-tun overlay join (canvas_overlay.so). */
public final class OverlayBridge {
    private static final String TAG = "CanvasOverlay";
    private static final boolean LOADED;
    static {
        boolean loaded = false;
        try {
            System.loadLibrary("canvas_overlay");
            loaded = true;
        } catch (Throwable error) {
            Log.e(TAG, "native overlay library unavailable; Mu refresh will fail closed", error);
        }
        LOADED = loaded;
    }
    private OverlayBridge() {}

    static boolean available() { return LOADED; }

    /** Guarded host wrappers: a missing/broken native library must never crash the shell. */
    static String status() {
        if (!LOADED) return "{\"ok\":false,\"error\":\"native overlay library unavailable\"}";
        try {
            String raw = nativeStatus();
            return raw == null || raw.isEmpty() ? "{}" : raw;
        } catch (Throwable error) {
            Log.w(TAG, "nativeStatus failed", error);
            return "{\"ok\":false,\"error\":\"native overlay status failed\"}";
        }
    }
    static String info(String secret) throws Exception {
        if (!LOADED) throw new IllegalStateException("native overlay library unavailable");
        return nativeInfo(secret);
    }
    static String start(int fd, String configJson) throws Exception {
        if (!LOADED) throw new IllegalStateException("native overlay library unavailable");
        return nativeStart(fd, configJson);
    }
    static String stop() {
        if (!LOADED) return "unavailable";
        try { return nativeStop(); } catch (Throwable error) {
            Log.w(TAG, "nativeStop failed", error);
            return "error";
        }
    }

    public static native String nativeInfo(String secretHex);
    public static native String nativeStart(int fd, String configJson);
    public static native String nativeStop();
    public static native String nativeStatus();
    public static boolean protectFd(int fd) { return OverlayVpnService.protectFd(fd); }
}
