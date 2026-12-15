package dev.fpl.canvas;

import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import org.json.JSONArray;
import org.json.JSONObject;

/** Read-only platform decoder capability probe. No codec is opened or configured. */
final class NativeDecode {
    private NativeDecode() {}

    private static boolean software(MediaCodecInfo info) {
        String name = info.getName();
        return name.startsWith("OMX.google.")
            || name.startsWith("c2.android.")
            || name.startsWith("OMX.SEC.avc.sw")
            || name.startsWith("OMX.SEC.hevc.sw");
    }

    private static boolean supports(MediaCodecInfo info, String mime) {
        for (String type : info.getSupportedTypes()) {
            if (type.equalsIgnoreCase(mime)) return true;
        }
        return false;
    }

    /** Bounded JSON matching canvas.session-resource.v1 DecodeProfile. */
    static String describe() {
        JSONArray codecs = new JSONArray();
        boolean h264 = false, hevc = false, hardware = false;
        String h264Name = null, hevcName = null;
        try {
            for (MediaCodecInfo info : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
                if (info == null || info.isEncoder() || software(info)) continue;
                if (supports(info, "video/avc")) { h264 = true; hardware = true; if (h264Name == null) h264Name = info.getName(); }
                if (supports(info, "video/hevc")) { hevc = true; hardware = true; if (hevcName == null) hevcName = info.getName(); }
            }
        } catch (RuntimeException ignored) {
            // A platform that cannot enumerate codecs is reported honestly below.
        }
        if (h264) codecs.put("h264");
        if (hevc) codecs.put("hevc");
        JSONObject profile = new JSONObject();
        try {
            profile.put("backend", "platform_native");
            profile.put("codecs", codecs);
            profile.put("hardware_required", hardware);
            profile.put("low_latency", hardware);
            profile.put("max_width", 1920);
            profile.put("max_height", 1080);
            profile.put("h264_decoder", h264Name == null ? JSONObject.NULL : h264Name);
            profile.put("hevc_decoder", hevcName == null ? JSONObject.NULL : hevcName);
        } catch (Exception ignored) {
            return "{\"backend\":\"platform_native\",\"codecs\":[],\"hardware_required\":false,"
                + "\"low_latency\":false,\"max_width\":1920,\"max_height\":1080}";
        }
        return profile.toString();
    }
}
