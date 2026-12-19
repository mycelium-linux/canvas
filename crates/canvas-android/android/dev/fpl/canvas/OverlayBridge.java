package dev.fpl.canvas;

/** JNI boundary for the userspace iroh-tun overlay join (canvas_overlay.so). */
public final class OverlayBridge {
    static { System.loadLibrary("canvas_overlay"); }
    private OverlayBridge() {}
    public static native String nativeInfo(String secretHex);
    public static native String nativeStart(int fd, String configJson);
    public static native String nativeStop();
    public static native String nativeStatus();
    public static boolean protectFd(int fd) { return OverlayVpnService.protectFd(fd); }
}
