package dev.fpl.canvas;

import android.content.Context;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.style.BackgroundColorSpan;
import android.text.style.ForegroundColorSpan;
import android.text.style.RelativeSizeSpan;
import android.text.style.StyleSpan;
import android.text.style.TypefaceSpan;
import android.view.Gravity;
import android.view.KeyEvent;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;

/** Native adapter for the shared rich_card primitive; content stays owner-authored. */
@Deprecated
/** LEGACY native fallback for Mu `soil.mu.rich_card.v1` / `canvas.widget.v2 rich_card`. Frozen: bugfix-only until removal gate; no new native widget types/surfaces. */
final class RichCardView extends LinearLayout {
    private final TextView heading;
    private final TextView body;
    private final TextView footer;
    private final int foreground, muted, info;
    private final int dp16;
    private String lastTitle = "", lastBody = "", lastFormat = "";

    RichCardView(Context context, JSONObject spec, JSONObject palette) throws Exception {
        super(context);
        setOrientation(VERTICAL);
        dp16 = dp(12);
        setPadding(dp16, dp16, dp16, dp16);
        foreground = Color.parseColor(palette.getString("text"));
        muted = Color.parseColor(palette.getString("text_muted"));
        info = Color.parseColor(palette.getString("info"));
        GradientDrawable shape = new GradientDrawable();
        int surface = Color.parseColor(palette.getString("surface"));
        shape.setColor(Color.argb(218, Color.red(surface), Color.green(surface), Color.blue(surface)));
        shape.setCornerRadius(dp(12));
        shape.setStroke(dp(2), Color.parseColor(palette.getString("border")));
        setBackground(shape);

        heading = new TextView(context);
        heading.setTextColor(foreground);
        heading.setTextSize(27);
        heading.setMaxLines(2);
        heading.setEllipsize(android.text.TextUtils.TruncateAt.END);
        heading.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        heading.setIncludeFontPadding(false);
        addView(heading, new LayoutParams(-1, -2));

        body = new TextView(context);
        body.setTextSize(20);
        body.setPadding(0, dp(8), 0, dp(8));
        body.setLineSpacing(dp(1), 1.0f);
        body.setGravity(Gravity.TOP | Gravity.LEFT);
        ScrollView scroll = new ScrollView(context);
        scroll.setFocusable(true);
        scroll.setFocusableInTouchMode(true);
        scroll.setFillViewport(true);
        scroll.addView(body, new ScrollView.LayoutParams(-1, -2));
        scroll.setOnKeyListener((view, key, event) -> {
            if (event.getAction() != KeyEvent.ACTION_DOWN) return false;
            if (key != KeyEvent.KEYCODE_DPAD_UP && key != KeyEvent.KEYCODE_DPAD_DOWN) return false;
            int direction = key == KeyEvent.KEYCODE_DPAD_UP ? -1 : 1;
            int before = scroll.getScrollY();
            scroll.smoothScrollBy(0, direction * dp(54));
            // At the boundary let Android move focus to other workspace controls.
            return direction < 0 ? before > 0 : scroll.canScrollVertically(1);
        });
        addView(scroll, new LayoutParams(-1, 0, 1));

        footer = new TextView(context);
        footer.setTextColor(muted);
        footer.setTextSize(11);
        addView(footer, new LayoutParams(-1, -2));
        apply(spec);
    }

    private void apply(JSONObject spec) throws Exception {
        String title = spec.optString("title", "");
        String text = spec.optString("body", "");
        String format = spec.optString("format", "markdown");
        if (!title.equals(lastTitle)) { heading.setText(title); lastTitle = title; }
        if (!text.equals(lastBody) || !format.equals(lastFormat)) {
            lastFormat = format;
            lastBody = text;
            boolean code = format.equals("code") || format.equals("diff") || format.equals("code_block");
            if (format.equals("diff")) {
                SpannableStringBuilder diff = new SpannableStringBuilder();
                for (String line : text.split("\n", -1)) {
                    int start = diff.length();
                    diff.append(line);
                    int color = line.startsWith("+") ? Color.parseColor("#7af0cf")
                        : line.startsWith("-") ? Color.parseColor("#ff9e9e") : foreground;
                    diff.setSpan(new ForegroundColorSpan(color), start, diff.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    diff.setSpan(new TypefaceSpan("monospace"), start, diff.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    diff.append("\n");
                }
                body.setTypeface(Typeface.MONOSPACE);
                body.setTextColor(foreground);
                body.setText(diff);
            } else if (code) {
                body.setTypeface(Typeface.MONOSPACE);
                body.setTextColor(format.equals("diff") ? info : Color.parseColor("#d6f3ea"));
                body.setText(text);
            } else {
                body.setTypeface(Typeface.DEFAULT);
                body.setTextColor(foreground);
                body.setText(markdown(text, title));
            }
        }
        JSONArray citations = spec.optJSONArray("citations");
        StringBuilder labels = new StringBuilder();
        if (citations != null) for (int i = 0; i < citations.length(); i++) {
            if (labels.length() > 0) labels.append(" · ");
            labels.append(citations.getJSONObject(i).getString("label"));
        }
        footer.setText(labels.length() == 0 ? "" : labels.toString());
        footer.setVisibility(labels.length() == 0 ? GONE : VISIBLE);
    }

    private static String norm(String s) {
        return s == null ? "" : s.toLowerCase().replaceAll("[^a-z0-9]+", " ").trim();
    }

    private SpannableStringBuilder markdown(String source, String title) {
        SpannableStringBuilder out = new SpannableStringBuilder();
        String[] lines = (source == null ? "" : source).replace("\r\n", "\n").replace('\r', '\n').split("\n", -1);
        String titleKey = norm(title);
        boolean seenTitle = false;
        boolean inCode = false;
        List<String> code = new ArrayList<>();
        for (int li = 0; li < lines.length; li++) {
            String line = lines[li];
            if (line.trim().startsWith("```")) {
                if (!inCode) {
                    inCode = true;
                    code.clear();
                } else {
                    flushCode(out, code);
                    inCode = false;
                }
                continue;
            }
            if (inCode) { code.add(line); continue; }
            String trimmed = line.trim();
            if (trimmed.isEmpty()) {
                if (out.length() > 0 && out.charAt(out.length() - 1) != '\n') out.append("\n");
                continue;
            }
            if (trimmed.matches("^(-{3,}|\\*{3,}|_{3,})$")) {
                out.append("────────────────────\n");
                continue;
            }
            int heading = 0;
            while (heading < trimmed.length() && heading < 6 && trimmed.charAt(heading) == '#') heading++;
            if (heading > 0 && heading < trimmed.length() && trimmed.charAt(heading) == ' ') {
                String text = trimmed.substring(heading + 1).trim();
                if (!seenTitle && heading == 1 && norm(text).equals(titleKey)) { seenTitle = true; continue; }
                int start = out.length();
                out.append(text);
                out.setSpan(new StyleSpan(Typeface.BOLD), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                out.setSpan(new RelativeSizeSpan(heading == 1 ? 1.30f : heading == 2 ? 1.16f : 1.05f),
                    start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                out.setSpan(new ForegroundColorSpan(Color.parseColor("#f4f8fb")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                out.append("\n");
                continue;
            }
            if (trimmed.startsWith("> ")) {
                int start = out.length();
                out.append("▎ ").append(inline(trimmed.substring(2), muted));
                out.setSpan(new ForegroundColorSpan(muted), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                out.append("\n");
                continue;
            }
            if (trimmed.startsWith("- ") || trimmed.startsWith("* ") || trimmed.startsWith("+ ")) {
                out.append("• ").append(inline(trimmed.substring(2), foreground)).append("\n");
                continue;
            }
            if (trimmed.matches("^\\d+[.)]\\s+.*")) {
                out.append(inline(trimmed, foreground)).append("\n");
                continue;
            }
            out.append(inline(trimmed, foreground)).append("\n");
        }
        if (inCode && !code.isEmpty()) flushCode(out, code);
        return out;
    }

    private void flushCode(SpannableStringBuilder out, List<String> code) {
        String text = android.text.TextUtils.join("\n", code);
        int start = out.length();
        out.append(text).append("\n");
        out.setSpan(new TypefaceSpan("monospace"), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        out.setSpan(new BackgroundColorSpan(Color.parseColor("#E00E1720")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        out.setSpan(new ForegroundColorSpan(Color.parseColor("#d6f3ea")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        out.setSpan(new RelativeSizeSpan(0.86f), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        out.append("\n");
    }

    private CharSequence inline(String raw, int baseColor) {
        SpannableStringBuilder out = new SpannableStringBuilder();
        int i = 0;
        while (i < raw.length()) {
            char c = raw.charAt(i);
            if (c == '`') {
                int end = raw.indexOf('`', i + 1);
                if (end > i) {
                    int start = out.length();
                    out.append(raw.substring(i + 1, end));
                    out.setSpan(new TypefaceSpan("monospace"), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    out.setSpan(new BackgroundColorSpan(Color.parseColor("#CC1F2F3E")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    out.setSpan(new ForegroundColorSpan(Color.parseColor("#9ff3dc")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    i = end + 1;
                    continue;
                }
            }
            if (raw.startsWith("**", i)) {
                int end = raw.indexOf("**", i + 2);
                if (end > i) {
                    int start = out.length();
                    out.append(raw.substring(i + 2, end));
                    out.setSpan(new StyleSpan(Typeface.BOLD), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    i = end + 2;
                    continue;
                }
            }
            if (c == '[') {
                int close = raw.indexOf(']', i + 1);
                if (close > i && close + 1 < raw.length() && raw.charAt(close + 1) == '(') {
                    int end = raw.indexOf(')', close + 2);
                    if (end > close) {
                        int start = out.length();
                        out.append(raw.substring(i + 1, close));
                        out.setSpan(new ForegroundColorSpan(Color.parseColor("#83c7ff")), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                        i = end + 1;
                        continue;
                    }
                }
            }
            if (c == '*') {
                int end = raw.indexOf('*', i + 1);
                if (end > i) {
                    int start = out.length();
                    out.append(raw.substring(i + 1, end));
                    out.setSpan(new StyleSpan(Typeface.ITALIC), start, out.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    i = end + 1;
                    continue;
                }
            }
            out.append(c);
            i++;
        }
        return out;
    }

    /** Update values without losing focus, scroll position or sibling GPU views. */
    void update(JSONObject spec, JSONObject palette) throws Exception { apply(spec); }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
