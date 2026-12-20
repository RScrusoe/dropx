package dev.rs.dropx;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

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
        return prefs(c).getString("url", "");
    }

    static List<String> recentAddresses(Context c) {
        List<String> recent = new ArrayList<>();
        for (String a : prefs(c).getString("recent", "").split("\n")) {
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
        prefs(c).edit().putString("url", address).putString("recent", String.join("\n", recent)).apply();
    }

    static Server load(Context c) {
        SharedPreferences p = prefs(c);
        String url = p.getString("url", "").trim();
        while (url.endsWith("/")) url = url.substring(0, url.length() - 1);
        if (!url.isEmpty() && !url.contains("://")) url = "http://" + url;
        if (!url.isEmpty() && Uri.parse(url).getPort() < 0) url = url + ":8765";
        return new Server(url, p.getString("key", "").trim());
    }

    boolean isSet() {
        return !base.isEmpty();
    }

    String fileUrl(String name) {
        return base + "/f/" + Uri.encode(name);
    }

    HttpURLConnection open(String pathAndQuery, String method) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(base + pathAndQuery).openConnection();
        c.setRequestMethod(method);
        c.setConnectTimeout(8000);
        c.setReadTimeout(60000);
        if (!key.isEmpty()) c.setRequestProperty("X-Key", key);
        return c;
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
