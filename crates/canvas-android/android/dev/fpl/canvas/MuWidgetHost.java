package dev.fpl.canvas;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Color;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * One isolated per-widget tile/iframe for {@code canvas.mu_surface@1}.
 *
 * <p>Each widget is its own WebView whose HTML/program comes from the live
 * {@code /mu-widget} document on {@code hysteresis.myc} over the host's
 * verified overlay + anycast DNS + mTLS device identity. A per-tile last-good
 * payload and the shared immutable page/program are cached in app-private
 * storage so rotation renders immediately from cache, marked STALE, while a
 * parallel live refresh runs in the background. The page has no network/file/
 * shell access; the host delivers only this widget's typed revision.
 */
@SuppressLint("SetJavaScriptEnabled")
final class MuWidgetHost extends FrameLayout {
    interface Callback {
        void onIntent(String raw);
    }

    private static final String TAG = "CanvasMuWidget";
    private static final long HTML_TTL_MS = 30_000;
    private static final Map<String, String> HTML_CACHE = new ConcurrentHashMap<>();
    private static final Map<String, Long> HTML_FETCHED = new ConcurrentHashMap<>();
    private static final Map<String, Object> HTML_LOCKS = new ConcurrentHashMap<>();
    private static volatile long REVEAL_NOT_BEFORE = 0;
    private static final ExecutorService CACHE_WRITER = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "canvas-mu-cache-writer");
        t.setDaemon(true);
        return t;
    });
    private final WebView web;
    private final TextView badge;
    private final Callback callback;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final String origin;
    private final String projectId;
    private final String pageId;
    private final String pageKey;
    private final String widgetId;
    private final String widgetKind;
    private final String tileUrl;
    private final File filesDir;
    private final File cacheDir;
    private final long createdAt;
    private long currentRevision;
    private boolean pageReady;
    private boolean disposed;
    private boolean loading;
    private boolean cachedOnly;
    private boolean revealed;
    private boolean revealScheduled;
    private String loadedHtml = "";
    private JSONObject latestFreshness;
    private JSONObject latestPage;
    private JSONObject cachedEnvelope;
    private String lastWidgetJson = "";
    private String receipt = "";
    private final Runnable loadRetry = new Runnable() {
        @Override public void run() {
            if (disposed || pageReady || loading) return;
            refreshLiveHtml(true);
        }
    };

    MuWidgetHost(Context context, JSONObject content, JSONObject palette, Callback callback) throws Exception {
        super(context);
        this.callback = callback;
        createdAt = SystemClock.elapsedRealtime();
        origin = content.getString("origin").replaceAll("/+$", "");
        projectId = content.getString("project_id");
        pageId = content.getString("page_id");
        pageKey = content.getString("page_key");
        widgetId = content.getString("widget_id");
        widgetKind = content.optString("widget_kind", "widget");
        filesDir = context.getFilesDir();
        cacheDir = new File(filesDir, "mu-cache");
        Uri base = Uri.parse(origin);
        String scheme = base.getScheme(), host = base.getHost();
        if (scheme == null || host == null || base.getUserInfo() != null) {
            throw new IllegalArgumentException("Mu widget origin needs a credential-free URL");
        }
        if (!"https".equalsIgnoreCase(scheme)) {
            throw new IllegalArgumentException("Mu widget requires https origin");
        }
        tileUrl = origin + "/mu-widget?project_id=" + Uri.encode(projectId)
            + "&page_id=" + Uri.encode(pageId)
            + "&page_key=" + Uri.encode(pageKey)
            + "&widget_id=" + Uri.encode(widgetId)
            + "&kind=" + Uri.encode(widgetKind);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setBackgroundColor(Color.TRANSPARENT);
        web = new WebView(context);
        web.setFocusable(true);
        web.setFocusableInTouchMode(true);
        web.setBackgroundColor(Color.TRANSPARENT);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setDomStorageEnabled(false);
        settings.setDatabaseEnabled(false);
        settings.setGeolocationEnabled(false);
        settings.setMediaPlaybackRequiresUserGesture(true);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        try { settings.setBlockNetworkLoads(true); } catch (Throwable ignored) {}
        web.addJavascriptInterface(new Bridge(), "CanvasMuBridge");
        web.setWebChromeClient(new WebChromeClient());
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return true;
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                return blocked();
            }
            @Override public void onPageFinished(WebView view, String url) {
                if (disposed) return;
                pageReady = true;
                Log.i(TAG, "page finished widget=" + widgetId + " page=" + pageId
                    + " hasLive=" + (latestPage != null) + " hasCache=" + (cachedEnvelope != null)
                    + " ms=" + (SystemClock.elapsedRealtime() - createdAt));
                if (latestPage != null) deliverPageState(latestPage);
                if (currentRevision == 0 && cachedEnvelope != null) deliverCached();
                updateBadge();
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, android.webkit.WebResourceError error) {
                if (request != null && request.isForMainFrame()) {
                    setBadge("Mu tile unavailable · " + error.getDescription());
                    reveal();
                }
            }
        });
        addView(web, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        badge = new TextView(context);
        badge.setTextSize(10);
        badge.setSingleLine(false);
        badge.setMaxLines(2);
        badge.setEllipsize(null);
        badge.setLineSpacing(0f, 1.05f);
        badge.setTextColor(Color.parseColor("#c8d6e2"));
        badge.setBackgroundColor(0xB30b1219);
        badge.setPadding(12, 4, 12, 4);
        FrameLayout.LayoutParams badgeBounds = new FrameLayout.LayoutParams(
            LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.LEFT);
        badgeBounds.leftMargin = 16;
        badgeBounds.rightMargin = 16;
        badgeBounds.bottomMargin = 6;
        addView(badge, badgeBounds);
        updateBadge();
        setVisibility(View.INVISIBLE);
        loadCachedPayload();
        startCachedAndRefresh();
    }

    /** Warm the shared page/program cache at app start so first rotation is local. */
    static void prewarm(String origin, File filesDir, String pageKey) {
        String base = origin.replaceAll("/+$", "");
        new Thread(() -> {
            try {
                long started = SystemClock.elapsedRealtime();
                String html = fetchSharedHtml(base, filesDir, pageKey, started);
                Log.i(TAG, "prewarm origin=" + base + " bytes=" + html.length()
                    + " ms=" + (SystemClock.elapsedRealtime() - started));
            } catch (Exception error) {
                Log.w(TAG, "prewarm failed origin=" + base, error);
            }
        }, "canvas-mu-prewarm").start();
    }

    private static WebResourceResponse blocked() {
        return new WebResourceResponse("text/plain", "utf-8", 403, "Forbidden",
            java.util.Collections.<String, String>emptyMap(),
            new ByteArrayInputStream("blocked by Mu widget origin policy".getBytes(StandardCharsets.UTF_8)));
    }

    private String cacheKey() {
        return projectId + "-" + pageId + "-" + widgetId;
    }

    private String safeFile(String prefix, String key) {
        return prefix + key.replaceAll("[^A-Za-z0-9._-]", "_");
    }

    private String originTag() {
        return Integer.toHexString(origin.hashCode());
    }

    private File htmlFile() {
        return new File(cacheDir, "page-" + originTag() + ".html");
    }

    private File payloadFile() {
        return new File(cacheDir, safeFile("payload-", cacheKey()) + ".json");
    }

    private static String readText(File file) {
        if (!file.isFile() || file.length() <= 0 || file.length() > 2 * 1024 * 1024) return null;
        try (FileInputStream input = new FileInputStream(file);
             ByteArrayOutputStream output = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192];
            int count;
            while ((count = input.read(buffer)) > 0) output.write(buffer, 0, count);
            return output.toString("UTF-8");
        } catch (Exception ignored) {
            return null;
        }
    }

    private void writeCache(File file, String text) {
        CACHE_WRITER.execute(() -> {
            try {
                if (!cacheDir.isDirectory() && !cacheDir.mkdirs()) return;
                File temp = new File(cacheDir, file.getName() + ".tmp");
                try (FileOutputStream output = new FileOutputStream(temp)) {
                    output.write(text.getBytes(StandardCharsets.UTF_8));
                }
                if (file.exists()) file.delete();
                if (!temp.renameTo(file)) {
                    try (FileOutputStream output = new FileOutputStream(file)) {
                        output.write(text.getBytes(StandardCharsets.UTF_8));
                    }
                    temp.delete();
                }
            } catch (Exception error) {
                Log.w(TAG, "cache write failed file=" + file.getName(), error);
            }
        });
    }

    private void loadCachedPayload() {
        String raw = readText(payloadFile());
        if (raw == null) return;
        try {
            JSONObject env = new JSONObject(raw);
            JSONObject fresh = env.optJSONObject("freshness");
            if (fresh == null) { fresh = new JSONObject(); env.put("freshness", fresh); }
            fresh.put("state", "stale");
            fresh.put("stale", true);
            fresh.put("reason", "cached last-good on TV; refreshing live");
            env.put("delivery", "snapshot");
            JSONArray widgets = env.optJSONArray("widgets");
            if (widgets != null && widgets.length() > 0) cachedEnvelope = env;
            Log.i(TAG, "cache payload found widget=" + widgetId + " page=" + pageId
                + " rev=" + env.optLong("revision", 0) + " bytes=" + raw.length());
        } catch (Exception error) {
            Log.w(TAG, "cache payload invalid widget=" + widgetId, error);
            payloadFile().delete();
        }
    }

    private void deliverCached() {
        if (cachedEnvelope == null || disposed) return;
        try {
            cachedOnly = true;
            JSONObject target = new JSONObject(cachedEnvelope.toString());
            JSONObject fresh = target.getJSONObject("freshness");
            latestFreshness = fresh;
            long revision = target.optLong("revision", 0);
            if (revision > 0) currentRevision = revision;
            evaluateTarget(target, "cache");
            Log.i(TAG, "rendered cached widget=" + widgetId + " page=" + pageId
                + " rev=" + revision + " ms=" + (SystemClock.elapsedRealtime() - createdAt));
        } catch (Exception error) {
            Log.e(TAG, "cache delivery failed widget=" + widgetId, error);
        }
    }

    private void startCachedAndRefresh() {
        new Thread(() -> {
            long started = SystemClock.elapsedRealtime();
            String disk = readText(htmlFile());
            String mem = HTML_CACHE.get(origin);
            String cached = mem != null ? mem : disk;
            if (cached != null) {
                boolean queued = main.post(() -> {
                    if (disposed || !loadedHtml.isEmpty()) return;
                    loadHtml("cache", cached, started);
                });
                if (!queued) return;
            }
            refreshLiveHtml(cached == null, cached);
        }, "canvas-mu-widget-" + widgetId).start();
    }

    private void refreshLiveHtml(boolean needed) {
        refreshLiveHtml(needed, readText(htmlFile()));
    }

    private void refreshLiveHtml(boolean needed, String cached) {
        if (disposed || loading) return;
        loading = true;
        new Thread(() -> {
            long started = SystemClock.elapsedRealtime();
            try {
                String html = fetchSharedHtml(origin, filesDir, pageKey, createdAt);
                final String live = html;
                final boolean changed = cached == null || !live.equals(cached);
                final boolean wasNeeded = needed || loadedHtml.isEmpty();
                main.post(() -> {
                    if (disposed) return;
                    loading = false;
                    boolean missing = loadedHtml.isEmpty();
                    if (changed || missing || wasNeeded && loadedHtml.isEmpty()) {
                        pageReady = false;
                        loadHtml("live", live, started);
                    } else {
                        Log.i(TAG, "live refresh matched cache widget=" + widgetId
                            + " ms=" + (SystemClock.elapsedRealtime() - started));
                    }
                });
                if (changed) writeCache(htmlFile(), live);
            } catch (Exception error) {
                Log.e(TAG, "live widget refresh failed widget=" + widgetId + " url=" + tileUrl, error);
                main.post(() -> {
                    loading = false;
                    if (disposed) return;
                    if (loadedHtml.isEmpty()) {
                        setBadge("Mu tile unavailable · live fetch failed · " + error.getMessage());
                        reveal();
                        main.removeCallbacks(loadRetry);
                        main.postDelayed(loadRetry, 2500);
                    } else {
                        Log.w(TAG, "live refresh failed; retaining cached tile widget=" + widgetId);
                    }
                });
            }
        }, "canvas-mu-widget-net-" + widgetId).start();
    }

    private void loadHtml(String mode, String html, long started) {
        if (disposed) return;
        loadedHtml = html;
        pageReady = false;
        // A fresh WebView document has an empty JS context: re-deliver the
        // current revision even when the revision number did not change.
        currentRevision = 0;
        lastWidgetJson = "";
        cachedOnly = false;
        Log.i(TAG, "document loaded mode=" + mode + " widget=" + widgetId
            + " kind=" + widgetKind + " page=" + pageId + " url=" + tileUrl
            + " bytes=" + html.length() + " ms=" + (SystemClock.elapsedRealtime() - started));
        web.loadDataWithBaseURL(origin, html, "text/html", "utf-8", null);
    }

    /**
     * Single-flight page/program refresh shared by every tile for an origin.
     * Template and program HTTP GETs run in parallel; tiles render their local
     * last-good HTML immediately while this runs.
     */
    private static String fetchSharedHtml(String origin, File filesDir, String pageKey, long since) throws Exception {
        Object lock = HTML_LOCKS.computeIfAbsent(origin, key -> new Object());
        synchronized (lock) {
            Long fetched = HTML_FETCHED.get(origin);
            String memory = HTML_CACHE.get(origin);
            long now = SystemClock.elapsedRealtime();
            if (memory != null && fetched != null && now - fetched < HTML_TTL_MS) return memory;
            File dir = new File(filesDir, "mu-cache");
            File pageFile = new File(dir, "page-" + Integer.toHexString(origin.hashCode()) + ".html");
            String templateUrl = origin + "/mu-widget?project_id=mycelium&page_id=" + Uri.encode(pageKey) + "&widget_id=warm&kind=page";
            String programUrl = origin + "/mu-widget.js";
            final AtomicReference<String> template = new AtomicReference<>();
            final AtomicReference<String> program = new AtomicReference<>();
            final AtomicReference<Exception> failure = new AtomicReference<>();
            long fetchStarted = SystemClock.elapsedRealtime();
            Thread templateThread = new Thread(() -> {
                try { template.set(OverlayTls.fetch(templateUrl, filesDir)); }
                catch (Exception error) { failure.compareAndSet(null, error); }
            }, "canvas-mu-template");
            Thread programThread = new Thread(() -> {
                try { program.set(OverlayTls.fetch(programUrl, filesDir)); }
                catch (Exception error) { failure.compareAndSet(null, error); }
            }, "canvas-mu-program");
            templateThread.start();
            programThread.start();
            templateThread.join();
            programThread.join();
            if (failure.get() != null) throw failure.get();
            String html = template.get();
            String js = program.get();
            if (html == null || js == null) throw new IllegalStateException("empty Mu widget template/program");
            if (html.contains("<!--MU_WIDGET_PROGRAM-->")) {
                html = html.replace("<!--MU_WIDGET_PROGRAM-->",
                    "<script>" + js.replace("</script", "<\\/script") + "</script>");
            }
            HTML_CACHE.put(origin, html);
            HTML_FETCHED.put(origin, SystemClock.elapsedRealtime());
            Log.i(TAG, "parallel HTTP refresh origin=" + origin + " template_bytes="
                + template.get().length() + " program_bytes=" + js.length()
                + " fetch_ms=" + (SystemClock.elapsedRealtime() - fetchStarted)
                + " total_ms=" + (SystemClock.elapsedRealtime() - since));
            try {
                if (!dir.isDirectory()) dir.mkdirs();
                File tmp = new File(dir, pageFile.getName() + ".tmp");
                try (FileOutputStream out = new FileOutputStream(tmp)) {
                    out.write(html.getBytes(StandardCharsets.UTF_8));
                }
                if (pageFile.exists()) pageFile.delete();
                if (!tmp.renameTo(pageFile)) tmp.delete();
            } catch (Exception ignored) {}
            return html;
        }
    }

    boolean owns(View view) {
        return view == this || view == web;
    }

    private final class Bridge {
        @JavascriptInterface
        public void postIntent(String raw) {
            if (raw == null || raw.isEmpty() || raw.length() > 4096) return;
            main.post(() -> {
                if (!disposed) callback.onIntent(raw);
            });
        }
    }

    void update(JSONObject projection) {
        if (disposed) return;
        if (projection != null) {
            JSONObject pages = projection.optJSONObject("mu_surface_pages");
            JSONObject page = pages == null ? null : pages.optJSONObject(pageId);
            if (page == null) page = projection.optJSONObject("mu_surface");
            if (page != null) {
                String stateProject = page.optString("project_id", projectId);
                String statePage = page.optString("page_id", pageId);
                if (projectId.equals(stateProject) && pageId.equals(statePage)) {
                    latestFreshness = page.optJSONObject("freshness");
                    latestPage = page;
                    deliverPageState(page);
                }
            }
        }
        updateBadge();
    }

    private void deliverPageState(JSONObject page) {
        if (!pageReady) return;
        try {
            JSONObject snapshot = page.optJSONObject("snapshot");
            JSONObject envelope = page.optJSONObject("envelope");
            if (snapshot == null && envelope == null) return;
            if (snapshot != null && !matches(snapshot)) snapshot = null;
            if (envelope != null && !matches(envelope)) envelope = null;
            long pageRevision = page.optLong("revision", 0);
            if (pageRevision <= currentRevision && currentRevision > 0 && !cachedOnly) return;

            JSONObject target = null;
            JSONObject onlyWidget = null;
            boolean removed = false;
            boolean pageDelta = envelope != null
                && "delta".equals(envelope.optString("delivery"))
                && envelope.optLong("revision", 0) > currentRevision
                && envelope.optLong("base_revision", -1) == currentRevision;
            if (pageDelta) {
                JSONArray widgets = envelope.optJSONArray("widgets");
                if (widgets != null) {
                    for (int i = 0; i < widgets.length(); i++) {
                        JSONObject candidate = widgets.optJSONObject(i);
                        if (candidate != null && widgetId.equals(candidate.optString("id"))) {
                            onlyWidget = candidate;
                            break;
                        }
                    }
                }
                JSONArray gone = envelope.optJSONArray("removed");
                if (gone != null) for (int i = 0; i < gone.length(); i++) {
                    if (widgetId.equals(gone.optString(i))) removed = true;
                }
                if (onlyWidget == null && !removed) return;
                target = new JSONObject(envelope.toString());
                JSONArray filtered = new JSONArray();
                if (onlyWidget != null) filtered.put(onlyWidget);
                target.put("widgets", filtered);
                JSONArray goneFiltered = new JSONArray();
                if (removed) goneFiltered.put(widgetId);
                target.put("removed", goneFiltered);
            }
            if (target == null && snapshot != null) {
                JSONArray widgets = snapshot.optJSONArray("widgets");
                if (widgets != null) for (int i = 0; i < widgets.length(); i++) {
                    JSONObject candidate = widgets.optJSONObject(i);
                    if (candidate != null && widgetId.equals(candidate.optString("id"))) {
                        onlyWidget = candidate;
                        break;
                    }
                }
                if (onlyWidget == null) return;
                target = new JSONObject();
                target.put("schema", snapshot.optString("schema", "canvas.mu_surface@1"));
                target.put("contract_version", snapshot.optLong("contract_version", 1));
                target.put("delivery", "snapshot");
                target.put("project_id", snapshot.optString("project_id", projectId));
                target.put("page_id", snapshot.optString("page_id", pageId));
                target.put("page_key", snapshot.optString("page_key", pageKey));
                target.put("revision", snapshot.optLong("revision", pageRevision));
                target.put("source", snapshot.optString("source", "hysteresis.myc"));
                JSONObject fresh = snapshot.optJSONObject("freshness");
                if (fresh != null) target.put("freshness", fresh);
                target.put("widgets", new JSONArray().put(onlyWidget));
                target.put("removed", new JSONArray());
            }
            if (target == null) return;
            if (removed) return;
            String candidateJson = onlyWidget == null ? "" : onlyWidget.toString();
            if (candidateJson.equals(lastWidgetJson) && currentRevision > 0 && !cachedOnly) return;
            long revision = target.optLong("revision", 0);
            if (revision <= 0) return;
            lastWidgetJson = candidateJson;
            currentRevision = revision;
            cachedOnly = false;
            latestFreshness = target.optJSONObject("freshness");
            cachedEnvelope = new JSONObject(target.toString());
            writeCache(payloadFile(), target.toString());
            evaluateTarget(target, "live");
            Log.i(TAG, "delivered " + target.optString("delivery")
                + " revision=" + revision + " widget=" + widgetId + " kind=" + widgetKind
                + " page=" + pageId + " origin=" + origin
                + " source=" + target.optString("source") + " owned_revision=true"
                + " ms=" + (SystemClock.elapsedRealtime() - createdAt));
        } catch (Exception error) {
            Log.e(TAG, "delivery failed widget=" + widgetId, error);
            setBadge("Mu tile delivery failed: " + error.getMessage());
        }
    }

    private void evaluateTarget(JSONObject target, String mode) {
        final String expression = "(function(){try{var e=JSON.parse(" + JSONObject.quote(target.toString())
            + ");if(typeof window.__canvasMuRecv==='function'){window.__canvasMuRecv(e);}"
            + "else{window.__canvasMuQueue=window.__canvasMuQueue||[];window.__canvasMuQueue.push(e);}}"
            + "catch(err){window.__canvasMuError=String(err);}})()";
        web.evaluateJavascript(expression, null);
        reveal();
    }

    /** Hold every tile created in one page rebuild so the page appears together. */
    static void holdRevealUntil(long uptimeMs) {
        REVEAL_NOT_BEFORE = Math.max(REVEAL_NOT_BEFORE, uptimeMs);
    }

    private void reveal() {
        if (disposed || revealed) return;
        long delay = REVEAL_NOT_BEFORE - SystemClock.elapsedRealtime();
        if (delay > 0) {
            if (!revealScheduled) {
                revealScheduled = true;
                main.postDelayed(() -> { revealScheduled = false; reveal(); }, delay);
            }
            return;
        }
        revealed = true;
        post(() -> {
            if (disposed) return;
            setVisibility(View.VISIBLE);
        });
    }

    private boolean matches(JSONObject envelope) {
        return envelope != null
            && projectId.equals(envelope.optString("project_id"))
            && pageId.equals(envelope.optString("page_id"))
            && pageKey.equals(envelope.optString("page_key"));
    }

    void showReceipt(JSONObject result) {
        if (disposed) return;
        if (result.optBoolean("accepted", false)) {
            receipt = " · intent " + result.optString("action") + ":"
                + result.optString("target") + " accepted";
        } else {
            receipt = " · intent rejected: " + result.optString("error", "ACL");
        }
        updateBadge();
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        if (!disposed && dispatchKey(event.getKeyCode(), event)) return true;
        return super.dispatchKeyEvent(event);
    }

    boolean dispatchKey(int key, KeyEvent event) {
        if (disposed) return false;
        String name = null;
        if (key == KeyEvent.KEYCODE_DPAD_UP) name = "ArrowUp";
        else if (key == KeyEvent.KEYCODE_DPAD_DOWN) name = "ArrowDown";
        else if (key == KeyEvent.KEYCODE_DPAD_LEFT) name = "ArrowLeft";
        else if (key == KeyEvent.KEYCODE_DPAD_RIGHT) name = "ArrowRight";
        else if (key == KeyEvent.KEYCODE_DPAD_CENTER || key == KeyEvent.KEYCODE_ENTER) name = "Enter";
        if (name == null) return false;
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            Log.i(TAG, "dpad " + name + " dispatched to Mu widget " + widgetId);
            web.evaluateJavascript("window.__canvasMuKey && window.__canvasMuKey("
                + JSONObject.quote(name) + ",'down')", null);
        }
        return true;
    }

    void pause() { if (!disposed) web.onPause(); }
    void resume() { if (!disposed) web.onResume(); }

    void dispose() {
        if (disposed) return;
        disposed = true;
        main.removeCallbacks(loadRetry);
        removeAllViews();
        web.removeJavascriptInterface("CanvasMuBridge");
        web.stopLoading();
        web.destroy();
    }

    private void setBadge(String text) {
        if (badge != null) badge.setText(text);
    }

    private void updateBadge() {
        if (badge == null) return;
        String freshness = "loading";
        if (latestFreshness != null && latestFreshness.optString("state", "").length() > 0) {
            freshness = latestFreshness.optString("state");
        } else if (cachedEnvelope != null) {
            freshness = "stale";
        }
        String text = String.format(Locale.ROOT,
            "Mu tile · direct WebView fallback (Wry unavailable)\nFireOS API28 armv7 · overlay+mTLS · rev %d · %s%s",
            currentRevision, freshness.toUpperCase(Locale.ROOT), receipt);
        badge.setText(text);
    }
}
