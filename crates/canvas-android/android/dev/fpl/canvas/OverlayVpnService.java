package dev.fpl.canvas;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.content.Intent;
import android.net.VpnService;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.util.Log;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.security.cert.Certificate;
import java.security.cert.CertificateException;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.List;

import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.KeyManagerFactory;
import javax.net.ssl.SNIHostName;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;

/**
 * FireTV Mycelium overlay member. The TV's own device key derives its overlay
 * identity; this VpnService routes the overlay prefix and static anycast DNS
 * address into the userspace iroh-tun peer maintained by canvas_overlay.so.
 */
public final class OverlayVpnService extends VpnService {
    public static final String TAG = "CanvasOverlay";
    private static final String CHANNEL = "canvas-overlay";
    private static final int NOTICE = 4201;
    private static final String OVERLAY_PREFIX = "fd7a:115c:a1f0::";
    private static final String DNS_SERVER = "fd7a:115c:a1f0::53";

    private static volatile OverlayVpnService ACTIVE;
    private ParcelFileDescriptor tun;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private String lastStatus = "";
    private boolean probing;
    private long lastFailoverLog;
    private String lastGateway;

    private final Runnable poll = new Runnable() {
        @Override public void run() {
            if (tun == null) return;
            String status = OverlayBridge.nativeStatus();
            if (!status.equals(lastStatus)) {
                lastStatus = status;
                Log.i(TAG, "STATUS " + status);
                try {
                    JSONObject value = new JSONObject(status);
                    String gateway = value.optString("gateway", "");
                    if (!gateway.isEmpty() && !gateway.equals(lastGateway)) {
                        Log.i(TAG, "GATEWAY_SELECTED " + gateway
                            + " rtt_ms=" + value.opt("gateway_rtt_ms"));
                        lastGateway = gateway;
                    } else if (gateway.isEmpty() && !lastGateway.isEmpty()
                            && System.currentTimeMillis() - lastFailoverLog > 2000) {
                        lastFailoverLog = System.currentTimeMillis();
                        Log.i(TAG, "GATEWAY_WITHDRAWN " + lastGateway + " waiting for healthy peer");
                        lastGateway = "";
                    }
                } catch (Exception ignored) {}
            }
            handler.postDelayed(this, 1000);
        }
    };

    private final Runnable probeTask = new Runnable() {
        @Override public void run() {
            if (tun == null) return;
            if (!probing) {
                probing = true;
                final String status = OverlayBridge.nativeStatus();
                new Thread(() -> {
                    try {
                        runProbe(status);
                    } finally {
                        probing = false;
                    }
                }, "canvas-overlay-probe").start();
            }
            handler.postDelayed(this, 4000);
        }
    };

    private static String readFile(File file) throws Exception {
        try (InputStream input = new FileInputStream(file);
             ByteArrayOutputStream output = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096];
            int count;
            while ((count = input.read(buffer)) > 0) output.write(buffer, 0, count);
            return output.toString("UTF-8");
        }
    }

    private void ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationManager manager = getSystemService(NotificationManager.class);
            if (manager.getNotificationChannel(CHANNEL) == null) {
                NotificationChannel channel = new NotificationChannel(
                    CHANNEL, "Mycelium overlay", NotificationManager.IMPORTANCE_LOW);
                manager.createNotificationChannel(channel);
            }
        }
    }

    private Notification notification() {
        Notification.Builder builder;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            builder = new Notification.Builder(this, CHANNEL);
        } else {
            builder = new Notification.Builder(this);
        }
        return builder
            .setContentTitle("Mycelium overlay")
            .setContentText("FireTV joined hysteresis.myc overlay")
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setOngoing(true)
            .build();
    }

    public static boolean protectFd(int fd) {
        OverlayVpnService active = ACTIVE;
        if (active == null) return false;
        try { return active.protect(fd); } catch (Throwable ignored) { return false; }
    }

    @Override public void onCreate() {
        super.onCreate();
        ensureChannel();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        ACTIVE = this;
        startForeground(NOTICE, notification());
        if (tun != null) return START_STICKY;
        try {
            File files = getFilesDir();
            String secret = readFile(new File(files, "overlay.key")).trim().replaceAll("\\s+", "");
            JSONObject config = new JSONObject(readFile(new File(files, "overlay.json")));
            config.put("secret", secret);
            String infoJson = OverlayBridge.nativeInfo(secret);
            Log.i(TAG, "IDENTITY " + infoJson);
            JSONObject info = new JSONObject(infoJson);
            if (!info.optBoolean("ok")) throw new IllegalStateException("identity: " + infoJson);
            String overlayAddress = info.getString("overlay_address");
            if (VpnService.prepare(this) != null) {
                throw new IllegalStateException("VPN consent not granted for this app");
            }
            Builder builder = new Builder();
            builder.setSession("Mycelium Overlay");
            builder.setMtu(1280);
            builder.setBlocking(true);
            builder.addAddress(overlayAddress, 128);
            builder.addRoute(OVERLAY_PREFIX, 48);
            builder.addDnsServer(InetAddress.getByName(DNS_SERVER));
            tun = builder.establish();
            if (tun == null) throw new IllegalStateException("VpnService establish returned null");
            String started = OverlayBridge.nativeStart(tun.getFd(), config.toString());
            Log.i(TAG, "START overlay_address=" + overlayAddress + " dns_server=" + DNS_SERVER
                + " route=" + OVERLAY_PREFIX + "/48" + " result=" + started);
            handler.postDelayed(poll, 500);
            handler.postDelayed(probeTask, 2500);
            return START_STICKY;
        } catch (Exception error) {
            Log.e(TAG, "START_FAILED " + error, error);
            stopSelf();
            return START_NOT_STICKY;
        }
    }

    private SSLContext sslContext(File files) throws Exception {
        List<Certificate> trusted = new ArrayList<>();
        File caFile = new File(files, "overlay-ca.pem");
        if (caFile.isFile()) {
            CertificateFactory factory = CertificateFactory.getInstance("X.509");
            Collection<? extends Certificate> certs =
                factory.generateCertificates(new ByteArrayInputStream(readFile(caFile).getBytes(StandardCharsets.UTF_8)));
            trusted.addAll(certs);
        }
        KeyStore trustStore = KeyStore.getInstance("PKCS12");
        trustStore.load(null, null);
        int index = 0;
        for (Certificate cert : trusted) trustStore.setCertificateEntry("ca-" + (index++), cert);
        TrustManagerFactory trust = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
        trust.init(trustStore);
        X509TrustManager baseTrust = null;
        for (TrustManager manager : trust.getTrustManagers()) {
            if (manager instanceof X509TrustManager) { baseTrust = (X509TrustManager) manager; break; }
        }
        if (baseTrust == null) throw new IllegalStateException("no X509 trust manager");
        final X509TrustManager delegate = baseTrust;
        TrustManager hostChecked = new X509TrustManager() {
            @Override public void checkClientTrusted(X509Certificate[] chain, String authType) throws CertificateException {
                delegate.checkClientTrusted(chain, authType);
            }
            @Override public void checkServerTrusted(X509Certificate[] chain, String authType) throws CertificateException {
                delegate.checkServerTrusted(chain, authType);
                boolean matched = false;
                for (X509Certificate cert : chain) {
                    Collection<List<?>> names = cert.getSubjectAlternativeNames();
                    if (names == null) continue;
                    for (List<?> entry : names) {
                        if (entry.size() >= 2 && Integer.valueOf(2).equals(entry.get(0))
                                && "hysteresis.myc".equalsIgnoreCase(String.valueOf(entry.get(1)))) {
                            matched = true;
                        }
                    }
                }
                if (!matched) throw new CertificateException("certificate does not name hysteresis.myc");
            }
            @Override public X509Certificate[] getAcceptedIssuers() { return delegate.getAcceptedIssuers(); }
        };

        KeyManagerFactory key = null;
        File p12 = new File(files, "overlay-client.p12");
        if (p12.isFile()) {
            String password = "changeit";
            File passFile = new File(files, "overlay-p12.pass");
            if (passFile.isFile()) password = readFile(passFile).trim();
            KeyStore identity = KeyStore.getInstance("PKCS12");
            try (InputStream input = new FileInputStream(p12)) {
                identity.load(input, password.toCharArray());
            }
            java.util.Enumeration<String> aliases = identity.aliases();
            while (aliases.hasMoreElements()) {
                String alias = aliases.nextElement();
                Certificate cert = identity.getCertificate(alias);
                if (cert instanceof X509Certificate) {
                    Log.i(TAG, "DEVICE_IDENTITY subject=" + ((X509Certificate) cert).getSubjectDN()
                        + " issuer=" + ((X509Certificate) cert).getIssuerDN()
                        + " serial=" + ((X509Certificate) cert).getSerialNumber().toString(16));
                }
            }
            key = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
            key.init(identity, password.toCharArray());
        }
        SSLContext context = SSLContext.getInstance("TLS");
        context.init(key == null ? null : key.getKeyManagers(),
            new TrustManager[] { hostChecked }, null);
        return context;
    }

    private static void skipDnsName(byte[] data, int[] offset) {
        while (offset[0] < data.length) {
            int length = data[offset[0]] & 0xff;
            if (length == 0) { offset[0]++; return; }
            if ((length & 0xc0) == 0xc0) { offset[0] += 2; return; }
            offset[0] += 1 + length;
        }
    }

    private List<String> resolveViaAnycast(String name) throws Exception {
        byte[] query = new byte[512];
        int id = (int)(System.nanoTime() & 0xffff);
        query[0] = (byte)(id >> 8); query[1] = (byte)id;
        query[2] = 1; // RD
        query[4] = 0; query[5] = 1; // one question
        int offset = 12;
        for (String label : name.split("\\.")) {
            byte[] bytes = label.getBytes("US-ASCII");
            query[offset++] = (byte)bytes.length;
            System.arraycopy(bytes, 0, query, offset, bytes.length);
            offset += bytes.length;
        }
        query[offset++] = 0;
        query[offset++] = 0; query[offset++] = 28; // AAAA
        query[offset++] = 0; query[offset++] = 1;  // IN
        DatagramSocket socket = new DatagramSocket();
        try {
            socket.setSoTimeout(3000);
            socket.connect(InetAddress.getByName(DNS_SERVER), 53);
            socket.send(new DatagramPacket(query, offset));
            byte[] response = new byte[1500];
            DatagramPacket packet = new DatagramPacket(response, response.length);
            socket.receive(packet);
            int length = packet.getLength();
            if (length < 12) throw new IllegalStateException("short DNS response");
            int rcode = response[3] & 0x0f;
            if (rcode != 0) throw new IllegalStateException("DNS rcode=" + rcode);
            int questions = ((response[4] & 0xff) << 8) | (response[5] & 0xff);
            int answers = ((response[6] & 0xff) << 8) | (response[7] & 0xff);
            int[] cursor = new int[] { 12 };
            for (int i = 0; i < questions; i++) {
                skipDnsName(response, cursor);
                cursor[0] += 4;
            }
            List<String> addresses = new ArrayList<>();
            for (int i = 0; i < answers && cursor[0] + 12 <= length; i++) {
                skipDnsName(response, cursor);
                if (cursor[0] + 10 > length) break;
                int type = ((response[cursor[0]] & 0xff) << 8) | (response[cursor[0] + 1] & 0xff);
                int rdlen = ((response[cursor[0] + 8] & 0xff) << 8) | (response[cursor[0] + 9] & 0xff);
                cursor[0] += 10;
                if (cursor[0] + rdlen > length) break;
                if (type == 28 && rdlen == 16) {
                    addresses.add(InetAddress.getByAddress(Arrays.copyOfRange(response, cursor[0], cursor[0] + 16)).getHostAddress());
                } else if (type == 1 && rdlen == 4) {
                    addresses.add(InetAddress.getByAddress(Arrays.copyOfRange(response, cursor[0], cursor[0] + 4)).getHostAddress());
                }
                cursor[0] += rdlen;
            }
            return addresses;
        } finally {
            socket.close();
        }
    }

    private String httpsProbe(String address, File files, boolean hasIdentity) throws Exception {
        SSLContext context = sslContext(files);
        SSLSocket socket = (SSLSocket) context.getSocketFactory().createSocket();
        socket.connect(new InetSocketAddress(InetAddress.getByName(address), 443), 6000);
        SSLParameters params = socket.getSSLParameters();
        params.setServerNames(Collections.singletonList(new SNIHostName("hysteresis.myc")));
        socket.setSSLParameters(params);
        socket.setSoTimeout(6000);
        socket.startHandshake();
        String request = "GET /health HTTP/1.1\r\nHost: hysteresis.myc\r\nConnection: close\r\n\r\n";
        socket.getOutputStream().write(request.getBytes("US-ASCII"));
        socket.getOutputStream().flush();
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        byte[] buffer = new byte[2048];
        int count;
        while ((count = socket.getInputStream().read(buffer)) > 0 && output.size() < 8192) {
            output.write(buffer, 0, count);
        }
        socket.close();
        String response = output.toString("UTF-8");
        int split = response.indexOf("\r\n\r\n");
        String head = split >= 0 ? response.substring(0, split) : response;
        String body = split >= 0 ? response.substring(split + 4) : "";
        int code = 0;
        String[] lines = head.split("\r\n");
        if (lines.length > 0) {
            String[] parts = lines[0].split(" ");
            if (parts.length > 1) code = Integer.parseInt(parts[1]);
        }
        return code + " body=" + body.replace('\n', ' ');
    }

    private void runProbe(String status) {
        try {
            List<String> resolved = resolveViaAnycast("hysteresis.myc");
            if (resolved.isEmpty()) throw new IllegalStateException("DNS returned no addresses");
            File files = getFilesDir();
            boolean hasIdentity = new File(files, "overlay-client.p12").isFile();
            String result = null;
            for (String address : resolved) {
                try {
                    result = httpsProbe(address, files, hasIdentity);
                    resolved = Collections.singletonList(address);
                    break;
                } catch (Exception firstError) {
                    result = "error=" + firstError;
                }
            }
            JSONObject current = new JSONObject(status);
            Log.i(TAG, "PROBE dns_server=" + DNS_SERVER + " resolved=" + resolved
                + " gateway=" + (current.isNull("gateway") ? "" : current.optString("gateway", ""))
                + " rtt_ms=" + (current.isNull("gateway_rtt_ms") ? "" : current.opt("gateway_rtt_ms"))
                + " device_auth=" + (hasIdentity ? "mTLS-device-cert" : "none")
                + " https=" + result);
        } catch (Exception error) {
            Log.e(TAG, "PROBE_FAILED dns_server=" + DNS_SERVER + " " + error, error);
        }
    }

    @Override public void onRevoke() {
        stopOverlay();
        super.onRevoke();
    }

    @Override public void onDestroy() {
        stopOverlay();
        super.onDestroy();
    }

    private void stopOverlay() {
        handler.removeCallbacksAndMessages(null);
        try { OverlayBridge.nativeStop(); } catch (Throwable ignored) {}
        if (tun != null) {
            try { tun.close(); } catch (Exception ignored) {}
            tun = null;
        }
        stopForeground(true);
        Log.i(TAG, "STOP");
    }
}
