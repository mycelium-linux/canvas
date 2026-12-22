package dev.fpl.canvas;

import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;

/** Explicit test/enrollment entry point; starts the overlay VpnService and exits. */
public final class OverlayProbeActivity extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        Intent service = new Intent(this, OverlayVpnService.class);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) startForegroundService(service);
        else startService(service);
        Log.i(OverlayVpnService.TAG, "OverlayProbeActivity started overlay service");
        finish();
    }
}
