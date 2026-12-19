package dev.fpl.canvas;

import android.content.Context;
import android.graphics.Color;
import android.graphics.Typeface;
import android.view.Gravity;
import android.webkit.ConsoleMessage;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import org.json.JSONObject;

/** Offline, pinned original Rust/WASM app. No native bridge or arbitrary URLs. */
@Deprecated
/** LEGACY native fallback for the conways toy kind (Mu gap; retained workspace). Frozen: bugfix-only. */
final class ConwaysView extends FrameLayout {
    private static final String ORIGIN = "https://canvas.invalid/conways/";
    private final WebView web;
    private final TextView status;
    private boolean ready;
    private boolean disposed, active=true, restarting;
    private String lastError = "";
    private Context context;
    private final LifeSettlement settlement=new LifeSettlement();
    private final Runnable sample=() -> sampleLife();
    ConwaysView(Context context, JSONObject palette) throws Exception {
        super(context);
        this.context = context;
        int bg = Color.parseColor(palette.getString("background"));
        setBackgroundColor(bg);
        web = new WebView(context);
        web.setBackgroundColor(bg);
        web.getSettings().setJavaScriptEnabled(true); // Original Rust/WASM bootstrap only.
        web.getSettings().setAllowFileAccess(false);
        web.getSettings().setAllowContentAccess(false);
        web.getSettings().setDomStorageEnabled(false);
        web.getSettings().setMediaPlaybackRequiresUserGesture(true);
        web.setFocusable(false);
        addView(web, new LayoutParams(-1,-1));
        status = new TextView(context);
        status.setText("Loading Conway’s Rust/WASM simulation…");
        status.setTextColor(Color.parseColor(palette.getString("text")));
        status.setTextSize(18);
        status.setGravity(Gravity.CENTER);
        status.setPadding(18, 12, 18, 12);
        status.setBackgroundColor(Color.argb(190, 8, 13, 19));
        status.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        addView(status);
        android.util.Log.i("CanvasLife", "start asset=conways/index.html origin=" + ORIGIN);
        final String css = "html,body{margin:0!important;width:100%;height:100%;overflow:hidden;background:"+palette.getString("background")+"!important;color:"+palette.getString("text")+"!important}body{display:block!important}h1,.container,#input-bar{display:none!important}.game{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;padding:0 0 34px 0!important;background:transparent!important}canvas{width:min(92vw,78vh)!important;height:min(92vw,78vh)!important;image-rendering:pixelated}body:after{content:'Conway’s Life · Rust/WASM · Play/Pause pause · Fast-forward random · Rewind clear · B3/S23';white-space:normal;text-align:center;position:fixed;left:2vw;right:2vw;bottom:1vh;font:clamp(10px,2vmin,14px) monospace;line-height:1.2;color:"+palette.getString("text_muted")+";background:rgba(8,13,19,.62);padding:3px 6px;border-radius:8px;overflow:hidden}";
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onConsoleMessage(ConsoleMessage message) {
                android.util.Log.i("CanvasLife", "console " + message.messageLevel() + " " + message.message()
                    + " @" + message.lineNumber());
                if (message.messageLevel() == ConsoleMessage.MessageLevel.ERROR && lastError.isEmpty()) {
                    lastError = message.message();
                    showError("CanvasLife WASM console error: " + lastError);
                }
                return true;
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override public void onPageStarted(WebView view, String url, android.graphics.Bitmap favicon) {
                android.util.Log.i("CanvasLife", "page started " + url);
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, android.webkit.WebResourceError error) {
                String where = request == null ? "" : String.valueOf(request.getUrl());
                lastError = String.valueOf(error.getDescription()) + " " + where;
                android.util.Log.e("CanvasLife", "page error " + lastError);
                showError("CanvasLife WASM network error: " + lastError);
            }
            @Override public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse errorResponse) {
                String where = request == null ? "" : String.valueOf(request.getUrl());
                if (where.endsWith("favicon.ico")) return;
                lastError = "HTTP " + errorResponse.getStatusCode() + " " + where;
                android.util.Log.e("CanvasLife", "http error " + lastError);
                showError("CanvasLife WASM asset error: " + lastError);
            }
            @Override public boolean onRenderProcessGone(WebView view, android.webkit.RenderProcessGoneDetail detail) {
                lastError = "WebView renderer gone crashed=" + detail.didCrash();
                android.util.Log.e("CanvasLife", lastError);
                showError("CanvasLife WASM renderer stopped: " + lastError);
                return true;
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (url.startsWith("data:") || url.startsWith("about:")) return null;
                if (!url.startsWith(ORIGIN)) {
                    return new WebResourceResponse("text/plain","UTF-8",403,"Blocked",null,new ByteArrayInputStream(new byte[0]));
                }
                String name = url.substring(ORIGIN.length());
                if (name.equals("favicon.ico")) return new WebResourceResponse("image/x-icon", "UTF-8", 204, "No Content", null, new ByteArrayInputStream(new byte[0]));
                if (!(name.equals("index.html") || name.equals("bootstrap.js") || name.equals("0.bootstrap.js") || name.equals("b2e30a57dea6e1d2f410.module.wasm") || name.equals("bf459d9768236238e3e4.module.wasm")))
                    return new WebResourceResponse("text/plain","UTF-8",403,"Blocked",null,new ByteArrayInputStream(new byte[0]));
                try {
                    android.util.Log.i("CanvasLife", "asset " + name);
                    return new WebResourceResponse(name.endsWith(".wasm")?"application/wasm":name.endsWith(".js")?"application/javascript":"text/html", "UTF-8",context.getAssets().open("conways/"+name));
                } catch (Exception error) {
                    lastError = "asset " + name + " missing: " + error.getMessage();
                    android.util.Log.e("CanvasLife", lastError, error);
                    post(() -> showError("CanvasLife WASM asset failed: " + lastError));
                    return new WebResourceResponse("text/plain","UTF-8",500,"Missing asset",null,new ByteArrayInputStream(new byte[0]));
                }
            }
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) { return true; }
            @Override public void onPageFinished(WebView view, String url) {
                android.util.Log.i("CanvasLife", "page finished " + url + " error=" + lastError);
                view.evaluateJavascript("var s=document.createElement('style');s.textContent="+JSONObject.quote(css)+";document.head.appendChild(s);",null);
                checkReady(0);
            }
        });
        try {
            String html = readAsset("index.html").replaceAll("(?i)<link[^>]+fonts\\.googleapis[^>]*>", "");
            web.loadDataWithBaseURL(ORIGIN, html, "text/html", "utf-8", null);
        } catch (Exception error) {
            lastError = "index.html load failed: " + error.getMessage();
            android.util.Log.e("CanvasLife", lastError, error);
            showError("CanvasLife WASM did not start: " + lastError);
        }
    }
    private String readAsset(String name) throws Exception {
        try (java.io.InputStream input = context.getAssets().open("conways/" + name);
             java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096]; int count;
            while ((count = input.read(buffer)) > 0) out.write(buffer, 0, count);
            return out.toString("UTF-8");
        }
    }
    private void showError(String message) {
        android.util.Log.e("CanvasLife", message);
        post(() -> {
            if (disposed) return;
            status.setText(message);
            status.setVisibility(VISIBLE);
            status.bringToFront();
        });
    }
    private void checkReady(int attempt) {
        if(disposed)return;
        web.evaluateJavascript("document.getElementById('gen').textContent", value -> {
            if(disposed)return;
            if (!value.equals("\"\"") && !value.equals("null")) {
                ready=true; status.setVisibility(GONE);
                android.util.Log.i("CanvasLife","WASM ready generation="+value);
                postDelayed(sample,250);
            } else if(attempt<60) postDelayed(() -> checkReady(attempt+1),250);
            else {
                String reason = lastError.isEmpty() ? "generation element stayed empty (WASM bootstrap did not run)" : lastError;
                android.util.Log.e("CanvasLife", "WASM startup timeout attempts=" + attempt + " reason=" + reason);
                showError("CanvasLife WASM did not start: " + reason + " — retrying");
                postDelayed(() -> { if (!disposed && active) { lastError = ""; checkReady(0); } }, 2000);
            }
        });
    }
    void control(String id) {
        if (!ready) return;
        if (!id.equals("play-pause") && !id.equals("random") && !id.equals("clear")) throw new IllegalArgumentException("Unknown Life control");
        restarting=false; settlement.reset(); status.setVisibility(GONE);
        web.evaluateJavascript("document.getElementById("+JSONObject.quote(id)+").click();document.getElementById('gen').textContent",value -> android.util.Log.i("CanvasLife","control="+id+" generation="+value));
    }
    void setActive(boolean active) {
        this.active=active;
        if(active) { web.onResume(); web.resumeTimers(); }
        else { web.onPause(); web.pauseTimers(); }
    }
    private void sampleLife() {
        if(disposed)return;
        if(!active || restarting){postDelayed(sample,250);return;}
        // Downsample one center per cell; no full-resolution GPU readback.
        web.evaluateJavascript("(function(){var c=document.getElementById('game-of-life-canvas');var s=window.canvasLifeSample||(window.canvasLifeSample=document.createElement('canvas'));s.width=64;s.height=64;var x=s.getContext('2d',{willReadFrequently:true});x.imageSmoothingEnabled=false;x.drawImage(c,0,0,64,64);var p=x.getImageData(0,0,64,64).data,b='';for(var i=0;i<p.length;i+=4)b+=p[i+1]>80?'1':'0';return JSON.stringify({generation:Number(document.getElementById('gen').textContent),state:b});})()",value -> {
            if(disposed)return;
            try{
                JSONObject snapshot=new JSONObject((String)new org.json.JSONTokener(value).nextValue());
                if(settlement.observe(snapshot.getLong("generation"),snapshot.getString("state"))){
                    restarting=true;status.setText("Settled / repeating · reseeding…");status.setVisibility(VISIBLE);
                    android.util.Log.i("CanvasLife","settled generation="+snapshot.getLong("generation"));
                    postDelayed(() -> {if(!disposed && active && restarting)control("random");else restarting=false;},1500);
                }
            }catch(Exception error){status.setText("Life detector failed: "+error.getMessage());status.setVisibility(VISIBLE);android.util.Log.e("CanvasLife","Detector failed",error);}
            postDelayed(sample,250);
        });
    }
    @Override protected void onDetachedFromWindow() {
        disposed=true;removeCallbacks(sample);
        web.stopLoading(); web.loadUrl("about:blank"); web.destroy();
        super.onDetachedFromWindow();
    }
}
