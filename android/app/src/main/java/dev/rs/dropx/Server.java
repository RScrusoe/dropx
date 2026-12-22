package dev.rs.dropx;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

final class Server {
    final String base;
    final String key;

    private Server(String base, String key) {
        this.base = base;
        this.key = key;
    }

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("dropx", Context.MODE_PRIVATE);
    }

    private static final int MAX_RECENT = 5;

    static String address(Context c) {
        return prefs(c).getString("address", "");
    }

    static List<String> recentAddresses(Context c) {
        List<String> recent = new ArrayList<>();
        for (String a : prefs(c).getString("recents", "").split("\n")) {
            if (!a.isEmpty()) recent.add(a);
        }
        return recent;
    }

    static void saveAddress(Context c, String typed) {
        String address = typed.trim().replaceFirst("^https?://", "").replaceAll("/+$", "");
        if (address.isEmpty()) return;
        List<String> recent = recentAddresses(c);
        recent.remove(address);
        recent.add(0, address);
        while (recent.size() > MAX_RECENT) recent.remove(recent.size() - 1);
        prefs(c).edit().putString("address", address).putString("recents", String.join("\n", recent)).apply();
    }

    /** True while the app should keep quiet: the user disconnected and has not connected or sent since. */
    static boolean disconnected(Context c) {
        return prefs(c).getBoolean("disconnected", false);
    }

    static void setDisconnected(Context c, boolean disconnected) {
        prefs(c).edit().putBoolean("disconnected", disconnected).apply();
    }

    static Server load(Context c) {
        SharedPreferences p = prefs(c);
        String url = p.getString("address", "").trim();
        while (url.endsWith("/")) url = url.substring(0, url.length() - 1);
        if (!url.isEmpty() && !url.contains("://")) url = "http://" + url;
        if (!url.isEmpty() && Uri.parse(url).getPort() < 0) url = url + ":3923";
        return new Server(url, p.getString("key", "").trim());
    }

    boolean isSet() {
        return !base.isEmpty();
    }

    HttpURLConnection open(String pathAndQuery) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(base + pathAndQuery).openConnection();
        c.setConnectTimeout(8000);
        c.setReadTimeout(60000);
        if (!key.isEmpty()) c.setRequestProperty("PW", key);
        return c;
    }

    /** Asks the Mac server to stop. Best-effort with short timeouts; true if it answered. */
    boolean stop() {
        HttpURLConnection c = null;
        try {
            c = open("/.dropx-ctl/stop");
            c.setConnectTimeout(3000);
            c.setReadTimeout(3000);
            c.setRequestMethod("PUT");
            c.setDoOutput(true);
            c.getOutputStream().close();
            return c.getResponseCode() < 400;
        } catch (IOException e) {
            return false;
        } finally {
            if (Objects.nonNull(c)) c.disconnect();
        }
    }

    /** Puts text in the Mac's clipboard inbox at /.dropx-ctl/clip/&lt;stamp&gt;.txt. True if the server took it. */
    boolean putClip(String text) {
        HttpURLConnection c = null;
        try {
            c = open("/.dropx-ctl/clip/" + System.currentTimeMillis() + ".txt");
            c.setConnectTimeout(8000);
            c.setReadTimeout(8000);
            c.setRequestMethod("PUT");
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type", "text/plain; charset=utf-8");
            byte[] body = text.getBytes(StandardCharsets.UTF_8);
            c.setFixedLengthStreamingMode(body.length);
            try (OutputStream out = c.getOutputStream()) {
                out.write(body);
            }
            return c.getResponseCode() < 400;
        } catch (IOException e) {
            return false;
        } finally {
            if (Objects.nonNull(c)) c.disconnect();
        }
    }

    static String readBody(HttpURLConnection c) throws IOException {
        InputStream in = c.getResponseCode() >= 400 ? c.getErrorStream() : c.getInputStream();
        if (in == null) return "";
        try (in) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
            return out.toString("UTF-8");
        }
    }

    static String size(long bytes) {
        if (bytes < 1024) return bytes + " B";
        String[] units = {"KB", "MB", "GB", "TB"};
        double v = bytes;
        int i = -1;
        while (v >= 1024 && i < units.length - 1) {
            v /= 1024;
            i++;
        }
        return String.format(v < 10 ? "%.1f %s" : "%.0f %s", v, units[i]);
    }
}
