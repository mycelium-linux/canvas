package dev.fpl.canvas;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.Gravity;
import android.view.View;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;
import org.json.JSONObject;

/** Cached, interruptible JARVIS briefing cutscene with ducking and Hysteresis page cues. */
final class BriefingPlayer {
    private static final String TAG = "CanvasBriefing";
    private static final String DEFAULT_MANIFEST = "https://hysteresis.myc/briefing-manifest";
    // Source-local speech gain/duck contract (matches soil:audio/isochrone semantics;
    // FireOS has no Isochrone endpoint, so the platform speech sink is used).
    private static final float FULL_GAIN = 1.0f;
    private static final float DUCK_GAIN = 0.25f;
    private final TvActivity activity;
    private final FrameLayout parent;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final FrameLayout overlay;
    private final WebView web;
    private final TextView errorSurface;
    private final File cacheDir;
    private final File audioDir;
    private final ExecutorService fetchPool = Executors.newFixedThreadPool(3);
    private final AudioManager audioManager;
    private final AudioFocusRequest focusRequest;
    private final Runnable progressTick = new Runnable() {
        @Override public void run() {
            if (!active || paused || player == null || web == null || index < 0) return;
            try {
                int pos = player.getCurrentPosition(), dur = Math.max(1, player.getDuration());
                web.evaluateJavascript("window.__briefingProgress && window.__briefingProgress(" + index + "," + (pos / (double)dur) + ")", null);
            } catch (Exception ignored) {}
            main.postDelayed(this, 200);
        }
    };
    private JSONObject manifest;
    private JSONArray beats = new JSONArray();
    private int index = -1;
    private boolean active;
    private boolean paused;
    private int savedPosition;
    private int priorPage = -1;
    private boolean priorPaused;
    private String pageHtml = "";
    private MediaPlayer player;
    private boolean focusHeld;
    private boolean duckedByOther;
    private float playbackGain = FULL_GAIN;
    private int pageCues;
    private long startMs;

    BriefingPlayer(TvActivity activity, FrameLayout parent) {
        this.activity = activity;
        this.parent = parent;
        cacheDir = new File(activity.getFilesDir(), "briefing-cache");
        audioDir = new File(cacheDir, "audio");
        audioManager = (AudioManager) activity.getSystemService(Context.AUDIO_SERVICE);
        AudioAttributes attrs = new AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build();
        focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
            .setAudioAttributes(attrs)
            .setAcceptsDelayedFocusGain(false)
            .setOnAudioFocusChangeListener(change -> {
                Log.i(TAG, "audio focus change=" + change + " duck=" + (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK || focusHeld));
                if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) {
                    duckedByOther = true;
                    applyGain(DUCK_GAIN, "focus_can_duck");
                } else if (change == AudioManager.AUDIOFOCUS_GAIN) {
                    duckedByOther = false;
                    applyGain(FULL_GAIN, "focus_gain");
                } else if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                    pause();
                }
            })
            .build();
        overlay = new FrameLayout(activity);
        overlay.setBackgroundColor(Color.rgb(5, 10, 16));
        overlay.setVisibility(View.GONE);
        web = new WebView(activity);
        web.setBackgroundColor(Color.rgb(5, 10, 16));
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setDomStorageEnabled(false);
        settings.setDatabaseEnabled(false);
        settings.setGeolocationEnabled(false);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        try { settings.setBlockNetworkLoads(true); } catch (Throwable ignored) {}
        web.setWebViewClient(new WebViewClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                return new WebResourceResponse("text/plain", "utf-8", 403, "Blocked",
                    java.util.Collections.<String,String>emptyMap(),
                    new ByteArrayInputStream("blocked".getBytes(StandardCharsets.UTF_8)));
            }
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) { return true; }
            @Override public void onPageStarted(WebView view, String url, Bitmap favicon) {
                Log.i(TAG, "page started " + url);
            }
            @Override public void onPageFinished(WebView view, String url) {
                if (!active || manifest == null) return;
                Log.i(TAG, "page finished, initializing manifest beats=" + beats.length());
                web.evaluateJavascript("window.__briefingInit && window.__briefingInit(JSON.parse(" + JSONObject.quote(manifest.toString()) + "))", null);
                main.postDelayed(() -> { if (active && !paused) startBeat(0); }, 160);
            }
        });
        overlay.addView(web, new FrameLayout.LayoutParams(-1, -1));
        errorSurface = new TextView(activity);
        errorSurface.setTextColor(Color.parseColor("#ffd6d6"));
        errorSurface.setBackgroundColor(Color.parseColor("#CC461018"));
        errorSurface.setTextSize(22);
        errorSurface.setGravity(Gravity.TOP | Gravity.START);
        errorSurface.setPadding(28, 24, 28, 24);
        errorSurface.setVisibility(View.GONE);
        overlay.addView(errorSurface, new FrameLayout.LayoutParams(-1, -2));
        parent.addView(overlay, new FrameLayout.LayoutParams(-1, -1));
    }

    void play(String manifestUrl) {
        if (active) {
            Log.i(TAG, "play ignored: already active");
            return;
        }
        final String url = manifestUrl == null || manifestUrl.trim().isEmpty() ? DEFAULT_MANIFEST : manifestUrl.trim();
        active = true; paused = false; index = -1; pageCues = 0; startMs = android.os.SystemClock.elapsedRealtime();
        showOverlay();
        errorSurface.setVisibility(View.GONE);
        Log.i(TAG, "start manifest=" + url + " cache_dir=" + cacheDir.getAbsolutePath());
        new Thread(() -> {
            try { prepare(url); }
            catch (Exception error) {
                Log.e(TAG, "prepare failed", error);
                main.post(() -> fail("Briefing failed: " + error.getMessage()));
            }
        }, "canvas-briefing-prepare").start();
    }

    private void showOverlay() {
        overlay.setVisibility(View.VISIBLE);
        overlay.bringToFront();
    }

    private void prepare(String manifestUrl) throws Exception {
        long started = android.os.SystemClock.elapsedRealtime();
        if (!cacheDir.isDirectory() && !cacheDir.mkdirs()) throw new IllegalStateException("cannot create briefing cache");
        String manifestRaw = null;
        try {
            manifestRaw = OverlayTls.fetch(manifestUrl, activity.getFilesDir());
            writeAtomically(new File(cacheDir, "manifest.json"), manifestRaw.getBytes(StandardCharsets.UTF_8));
            Log.i(TAG, "manifest fetched ms=" + (android.os.SystemClock.elapsedRealtime() - started));
        } catch (Exception liveError) {
            File cached = new File(cacheDir, "manifest.json");
            if (cached.isFile()) {
                manifestRaw = readText(cached);
                Log.w(TAG, "manifest live fetch failed, using local cache: " + liveError.getMessage());
            } else {
                throw new IllegalStateException("manifest unavailable: " + liveError.getMessage());
            }
        }
        JSONObject parsed = new JSONObject(manifestRaw);
        JSONArray beatList = parsed.optJSONArray("beats");
        if (beatList == null || beatList.length() == 0) throw new IllegalStateException("manifest has no beats");
        String html = null;
        try {
            html = OverlayTls.fetch("https://hysteresis.myc/briefing", activity.getFilesDir());
            writeAtomically(new File(cacheDir, "briefing.html"), html.getBytes(StandardCharsets.UTF_8));
        } catch (Exception liveError) {
            File cached = new File(cacheDir, "briefing.html");
            if (cached.isFile()) html = readText(cached);
            else html = readAsset("briefing.html");
            Log.w(TAG, "briefing page live fetch failed, using local fallback: " + liveError.getMessage());
        }
        pageHtml = html;
        // Pre-generate/download cached TTS segments into local CAS before any cue.
        if (!audioDir.isDirectory() && !audioDir.mkdirs()) throw new IllegalStateException("cannot create audio cache");
        List<JSONObject> audioJobs = new ArrayList<>();
        for (int i = 0; i < beatList.length(); i++) {
            JSONObject beat = beatList.optJSONObject(i);
            JSONObject audio = beat == null ? null : beat.optJSONObject("audio");
            if (audio != null) audioJobs.add(audio);
        }
        CountDownLatch latch = new CountDownLatch(audioJobs.size());
        AtomicReference<Exception> failure = new AtomicReference<>();
        for (JSONObject audio : audioJobs) {
            fetchPool.execute(() -> {
                try { ensureAudio(audio); }
                catch (Exception error) { failure.compareAndSet(null, error); }
                finally { latch.countDown(); }
            });
        }
        latch.await(120, TimeUnit.SECONDS);
        if (failure.get() != null) throw failure.get();
        long total = android.os.SystemClock.elapsedRealtime() - started;
        Log.i(TAG, "preload complete beats=" + beatList.length() + " audio_segments=" + audioJobs.size()
            + " total_ms=" + total + " network_ready=true");
        final String finalHtml = pageHtml;
        main.post(() -> {
            if (!active) return;
            try {
                manifest = parsed; beats = beatList;
                priorPage = activity.briefingCurrentPage();
                priorPaused = activity.briefingPauseRotation();
                Log.i(TAG, "begin prior_page=" + priorPage + " prior_rotation_paused=" + priorPaused);
                requestDuckFocus();
                web.loadDataWithBaseURL("https://briefing.local/", finalHtml, "text/html", "utf-8", null);
            } catch (Exception error) {
                Log.e(TAG, "start failed", error);
                fail("Briefing failed: " + error.getMessage());
            }
        });
    }

    private void ensureAudio(JSONObject audio) throws Exception {
        String sha = audio.optString("sha256", "");
        String url = audio.optString("url", "");
        if (url.startsWith("/")) url = "https://hysteresis.myc" + url;
        if (sha.isEmpty() || url.isEmpty()) throw new IllegalStateException("audio segment missing sha/url");
        File target = new File(audioDir, sha + ".mp3");
        if (target.isFile() && target.length() > 0) {
            Log.i(TAG, "audio cache hit sha=" + sha.substring(0, Math.min(12, sha.length())) + " bytes=" + target.length());
            return;
        }
        long started = android.os.SystemClock.elapsedRealtime();
        byte[] bytes = OverlayTls.fetchBytes(url, activity.getFilesDir());
        String actual = sha256(bytes);
        if (!actual.equalsIgnoreCase(sha)) throw new IllegalStateException("audio sha mismatch expected=" + sha + " actual=" + actual);
        writeAtomically(target, bytes);
        Log.i(TAG, "audio cached sha=" + sha.substring(0, Math.min(12, sha.length())) + " bytes=" + bytes.length
            + " ms=" + (android.os.SystemClock.elapsedRealtime() - started));
    }

    private void applyGain(float gain, String reason) {
        playbackGain = gain;
        if (player != null) {
            try { player.setVolume(gain, gain); }
            catch (Exception error) { Log.w(TAG, "audio gain apply failed gain=" + gain, error); }
        }
        Log.i(TAG, "audio gain=" + gain + " reason=" + reason + " ducked=" + duckedByOther
            + " contract=soil:audio/isochrone-source-local");
    }

    private void requestDuckFocus() {
        if (audioManager == null || focusHeld) return;
        int result = audioManager.requestAudioFocus(focusRequest);
        focusHeld = result == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        Log.i(TAG, "audio focus request=TRANSIENT_MAY_DUCK result=" + result + " duck=" + focusHeld);
    }

    private void releaseDuckFocus() {
        if (audioManager == null || !focusHeld) return;
        audioManager.abandonAudioFocusRequest(focusRequest);
        focusHeld = false;
        Log.i(TAG, "audio focus abandoned duck=false");
    }

    private void startBeat(int i) {
        if (!active) return;
        if (i < 0 || i >= beats.length()) { finish(); return; }
        index = i;
        JSONObject beat = beats.optJSONObject(i);
        if (beat == null) { startBeat(i + 1); return; }
        int pageIndex = beat.optInt("page_index", -1);
        if (pageIndex >= 0) {
            long cueStarted = android.os.SystemClock.elapsedRealtime();
            activity.briefingSelectPage(pageIndex);
            pageCues++;
            Log.i(TAG, "cue beat=" + i + " id=" + beat.optString("id") + " page_index=" + pageIndex
                + " cue_ms=" + (android.os.SystemClock.elapsedRealtime() - cueStarted));
        }
        // refreshWorkspace adds new tile views; keep the cutscene above them.
        showOverlay();
        web.evaluateJavascript("window.__briefingBeat && window.__briefingBeat(" + i + ")", null);
        JSONObject audio = beat.optJSONObject("audio");
        String sha = audio == null ? "" : audio.optString("sha256", "");
        File file = new File(audioDir, sha + ".mp3");
        if (!file.isFile() || file.length() == 0) {
            fail("Briefing audio missing for beat " + i + " (" + sha + ")");
            return;
        }
        try {
            if (player != null) { try { player.release(); } catch (Exception ignored) {} player = null; }
            player = new MediaPlayer();
            player.setAudioStreamType(AudioManager.STREAM_MUSIC);
            player.setDataSource(file.getAbsolutePath());
            final int beatIndex = i;
            player.setOnPreparedListener(mp -> {
                if (!active || paused || index != beatIndex) return;
                playbackGain = duckedByOther ? DUCK_GAIN : FULL_GAIN;
                try { mp.setVolume(playbackGain, playbackGain); } catch (Exception ignored) {}
                mp.start();
                int streamVolume = audioManager == null ? -1 : audioManager.getStreamVolume(AudioManager.STREAM_MUSIC);
                int streamMax = audioManager == null ? -1 : audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
                Log.i(TAG, "audio start beat=" + beatIndex + " sha=" + sha.substring(0, Math.min(12, sha.length()))
                    + " bytes=" + file.length() + " duration_ms=" + mp.getDuration()
                    + " cached=true duck=" + focusHeld + " audio_session=" + mp.getAudioSessionId()
                    + " sink=android-media(soil:audio/isochrone unavailable on FireOS)"
                    + " gain=" + playbackGain + " duck_gain=" + DUCK_GAIN + " ducked=" + duckedByOther
                    + " stream_volume=" + streamVolume + "/" + streamMax);
                main.removeCallbacks(progressTick);
                main.post(progressTick);
            });
            player.setOnCompletionListener(mp -> {
                int dur = 0;
                try { dur = mp.getDuration(); } catch (Exception ignored) {}
                Log.i(TAG, "audio complete beat=" + beatIndex + " duration_ms=" + dur);
                main.removeCallbacks(progressTick);
                if (!active) return;
                main.postDelayed(() -> { if (active && !paused) startBeat(beatIndex + 1); }, 120);
            });
            player.setOnErrorListener((mp, what, extra) -> {
                Log.e(TAG, "audio error beat=" + beatIndex + " what=" + what + " extra=" + extra);
                fail("Briefing audio error: what=" + what + " extra=" + extra);
                return true;
            });
            player.prepareAsync();
        } catch (Exception error) {
            Log.e(TAG, "audio setup failed beat=" + i, error);
            fail("Briefing audio setup failed: " + error.getMessage());
        }
    }

    void pause() {
        if (!active && overlay.getVisibility() != View.VISIBLE) return;
        if (paused) return;
        paused = true;
        if (player != null && player.isPlaying()) {
            savedPosition = player.getCurrentPosition();
            player.pause();
        }
        main.removeCallbacks(progressTick);
        if (web != null) web.evaluateJavascript("window.__briefingPause && window.__briefingPause(true)", null);
        Log.i(TAG, "pause beat=" + index + " position_ms=" + savedPosition);
    }

    void resume() {
        if (!active || !paused) return;
        paused = false;
        if (player != null) {
            try { player.seekTo(savedPosition); player.start(); } catch (Exception error) { Log.w(TAG, "resume seek failed", error); }
        }
        if (web != null) web.evaluateJavascript("window.__briefingPause && window.__briefingPause(false)", null);
        main.post(progressTick);
        Log.i(TAG, "resume beat=" + index + " position_ms=" + savedPosition);
    }

    void cancel() {
        Log.i(TAG, "cancel active=" + active + " beat=" + index + " cues=" + pageCues
            + " elapsed_ms=" + (startMs == 0 ? 0 : android.os.SystemClock.elapsedRealtime() - startMs));
        stopAndRestore();
    }

    private void finish() {
        long elapsed = android.os.SystemClock.elapsedRealtime() - startMs;
        Log.i(TAG, "done beats=" + beats.length() + " cues=" + pageCues + " elapsed_ms=" + elapsed);
        if (web != null) web.evaluateJavascript("window.__briefingComplete && window.__briefingComplete()", null);
        main.postDelayed(this::stopAndRestore, 650);
    }

    private void stopAndRestore() {
        main.removeCallbacks(progressTick);
        active = false; paused = false; duckedByOther = false; playbackGain = FULL_GAIN;
        if (player != null) { try { player.stop(); } catch (Exception ignored) {} try { player.release(); } catch (Exception ignored) {} player = null; }
        releaseDuckFocus();
        if (priorPage >= 0) {
            activity.briefingRestorePage(priorPage, priorPaused);
            Log.i(TAG, "restored page=" + priorPage + " rotation_paused=" + priorPaused);
            priorPage = -1;
        }
        overlay.setVisibility(View.GONE);
        errorSurface.setVisibility(View.GONE);
    }

    private void fail(String message) {
        Log.e(TAG, "error " + message);
        main.removeCallbacks(progressTick);
        if (player != null) { try { player.release(); } catch (Exception ignored) {} player = null; }
        releaseDuckFocus();
        showOverlay();
        errorSurface.setText(message);
        errorSurface.setVisibility(View.VISIBLE);
        if (web != null) web.evaluateJavascript("window.__briefingError && window.__briefingError(" + JSONObject.quote(message) + ")", null);
        active = false; paused = true;
    }

    private static String readText(File file) throws Exception {
        return new String(readBytes(file), StandardCharsets.UTF_8);
    }
    private static byte[] readBytes(File file) throws Exception {
        try (FileInputStream input = new FileInputStream(file);
             java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192]; int count;
            while ((count = input.read(buffer)) > 0) output.write(buffer, 0, count);
            return output.toByteArray();
        }
    }
    private String readAsset(String name) throws Exception {
        try (java.io.InputStream input = activity.getAssets().open(name);
             java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192]; int count;
            while ((count = input.read(buffer)) > 0) output.write(buffer, 0, count);
            return output.toString("UTF-8");
        }
    }
    private static void writeAtomically(File target, byte[] bytes) throws Exception {
        File dir = target.getParentFile();
        if (dir != null && !dir.isDirectory() && !dir.mkdirs()) throw new IllegalStateException("cannot create " + dir);
        File temp = new File(target.getParentFile(), target.getName() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(temp)) { out.write(bytes); }
        if (target.exists() && !target.delete()) throw new IllegalStateException("cannot replace " + target);
        if (!temp.renameTo(target)) throw new IllegalStateException("cannot rename " + temp + " -> " + target);
    }
    private static String sha256(byte[] bytes) throws Exception {
        byte[] digest = MessageDigest.getInstance("SHA-256").digest(bytes);
        StringBuilder hex = new StringBuilder();
        for (byte b : digest) hex.append(String.format("%02x", b & 0xff));
        return hex.toString();
    }
}
