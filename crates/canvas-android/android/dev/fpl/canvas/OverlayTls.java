package dev.fpl.canvas;

import android.util.Log;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.URI;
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
import java.util.Locale;
import javax.net.ssl.KeyManagerFactory;
import javax.net.ssl.SNIHostName;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;
import org.json.JSONObject;

/**
 * Host-only HTTPS client for the overlay member. Documents/programs are fetched
 * by the Java host over the verified Mycelium overlay + anycast DNS + mTLS
 * device identity; page JavaScript never receives these credentials and never
 * performs network IO itself.
 */
final class OverlayTls {
    private static final String TAG = "CanvasMu";
    private static final String DNS_SERVER = "fd7a:115c:a1f0::53";
    private static final int MAX_BODY = 1024 * 1024;
    // Last-good anycast answers per host. The frontdoor DNS flapped
    // NXDOMAIN (rcode=3) for hysteresis.myc on 2026-12-20 while the
    // batty peer was down, emptying every Mu tile; a known-good address
    // plus mTLS host verification is safer than a blank panel.
    private static final java.util.Map<String, List<InetAddress>> LAST_GOOD =
        new java.util.concurrent.ConcurrentHashMap<>();

    private OverlayTls() {}

    static String fetch(String url, File files) throws Exception {
        return new String(fetchBytes(url, files), StandardCharsets.UTF_8);
    }

    static byte[] fetchBytes(String url, File files) throws Exception {
        URI uri = new URI(url);
        if (!"https".equalsIgnoreCase(uri.getScheme())) {
            throw new IllegalArgumentException("overlay fetch requires https");
        }
        String host = uri.getHost();
        if (host == null || host.isEmpty() || uri.getUserInfo() != null) {
            throw new IllegalArgumentException("overlay fetch needs a credential-free host");
        }
        int port = uri.getPort() > 0 ? uri.getPort() : 443;
        String path = uri.getRawPath();
        if (path == null || path.isEmpty()) path = "/";
        if (uri.getRawQuery() != null) path += "?" + uri.getRawQuery();
        waitUntilOverlayReady(15000);
        List<InetAddress> addresses = resolveWithRetry(host);
        if (addresses.isEmpty()) throw new IllegalStateException("overlay DNS returned no addresses for " + host);
        Exception last = null;
        for (InetAddress address : addresses) {
            try {
                byte[] body = get(address, port, host, path, files);
                Log.i(TAG, "GET " + url + " via " + address.getHostAddress() + " bytes=" + body.length);
                return body;
            } catch (Exception error) {
                last = error;
            }
        }
        throw last != null ? last : new IllegalStateException("overlay fetch failed");
    }

    private static void waitUntilOverlayReady(long timeoutMs) throws Exception {
        if (!OverlayBridge.available()) {
            throw new IllegalStateException("native overlay library unavailable");
        }
        long deadline = System.currentTimeMillis() + timeoutMs;
        Exception last = null;
        while (System.currentTimeMillis() < deadline) {
            try {
                String raw = OverlayBridge.status();
                JSONObject status = new JSONObject(raw == null || raw.isEmpty() ? "{}" : raw);
                String gateway = status.optString("gateway", "");
                if (status.optBoolean("ok", false) && !gateway.isEmpty()) return;
            } catch (Throwable error) {
                last = new Exception("overlay status unavailable", error);
            }
            Thread.sleep(250);
        }
        throw new IllegalStateException("overlay gateway not ready" + (last == null ? "" : ": " + last.getMessage()));
    }

    private static List<InetAddress> resolveWithRetry(String host) throws Exception {
        Exception last = null;
        for (int attempt = 0; attempt < 3; attempt++) {
            try {
                List<InetAddress> addresses = resolveViaAnycast(host);
                if (!addresses.isEmpty()) {
                    LAST_GOOD.put(host, addresses);
                    return addresses;
                }
                last = new IllegalStateException("overlay DNS returned no addresses for " + host);
            } catch (Exception error) {
                last = error;
                Log.w(TAG, "overlay DNS attempt " + (attempt + 1) + " failed host=" + host
                    + ": " + error.getMessage());
            }
            if (attempt < 2) Thread.sleep(400L * (attempt + 1));
        }
        List<InetAddress> cached = LAST_GOOD.get(host);
        if (cached != null && !cached.isEmpty()) {
            Log.w(TAG, "overlay DNS failing for " + host
                + "; reusing last-good addresses " + cached);
            return cached;
        }
        throw last != null ? last : new IllegalStateException("overlay DNS failed for " + host);
    }

    private static void skipDnsName(byte[] data, int[] offset) {
        while (offset[0] < data.length) {
            int length = data[offset[0]] & 0xff;
            if (length == 0) { offset[0]++; return; }
            if ((length & 0xc0) == 0xc0) { offset[0] += 2; return; }
            offset[0] += 1 + length;
        }
    }

    private static List<InetAddress> resolveViaAnycast(String name) throws Exception {
        byte[] query = new byte[512];
        int id = (int) (System.nanoTime() & 0xffff);
        query[0] = (byte) (id >> 8); query[1] = (byte) id;
        query[2] = 1;
        query[4] = 0; query[5] = 1;
        int offset = 12;
        for (String label : name.split("\\.")) {
            byte[] bytes = label.getBytes("US-ASCII");
            query[offset++] = (byte) bytes.length;
            System.arraycopy(bytes, 0, query, offset, bytes.length);
            offset += bytes.length;
        }
        query[offset++] = 0;
        query[offset++] = 0; query[offset++] = 28;
        query[offset++] = 0; query[offset++] = 1;
        java.net.DatagramSocket socket = new java.net.DatagramSocket();
        try {
            socket.setSoTimeout(3000);
            socket.connect(InetAddress.getByName(DNS_SERVER), 53);
            socket.send(new java.net.DatagramPacket(query, offset));
            byte[] response = new byte[1500];
            java.net.DatagramPacket packet = new java.net.DatagramPacket(response, response.length);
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
            List<InetAddress> addresses = new ArrayList<>();
            for (int i = 0; i < answers && cursor[0] + 12 <= length; i++) {
                skipDnsName(response, cursor);
                if (cursor[0] + 10 > length) break;
                int type = ((response[cursor[0]] & 0xff) << 8) | (response[cursor[0] + 1] & 0xff);
                int rdlen = ((response[cursor[0] + 8] & 0xff) << 8) | (response[cursor[0] + 9] & 0xff);
                cursor[0] += 10;
                if (cursor[0] + rdlen > length) break;
                if (type == 28 && rdlen == 16) {
                    addresses.add(InetAddress.getByAddress(Arrays.copyOfRange(response, cursor[0], cursor[0] + 16)));
                } else if (type == 1 && rdlen == 4) {
                    addresses.add(InetAddress.getByAddress(Arrays.copyOfRange(response, cursor[0], cursor[0] + 4)));
                }
                cursor[0] += rdlen;
            }
            return addresses;
        } finally {
            socket.close();
        }
    }

    private static String readFile(File file) throws Exception {
        try (InputStream input = new FileInputStream(file);
             ByteArrayOutputStream output = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096];
            int count;
            while ((count = input.read(buffer)) > 0) output.write(buffer, 0, count);
            return output.toString("UTF-8");
        }
    }

    private static SSLContext sslContext(File files, final String expectedHost) throws Exception {
        File caFile = new File(files, "overlay-ca.pem");
        if (!caFile.isFile()) throw new IllegalStateException("overlay CA missing");
        CertificateFactory factory = CertificateFactory.getInstance("X.509");
        Collection<? extends Certificate> certs = factory.generateCertificates(
            new ByteArrayInputStream(readFile(caFile).getBytes(StandardCharsets.UTF_8)));
        KeyStore trustStore = KeyStore.getInstance("PKCS12");
        trustStore.load(null, null);
        int index = 0;
        for (Certificate cert : certs) trustStore.setCertificateEntry("ca-" + (index++), cert);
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
                                && expectedHost.equalsIgnoreCase(String.valueOf(entry.get(1)))) {
                            matched = true;
                        }
                    }
                }
                if (!matched) throw new CertificateException("certificate does not name " + expectedHost);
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
            key = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
            key.init(identity, password.toCharArray());
        }
        SSLContext context = SSLContext.getInstance("TLS");
        context.init(key == null ? null : key.getKeyManagers(),
            new TrustManager[] { hostChecked }, null);
        return context;
    }

    private static byte[] get(InetAddress address, int port, String host, String path, File files) throws Exception {
        SSLContext context = sslContext(files, host);
        SSLSocket socket = (SSLSocket) context.getSocketFactory().createSocket();
        try {
            socket.connect(new InetSocketAddress(address, port), 8000);
            SSLParameters params = socket.getSSLParameters();
            params.setServerNames(Collections.singletonList(new SNIHostName(host)));
            socket.setSSLParameters(params);
            socket.setSoTimeout(8000);
            socket.startHandshake();
            String request = "GET " + path + " HTTP/1.1\r\n"
                + "Host: " + host + "\r\n"
                + "User-Agent: CanvasMu/1\r\n"
                + "Accept: text/html,application/javascript,text/plain,application/json\r\n"
                + "Accept-Encoding: identity\r\n"
                + "Connection: close\r\n\r\n";
            socket.getOutputStream().write(request.getBytes("US-ASCII"));
            socket.getOutputStream().flush();
            ByteArrayOutputStream raw = new ByteArrayOutputStream();
            byte[] buffer = new byte[4096];
            int count;
            while ((count = socket.getInputStream().read(buffer)) > 0 && raw.size() < MAX_BODY) {
                raw.write(buffer, 0, count);
            }
            byte[] data = raw.toByteArray();
            int split = -1;
            for (int i = 0; i + 3 < data.length; i++) {
                if (data[i] == '\r' && data[i + 1] == '\n' && data[i + 2] == '\r' && data[i + 3] == '\n') {
                    split = i;
                    break;
                }
            }
            if (split < 0) throw new IllegalStateException("malformed HTTP response");
            String head = new String(data, 0, split, StandardCharsets.US_ASCII);
            String[] lines = head.split("\r\n");
            String[] statusParts = lines[0].split(" ");
            int code = statusParts.length > 1 ? Integer.parseInt(statusParts[1]) : 0;
            if (code != 200) throw new IllegalStateException("HTTP " + code + " from " + host + path);
            boolean chunked = head.toLowerCase(Locale.ROOT).contains("transfer-encoding: chunked");
            byte[] bodyBytes = Arrays.copyOfRange(data, split + 4, data.length);
            if (chunked) bodyBytes = decodeChunked(bodyBytes);
            return bodyBytes;
        } finally {
            try { socket.close(); } catch (Exception ignored) {}
        }
    }

    private static byte[] decodeChunked(byte[] data) throws Exception {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        int index = 0;
        while (index < data.length) {
            int lineEnd = index;
            while (lineEnd + 1 < data.length && !(data[lineEnd] == '\r' && data[lineEnd + 1] == '\n')) lineEnd++;
            if (lineEnd + 1 >= data.length) break;
            String sizeLine = new String(data, index, lineEnd - index, StandardCharsets.US_ASCII).trim();
            int semi = sizeLine.indexOf(';');
            if (semi >= 0) sizeLine = sizeLine.substring(0, semi);
            int size = Integer.parseInt(sizeLine.trim(), 16);
            index = lineEnd + 2;
            if (size == 0) break;
            if (index + size > data.length) throw new IllegalStateException("truncated chunked body");
            out.write(data, index, size);
            index += size + 2;
        }
        return out.toByteArray();
    }
}
