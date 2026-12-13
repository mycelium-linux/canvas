package dev.fpl.canvas;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.os.FileObserver;
import android.view.KeyEvent;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.File;
import java.io.FileInputStream;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.util.Locale;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import org.json.JSONObject;

/**
 * Native Soil surface presenter for a dynamically activated Spore image.
 *
 * <p>The activation record lives in the app-private {@code files/spore} directory. It is written
 * by the authorized, token-gated Canvas control path (or ADB {@code run-as}) from a Loam image
 * artifact; it is never reachable from the network. Changing the record's module or revision
 * reloads the image without rebuilding or reinstalling the APK.
 *
 * <p>The native runtime owns the {@code soil:surface} extent, the frame generation and the ordered
 * normalized key queue. This view only maps Android key codes to the contract's keys and paints the
 * returned RGBA frame. No Hysteresis policy is implemented here.
 */
final class SoilSurface extends FrameLayout {
    private static final int SURFACE_WIDTH = 128;
    private static final int SURFACE_HEIGHT = 128;
    private static final long FRAME_INTERVAL_MS = 250;
    private static final long ACTIVATION_POLL_MS = 500;
    private static final int RECONNECT_FAILURES = 3;

    static {
        System.loadLibrary("soil_android");
    }

    private static native long nativeCreate(int width, int height);
    private static native long nativeCreateSurface(int width, int height, String imagePath);
    private static native int[] nativePresent(long handle);
    private static native boolean nativeInputGeneration(long handle, int key, long generation);
    private static native long nativeGeneration(long handle);
    private static native String nativeDebug(long handle);
    private static native void nativeDestroy(long handle);

    private final Context context;
    private final ImageView image;
    private final TextView status;
    private final ScheduledExecutorService executor;
    private final File sporeDir;
    private final File activation;
    private final Object activationGate = new Object();

    private volatile long handle;
    private volatile long generation;
    private volatile boolean active = true;
    private volatile boolean disposed;
    private volatile String policyRevision = "";
    private volatile String moduleName = "";
    private volatile String error = "";
    private int presentFailures;
    private ScheduledFuture<?> frameTask;
    private FileObserver observer;

    SoilSurface(Context context, JSONObject palette, String title) {
        super(context);
        this.context = context;
        int background = color(palette, "background", "#101010");
        setBackgroundColor(background);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setContentDescription(title + ". Soil Spore surface. D-pad navigates.");
        image = new ImageView(context);
        image.setScaleType(ImageView.ScaleType.FIT_CENTER);
        image.setBackgroundColor(background);
        addView(image, new LayoutParams(-1, -1));
        status = new TextView(context);
        status.setText("Soil · Spore · activating");
        status.setTextSize(16f);
        status.setTextColor(color(palette, "text_muted", "#b8b8b8"));
        status.setGravity(android.view.Gravity.CENTER);
        status.setBackgroundColor(Color.argb(160, 0, 0, 0));
        LayoutParams statusBounds = new LayoutParams(-2, -2, android.view.Gravity.BOTTOM | android.view.Gravity.CENTER_HORIZONTAL);
        statusBounds.bottomMargin = 18;
        addView(status, statusBounds);
        sporeDir = new File(context.getFilesDir(), "spore");
        activation = new File(sporeDir, "active.json");
        //noinspection ResultOfMethodCallIgnored
        sporeDir.mkdirs();
        executor = Executors.newSingleThreadScheduledExecutor(runnable -> {
            Thread thread = new Thread(runnable, "canvas-soil-spore");
            thread.setDaemon(true);
            return thread;
        });
        observer = new FileObserver(sporeDir.getAbsolutePath(), FileObserver.CLOSE_WRITE | FileObserver.MOVED_TO | FileObserver.CREATE) {
            @Override public void onEvent(int event, String path) {
                if (path == null || path.equals("active.json")) executor.execute(SoilSurface.this::reloadIfNeeded);
            }
        };
        observer.startWatching();
        executor.execute(this::reloadIfNeeded);
        frameTask = executor.scheduleAtFixedRate(this::tick, 0, FRAME_INTERVAL_MS, TimeUnit.MILLISECONDS);
        executor.scheduleAtFixedRate(this::reloadIfNeeded, ACTIVATION_POLL_MS, ACTIVATION_POLL_MS, TimeUnit.MILLISECONDS);
    }

    private static int color(JSONObject palette, String key, String fallback) {
        try {
            return Color.parseColor(palette.getString(key));
        } catch (Exception ignored) {
            return Color.parseColor(fallback);
        }
    }

    private static int keyFor(int keyCode) {
        if (keyCode == KeyEvent.KEYCODE_DPAD_UP) return 1;
        if (keyCode == KeyEvent.KEYCODE_DPAD_DOWN) return 2;
        if (keyCode == KeyEvent.KEYCODE_DPAD_LEFT) return 3;
        if (keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) return 4;
        if (keyCode == KeyEvent.KEYCODE_DPAD_CENTER || keyCode == KeyEvent.KEYCODE_ENTER
            || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER) return 5;
        if (keyCode == KeyEvent.KEYCODE_BACK || keyCode == KeyEvent.KEYCODE_ESCAPE) return 6;
        if (keyCode == KeyEvent.KEYCODE_HOME || keyCode == KeyEvent.KEYCODE_MOVE_HOME) return 7;
        return 0;
    }

    /** Poll the app-private activation record and hot-swap the image on a revision change. */
    private void reloadIfNeeded() {
        if (disposed) return;
        synchronized (activationGate) {
            try {
                if (!activation.isFile()) {
                    // Removing the activation record is the explicit rollback path. Restore the
                    // embedded Canvas guest instead of leaving the last dynamic image installed.
                    if (handle == 0 || !moduleName.isEmpty()) {
                        long nextHandle = nativeCreate(SURFACE_WIDTH, SURFACE_HEIGHT);
                        if (nextHandle == 0) throw new IllegalStateException("embedded Canvas activation returned no handle");
                        long previous = handle;
                        handle = nextHandle;
                        generation = nativeGeneration(nextHandle);
                        moduleName = "";
                        policyRevision = "";
                        presentFailures = 0;
                        error = "";
                        if (previous != 0) nativeDestroy(previous);
                        updateLabel("embedded Canvas guest", "");
                        presentOnce();
                    }
                    return;
                }
                String raw = new String(java.nio.file.Files.readAllBytes(activation.toPath()), java.nio.charset.StandardCharsets.UTF_8);
                JSONObject spec = new JSONObject(raw);
                String nextModule = spec.optString("module", "").trim();
                String nextRevision = spec.optString("revision", spec.optString("generation", "")).trim();
                if (nextModule.equals(moduleName) && nextRevision.equals(policyRevision)) return;
                File imageFile = resolveModule(nextModule);
                if (imageFile != null) verifyDigest(imageFile, spec.optString("sha256", "").trim());
                long nextHandle = imageFile == null ? nativeCreate(SURFACE_WIDTH, SURFACE_HEIGHT)
                    : nativeCreateSurface(SURFACE_WIDTH, SURFACE_HEIGHT, imageFile.getAbsolutePath());
                if (nextHandle == 0) throw new IllegalStateException("native surface activation returned no handle");
                // Create first, then swap. A failed activation never destroys the last good
                // surface, so the previous image remains usable as the rollback target.
                long previous = handle;
                handle = nextHandle;
                generation = nativeGeneration(nextHandle);
                moduleName = nextModule;
                policyRevision = nextRevision;
                presentFailures = 0;
                error = "";
                if (previous != 0) nativeDestroy(previous);
                updateLabel(nextModule.isEmpty() ? "embedded Canvas guest" : nextModule, nextRevision);
                presentOnce();
            } catch (Exception failure) {
                error = failure.getMessage() == null ? failure.toString() : failure.getMessage();
                android.util.Log.e("CanvasSoil", "Spore activation failed", failure);
                if (handle == 0) {
                    try {
                        handle = nativeCreate(SURFACE_WIDTH, SURFACE_HEIGHT);
                        generation = nativeGeneration(handle);
                        updateLabel("embedded Canvas guest", "");
                    } catch (Exception fallbackFailure) {
                        android.util.Log.e("CanvasSoil", "Embedded Canvas fallback failed", fallbackFailure);
                    }
                }
                post(() -> {
                    status.setText("Soil activation failed: " + error);
                    status.setVisibility(VISIBLE);
                });
            }
        }
    }

    private static void verifyDigest(File file, String expected) throws Exception {
        if (expected.isEmpty()) return;
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        try (FileInputStream input = new FileInputStream(file)) {
            byte[] buffer = new byte[16 * 1024];
            int count;
            while ((count = input.read(buffer)) > 0) digest.update(buffer, 0, count);
        }
        StringBuilder actual = new StringBuilder();
        for (byte value : digest.digest()) actual.append(String.format(Locale.ROOT, "%02x", value));
        if (!actual.toString().equals(expected.toLowerCase(Locale.ROOT))) {
            throw new IllegalStateException("activation module digest does not match the Loam artifact");
        }
    }

    private File resolveModule(String name) throws Exception {
        if (name.isEmpty()) return null;
        if (name.contains("/") || name.contains("\\") || name.equals("..") || name.startsWith(".")) {
            throw new IllegalArgumentException("activation module must be a plain file name");
        }
        if (!name.endsWith(".wasm") && !name.endsWith(".wat")) {
            throw new IllegalArgumentException("activation module must be a wasm image");
        }
        File file = new File(sporeDir, name).getCanonicalFile();
        if (!file.getPath().startsWith(sporeDir.getCanonicalPath() + File.separator)) {
            throw new IllegalArgumentException("activation module escaped the Spore directory");
        }
        if (!file.isFile()) throw new IllegalStateException("activation module missing: " + name);
        return file;
    }

    private void updateLabel(String module, String revision) {
        final String text = "Soil · Spore" + (revision.isEmpty() ? "" : " · " + revision) + " · " + module;
        post(() -> {
            status.setText(text);
            status.setVisibility(VISIBLE);
        });
    }

    private void tick() {
        if (disposed || !active || handle == 0) return;
        try {
            presentOnce();
            presentFailures = 0;
        } catch (Exception failure) {
            error = failure.getMessage() == null ? failure.toString() : failure.getMessage();
            android.util.Log.e("CanvasSoil", "Spore present failed", failure);
            presentFailures++;
            if (presentFailures >= RECONNECT_FAILURES) {
                presentFailures = 0;
                reconnect();
            } else {
                post(() -> {
                    status.setText("Soil present failed: " + error);
                    status.setVisibility(VISIBLE);
                });
            }
        }
    }

    /** Recreate the active surface after repeated frame failures, without rebuilding the APK. */
    private void reconnect() {
        if (disposed) return;
        synchronized (activationGate) {
            try {
                long previous = handle;
                handle = 0;
                generation = 0;
                moduleName = "";
                policyRevision = "";
                if (previous != 0) nativeDestroy(previous);
                android.util.Log.i("CanvasSoil", "reconnecting Soil surface");
                reloadIfNeeded();
            } catch (Exception failure) {
                android.util.Log.e("CanvasSoil", "Spore reconnect failed", failure);
            }
        }
    }

    private void presentOnce() {
        long current = handle;
        if (current == 0) return;
        int[] argb = nativePresent(current);
        if (argb == null) throw new IllegalStateException("native surface returned no frame");
        generation = nativeGeneration(current);
        int side = (int) Math.round(Math.sqrt(argb.length));
        if (side * side != argb.length) throw new IllegalStateException("native surface returned an unexpected extent");
        Bitmap bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(toBytes(argb)));
        post(() -> {
            if (!disposed) {
                image.setImageBitmap(bitmap);
                if (!error.isEmpty()) status.setVisibility(GONE);
            }
        });
    }

    private static byte[] toBytes(int[] pixels) {
        ByteBuffer buffer = ByteBuffer.allocate(pixels.length * 4);
        for (int pixel : pixels) buffer.putInt(pixel);
        return buffer.array();
    }

    private void input(int key) {
        if (disposed) return;
        executor.execute(() -> {
            long current = handle;
            if (current == 0) return;
            try {
                long expected = generation;
                if (nativeInputGeneration(current, key, expected)) {
                    generation = nativeGeneration(current);
                    presentOnce();
                    String debug = nativeDebug(current);
                    android.util.Log.i("CanvasSoil", "input key=" + key + " generation=" + generation + " " + debug);
                } else {
                    android.util.Log.w("CanvasSoil", "input refused as stale key=" + key + " generation=" + expected);
                }
            } catch (Exception failure) {
                android.util.Log.e("CanvasSoil", "Spore input failed", failure);
            }
        });
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        int key = keyFor(event.getKeyCode());
        if (key == 0) return super.dispatchKeyEvent(event);
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            // D-pad repeat matches remote navigation; Select/Back/Home are single-shot.
            if (event.getRepeatCount() == 0 || key <= 4) input(key);
        }
        return true;
    }

    void setActive(boolean active) {
        this.active = active;
    }

    void dispose() {
        disposed = true;
        if (observer != null) observer.stopWatching();
        if (frameTask != null) frameTask.cancel(true);
        executor.shutdownNow();
        synchronized (activationGate) {
            long current = handle;
            handle = 0;
            if (current != 0) nativeDestroy(current);
        }
    }
}
