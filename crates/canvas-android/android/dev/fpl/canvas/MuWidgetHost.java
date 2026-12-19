package dev.fpl.canvas;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Color;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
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
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * One isolated per-widget tile/iframe for {@code canvas.mu_surface@1}.
 *
 * <p>Each widget is its own WebView loaded from its own live
 * {@code /mu-widget?project_id=...&page_id=...&widget_id=...} document/program
 * on {@code hysteresis.myc} over the host's verified overlay + anycast DNS +
 * mTLS device identity. The page has no network/file/shell access; the host
 * delivers only this widget's typed revision and logs its own per-widget
 * revision/delivery. The WebView background is transparent so the Canvas GPU
 * compositor background remains visible around and behind every tile.
 */
@SuppressLint("SetJavaScriptEnabled")
final class MuWidgetHost extends FrameLayout {
    interface Callback {
        void onIntent(String raw);
    }

    private static final String TAG = "CanvasMuWidget";
    private static final java.util.Map<String, String> PROGRAM_CACHE = new java.util.concurrent.ConcurrentHashMap<>();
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
    private long currentRevision;
    private boolean pageReady;
    private boolean disposed;
    private boolean loading;
    private JSONObject latestFreshness;
    private JSONObject latestPage;
    private String lastWidgetJson = "";
    private String receipt = "";
    private final Runnable loadRetry = new Runnable() {
        @Override public void run() {
            if (disposed || pageReady || loading) return;
            loadLiveDocument();
        }
    };

    MuWidgetHost(Context context, JSONObject content, JSONObject palette, Callback callback) throws Exception {
        super(context);
        this.callback = callback;
        origin = content.getString("origin").replaceAll("/+$", "");
        projectId = content.getString("project_id");
        pageId = content.getString("page_id");
        pageKey = content.getString("page_key");
        widgetId = content.getString("widget_id");
        widgetKind = content.optString("widget_kind", "widget");
        filesDir = context.getFilesDir();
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
                Log.i(TAG, "page finished widget=" + widgetId + " latestPage=" + (latestPage != null));
                if (latestPage != null) deliverPageState(latestPage);
                updateBadge();
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, android.webkit.WebResourceError error) {
                if (request != null && request.isForMainFrame()) {
                    setBadge("Mu tile unavailable · " + error.getDescription());
                }
            }
        });
        addView(web, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        badge = new TextView(context);
        badge.setTextSize(9);
        badge.setSingleLine(true);
        badge.setEllipsize(android.text.TextUtils.TruncateAt.END);
        badge.setTextColor(Color.parseColor(palette.optString("text_muted", "#8f9aa6")));
        badge.setBackgroundColor(0xCC0b0d10);
        badge.setPadding(8, 3, 8, 3);
        FrameLayout.LayoutParams badgeBounds = new FrameLayout.LayoutParams(
            LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.LEFT);
        badgeBounds.leftMargin = 10;
        badgeBounds.rightMargin = 10;
        badgeBounds.bottomMargin = 8;
        addView(badge, badgeBounds);
        updateBadge();
        loadLiveDocument();
    }

    private static WebResourceResponse blocked() {
        return new WebResourceResponse("text/plain", "utf-8", 403, "Forbidden",
            java.util.Collections.<String, String>emptyMap(),
            new ByteArrayInputStream("blocked by Mu widget origin policy".getBytes(StandardCharsets.UTF_8)));
    }

    boolean owns(View view) {
        return view == this || view == web;
    }

    private void loadLiveDocument() {
        if (disposed || loading) return;
        loading = true;
        new Thread(() -> {
            try {
                if (disposed) return;
                String html = OverlayTls.fetch(tileUrl, filesDir);
                if (disposed) return;
                if (html.contains("<!--MU_WIDGET_PROGRAM-->")) {
                    String program = PROGRAM_CACHE.get(origin);
                    if (program == null) {
                        program = OverlayTls.fetch(origin + "/mu-widget.js?widget_id="
                            + Uri.encode(widgetId) + "&kind=" + Uri.encode(widgetKind), filesDir);
                        PROGRAM_CACHE.put(origin, program);
                    } else {
                        Log.i(TAG, "reused live widget program widget=" + widgetId
                            + " kind=" + widgetKind + " origin=" + origin + " bytes=" + program.length());
                    }
                    html = html.replace("<!--MU_WIDGET_PROGRAM-->",
                        "<script>" + program.replace("</script", "<\\/script") + "</script>");
                }
                if (disposed) return;
                final String document = html;
                boolean queued = main.post(() -> {
                    if (disposed) return;
                    loading = false;
                    pageReady = false;
                    Log.i(TAG, "live widget document loaded widget=" + widgetId
                        + " kind=" + widgetKind + " page=" + pageId + " url=" + tileUrl
                        + " bytes=" + document.length());
                    web.loadDataWithBaseURL(origin, document, "text/html", "utf-8", null);
                });
                if (!queued) Log.w(TAG, "main post rejected widget=" + widgetId);
            } catch (Exception error) {
                Log.e(TAG, "live widget fetch failed widget=" + widgetId + " url=" + tileUrl, error);
                main.post(() -> {
                    loading = false;
                    if (disposed) return;
                    setBadge("Mu tile unavailable · live widget fetch failed · " + error.getMessage());
                    main.removeCallbacks(loadRetry);
                    main.postDelayed(loadRetry, 2500);
                });
            }
        }, "canvas-mu-widget-" + widgetId).start();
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
            if (pageRevision <= currentRevision && currentRevision > 0) return;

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
                // A typed delta that does not touch this widget leaves the
                // tile's own revision untouched: no shared page broadcast.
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
                target.put("freshness", snapshot.optJSONObject("freshness"));
                target.put("widgets", new JSONArray().put(onlyWidget));
                target.put("removed", new JSONArray());
            }
            if (target == null) return;
            if (removed) return;
            String candidateJson = onlyWidget == null ? "" : onlyWidget.toString();
            if (candidateJson.equals(lastWidgetJson) && currentRevision > 0) return;
            long revision = target.optLong("revision", 0);
            if (revision <= 0) return;
            lastWidgetJson = candidateJson;
            currentRevision = revision;
            final String expression = "(function(){try{var e=JSON.parse(" + JSONObject.quote(target.toString())
                + ");if(typeof window.__canvasMuRecv==='function'){window.__canvasMuRecv(e);}"
                + "else{window.__canvasMuQueue=window.__canvasMuQueue||[];window.__canvasMuQueue.push(e);}}"
                + "catch(err){window.__canvasMuError=String(err);}})()";
            web.evaluateJavascript(expression, null);
            Log.i(TAG, "delivered " + target.optString("delivery")
                + " revision=" + revision + " widget=" + widgetId + " kind=" + widgetKind
                + " page=" + pageId + " origin=" + origin
                + " source=" + target.optString("source") + " owned_revision=true");
        } catch (Exception error) {
            Log.e(TAG, "delivery failed widget=" + widgetId, error);
            setBadge("Mu tile delivery failed: " + error.getMessage());
        }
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
        String freshness = "unavailable";
        if (latestFreshness != null && latestFreshness.optString("state", "").length() > 0) {
            freshness = latestFreshness.optString("state");
        }
        String text = String.format(Locale.ROOT,
            "Mu tile · direct WebView fallback (Wry unavailable FireOS API28 armv7) · overlay+mTLS · https://hysteresis.myc/mu-widget · %s/%s · rev %d · %s%s",
            pageId, widgetId, currentRevision, freshness, receipt);
        badge.setText(text);
    }
}
