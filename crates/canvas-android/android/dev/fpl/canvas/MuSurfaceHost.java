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
import org.json.JSONObject;

/**
 * Identical-contract direct WebView fallback host for {@code canvas.mu_surface@1}.
 *
 * <p>Wry 0.57.3 Android requires Kotlin/AndroidX glue and the Tao/NDK native
 * activity stack that this Java-only, same-key FireOS API 28 armv7 APK does not
 * carry (see docs/mu-surface-contract.md). This host preserves the clean
 * data-in contract in the shell language instead: the document/program is
 * fetched live from {@code hysteresis.myc} by the host over the overlay +
 * anycast DNS + mTLS device identity (never bundled as an APK asset), receives
 * snapshot/delta revisions over the host bridge, has no ambient
 * fetch/file/shell capability in page JavaScript, and every page intent is
 * validated by the Rust ACL before use.
 */
@SuppressLint("SetJavaScriptEnabled")
final class MuSurfaceHost extends FrameLayout {
    interface Callback {
        void onIntent(String raw);
    }

    private static final String TAG = "CanvasMu";
    private final WebView web;
    private final TextView badge;
    private final Callback callback;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final String origin;
    private final String projectId;
    private final String pageId;
    private final String pageKey;
    private final boolean devOrigin;
    private final Uri originUri;
    private final File filesDir;
    private long currentRevision;
    private boolean pageReady;
    private boolean disposed;
    private boolean loading;
    private JSONObject latestMu;
    private String receipt = "";
    private final Runnable loadRetry = new Runnable() {
        @Override public void run() {
            if (disposed || pageReady || loading) return;
            loadLiveDocument();
        }
    };

    MuSurfaceHost(Context context, JSONObject content, JSONObject palette, Callback callback) throws Exception {
        super(context);
        this.callback = callback;
        origin = content.getString("origin");
        projectId = content.getString("project_id");
        pageId = content.getString("page_id");
        pageKey = content.getString("page_key");
        devOrigin = content.optBoolean("dev_origin", false);
        originUri = Uri.parse(origin);
        filesDir = context.getFilesDir();
        String scheme = originUri.getScheme();
        String host = originUri.getHost();
        if (scheme == null || host == null || originUri.getUserInfo() != null) {
            throw new IllegalArgumentException("Mu surface origin needs a credential-free URL");
        }
        boolean loopback = "127.0.0.1".equals(host) || "localhost".equals(host) || "::1".equals(host);
        if (!"https".equals(scheme) && !("http".equals(scheme) && devOrigin && loopback)) {
            throw new IllegalArgumentException("Mu surface requires https origin; http is dev proof loopback only");
        }
        setBackgroundColor(Color.parseColor(palette.optString("background", "#0b0d10")));
        web = new WebView(context);
        web.setFocusable(true);
        web.setFocusableInTouchMode(true);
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
                deliverLatest();
                updateBadge(latestMu);
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, android.webkit.WebResourceError error) {
                if (request != null && request.isForMainFrame()) {
                    setBadge("Mu surface unavailable · " + error.getDescription());
                }
            }
        });
        addView(web, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
        badge = new TextView(context);
        badge.setTextSize(11);
        badge.setTextColor(Color.parseColor(palette.optString("text_muted", "#8f9aa6")));
        badge.setBackgroundColor(0xCC0b0d10);
        badge.setPadding(14, 8, 14, 8);
        FrameLayout.LayoutParams badgeBounds = new FrameLayout.LayoutParams(
            LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.LEFT);
        badgeBounds.leftMargin = 18;
        badgeBounds.bottomMargin = 14;
        addView(badge, badgeBounds);
        updateBadge(null);
        if ("http".equals(scheme) && devOrigin && loopback) {
            pageReady = false;
            web.loadUrl(origin);
        } else {
            loadLiveDocument();
        }
        web.requestFocus();
    }

    private static WebResourceResponse blocked() {
        return new WebResourceResponse("text/plain", "utf-8", 403, "Forbidden",
            java.util.Collections.<String, String>emptyMap(),
            new ByteArrayInputStream("blocked by Mu surface origin policy".getBytes(StandardCharsets.UTF_8)));
    }

    private void loadLiveDocument() {
        if (disposed || loading) return;
        loading = true;
        new Thread(() -> {
            try {
                String html = OverlayTls.fetch(origin, filesDir);
                if (html.contains("<!--MU_SURFACE_PROGRAM-->")) {
                    String program = OverlayTls.fetch(origin + ".js", filesDir);
                    html = html.replace("<!--MU_SURFACE_PROGRAM-->",
                        "<script>" + program.replace("</script", "<\\/script") + "</script>");
                }
                final String document = html;
                main.post(() -> {
                    if (disposed) return;
                    loading = false;
                    pageReady = false;
                    Log.i(TAG, "live document loaded origin=" + origin + " bytes=" + document.length());
                    web.loadDataWithBaseURL(origin, document, "text/html", "utf-8", null);
                });
            } catch (Exception error) {
                Log.e(TAG, "live document fetch failed origin=" + origin, error);
                main.post(() -> {
                    loading = false;
                    if (disposed) return;
                    setBadge("Mu surface unavailable · live document fetch failed · " + error.getMessage());
                    main.removeCallbacks(loadRetry);
                    main.postDelayed(loadRetry, 4000);
                });
            }
        }, "canvas-mu-document").start();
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

    void applyTvReceipt(JSONObject receipt) {
        if (disposed || receipt == null) return;
        final String expression = "(function(){try{var r=JSON.parse(" + JSONObject.quote(receipt.toString())
            + ");if(typeof window.__canvasTvReceipt==='function')window.__canvasTvReceipt(r);}catch(e){}})()";
        web.evaluateJavascript(expression, null);
    }

    void update(JSONObject projection) {
        if (disposed) return;
        JSONObject mu = projection == null ? null : projection.optJSONObject("mu_surface");
        latestMu = mu;
        deliverLatest();
        updateBadge(mu);
    }

    private void deliverLatest() {
        if (disposed || !pageReady || latestMu == null) return;
        try {
            JSONObject target = null;
            JSONObject snapshot = latestMu.optJSONObject("snapshot");
            JSONObject last = latestMu.optJSONObject("envelope");
            if (last == null || !matches(last)) return;
            if (snapshot != null && !matches(snapshot)) snapshot = null;
            if (currentRevision == 0) {
                target = snapshot != null ? snapshot : last;
            } else {
                long revision = last.optLong("revision", 0);
                if (revision <= currentRevision) return;
                if ("delta".equals(last.optString("delivery"))
                    && last.optLong("base_revision", -1) == currentRevision) {
                    target = last;
                } else if (snapshot != null) {
                    target = snapshot;
                } else if ("snapshot".equals(last.optString("delivery"))) {
                    target = last;
                }
            }
            if (target == null) return;
            long revision = target.optLong("revision", 0);
            if (revision <= 0) return;
            currentRevision = revision;
            final String expression = "(function(){try{var e=JSON.parse(" + JSONObject.quote(target.toString())
                + ");if(typeof window.__canvasMuRecv==='function'){window.__canvasMuRecv(e);}"
                + "else{window.__canvasMuQueue=window.__canvasMuQueue||[];window.__canvasMuQueue.push(e);}}"
                + "catch(err){window.__canvasMuError=String(err);}})()";
            web.evaluateJavascript(expression, null);
            Log.i(TAG, "delivered " + target.optString("delivery")
                + " revision=" + revision + " page=" + pageId + " origin=" + origin
                + " source=" + target.optString("source"));
        } catch (Exception error) {
            setBadge("Mu surface delivery failed: " + error.getMessage());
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
        updateBadge(latestMu);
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
            Log.i(TAG, "dpad " + name + " dispatched to Mu page");
            web.evaluateJavascript("window.__canvasMuKey && window.__canvasMuKey("
                + JSONObject.quote(name) + ",'down')", null);
        }
        return true;
    }

    void pause() {
        if (!disposed) web.onPause();
    }

    void resume() {
        if (!disposed) web.onResume();
    }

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

    private void updateBadge(JSONObject mu) {
        if (badge == null) return;
        long revision = currentRevision;
        String freshness = "unavailable";
        if (mu != null) {
            revision = Math.max(revision, mu.optLong("revision", revision));
            JSONObject fresh = mu.optJSONObject("freshness");
            if (fresh != null && fresh.optString("state", "").length() > 0) {
                freshness = fresh.optString("state");
            }
        }
        String mode = devOrigin ? "DEV ORIGIN (host proof)" : "overlay+mTLS";
        String text = String.format(Locale.ROOT,
            "Mu surface · direct WebView fallback (Wry unavailable FireOS API28 armv7) · %s · %s · rev %d · %s%s",
            mode, origin, revision, freshness, receipt);
        badge.setText(text);
    }
}
