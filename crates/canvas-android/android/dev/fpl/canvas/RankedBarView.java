package dev.fpl.canvas;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.View;
import org.json.JSONArray;
import org.json.JSONObject;

/** Native presentation for the shared ranked_bar widget primitive (10-foot rows). */
@Deprecated
/** LEGACY native fallback for Mu `soil.mu.plot.v1 bars/scatter` (ranked bars). Frozen: bugfix-only until removal gate; no new native widget types/surfaces. */
final class RankedBarView extends View {
    private final String title;
    private final JSONArray bars;
    private final String unit;
    private final String provenance;
    private final String source;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final TextPaint text = new TextPaint(Paint.ANTI_ALIAS_FLAG);
    private final int foreground, muted, primary, border, surface;

    RankedBarView(Context context, JSONObject spec, JSONObject palette) throws Exception {
        super(context);
        title = spec.optString("title", "Ranked bars");
        bars = spec.optJSONArray("bars");
        unit = spec.optString("unit", "");
        JSONObject data = spec.optJSONObject("data");
        provenance = data == null ? "live" : data.optString("provenance", "live");
        source = data == null ? "" : data.optString("source", "");
        foreground = Color.parseColor(palette.getString("text"));
        muted = Color.parseColor(palette.getString("text_muted"));
        primary = Color.parseColor(palette.getString("primary"));
        border = Color.parseColor(palette.getString("border"));
        surface = Color.parseColor(palette.getString("surface"));
        setContentDescription(title);
    }

    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }

    @Override protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        int width = getWidth(), height = getHeight();
        if (width <= 0 || height <= 0) return;
        paint.setStyle(Paint.Style.FILL); paint.setColor(surface);
        canvas.drawRoundRect(new RectF(0, 0, width, height), dp(12), dp(12), paint);
        paint.setStyle(Paint.Style.STROKE); paint.setStrokeWidth(dp(1)); paint.setColor(border);
        canvas.drawRoundRect(new RectF(dp(1), dp(1), width - dp(1), height - dp(1)), dp(12), dp(12), paint);
        int padX = dp(18), top = dp(14);
        text.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        text.setColor(foreground); text.setTextSize(dp(20));
        canvas.drawText(TextUtils.ellipsize(title, text, width - padX * 2, TextUtils.TruncateAt.END).toString(), padX, top + dp(22), text);
        if (bars == null || bars.length() == 0) {
            text.setTypeface(Typeface.DEFAULT); text.setColor(muted); text.setTextSize(dp(16));
            canvas.drawText("No data", padX, top + dp(58), text);
            return;
        }
        int rowsTop = top + dp(40), footer = dp(22);
        int available = Math.max(1, height - rowsTop - footer - dp(8));
        int count = Math.min(bars.length(), 8);
        int rowH = Math.max(dp(34), available / count);
        double max = 1.0;
        for (int i = 0; i < count; i++) {
            JSONObject bar = bars.optJSONObject(i);
            if (bar != null) max = Math.max(max, bar.optDouble("value", 0));
        }
        int labelW = Math.round((width - padX * 2) * 0.32f);
        int valueW = dp(86);
        int trackLeft = padX + labelW + dp(10);
        int trackRight = Math.max(trackLeft + dp(20), width - padX - valueW);
        int trackH = Math.max(dp(10), Math.min(dp(18), rowH / 3));
        for (int i = 0; i < count; i++) {
            JSONObject bar = bars.optJSONObject(i);
            if (bar == null) continue;
            int y = rowsTop + i * rowH;
            int centerY = y + rowH / 2;
            String label = bar.optString("label", "—");
            double value = bar.optDouble("value", 0);
            String valueText = (Math.rint(value) == value ? String.format(java.util.Locale.ROOT, "%.0f", value) : String.format(java.util.Locale.ROOT, "%.1f", value))
                + (unit.isEmpty() ? "" : " " + unit);
            text.setTypeface(Typeface.DEFAULT); text.setColor(muted); text.setTextSize(dp(16));
            canvas.drawText(TextUtils.ellipsize(label, text, labelW, TextUtils.TruncateAt.END).toString(), padX, centerY + dp(5), text);
            RectF track = new RectF(trackLeft, centerY - trackH / 2f, trackRight, centerY + trackH / 2f);
            paint.setStyle(Paint.Style.FILL); paint.setColor(border);
            canvas.drawRoundRect(track, trackH / 2f, trackH / 2f, paint);
            float fraction = (float) Math.max(0.0, Math.min(1.0, value / max));
            if (fraction > 0) {
                paint.setColor(primary);
                RectF fill = new RectF(trackLeft, track.top, trackLeft + Math.max(trackH, (trackRight - trackLeft) * fraction), track.bottom);
                canvas.drawRoundRect(fill, trackH / 2f, trackH / 2f, paint);
            }
            text.setColor(foreground); text.setTextSize(dp(16));
            String shown = TextUtils.ellipsize(valueText, text, valueW, TextUtils.TruncateAt.END).toString();
            canvas.drawText(shown, width - padX - text.measureText(shown), centerY + dp(5), text);
        }
        String footerText = ("sample".equals(provenance) || "demo".equals(provenance))
            ? "FIXTURE · " + (source.isEmpty() ? "canonical widget fixture" : source)
            : (source.isEmpty() ? "" : source);
        if (!footerText.isEmpty()) {
            text.setColor(muted); text.setTextSize(dp(11));
            canvas.drawText(TextUtils.ellipsize(footerText, text, width - padX * 2, TextUtils.TruncateAt.END).toString(), padX, height - dp(8), text);
        }
    }
}
