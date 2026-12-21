package dev.rs.dropx;

import android.net.Uri;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Reads folder listings from copyparty. */
final class MacFiles {
    private static final Pattern FREE = Pattern.compile("([\\d.]+) ([KMGT])iB free");

    static final class Listing {
        final List<Entry> entries = new ArrayList<>();
        String free = "";
    }

    /** The server answered, but not with a listing. */
    static final class Refused extends IOException {
        Refused(String message) {
            super(message);
        }
    }

    private MacFiles() {
    }

    static Listing list(Server server, String folder) throws IOException, JSONException {
        HttpURLConnection c = server.open(folder + "?ls");
        try {
            int code = c.getResponseCode();
            if (code == 401 || code == 403) throw wrongPassword();
            if (code != 200) throw new Refused("The Mac replied with error " + code + ".");
            JSONObject reply = new JSONObject(Server.readBody(c));
            // copyparty answers 200 with an empty listing when the password is missing.
            if (!reply.getJSONArray("perms").toString().contains("\"read\"")) throw wrongPassword();
            Listing listing = new Listing();
            Matcher free = FREE.matcher(reply.optString("srvinf"));
            if (free.find()) listing.free = free.group(1) + " " + free.group(2) + "B free";
            read(reply.getJSONArray("dirs"), folder, true, listing.entries);
            read(reply.getJSONArray("files"), folder, false, listing.entries);
            return listing;
        } finally {
            c.disconnect();
        }
    }

    /** The Mac's latest clipboard text, published at /.dropx/clip.txt. Empty when there is none. */
    static String clipboard(Server server) throws IOException {
        HttpURLConnection c = server.open("/.dropx/clip.txt");
        try {
            if (c.getResponseCode() != 200) return "";
            return Server.readBody(c);
        } finally {
            c.disconnect();
        }
    }

    /** The shared folder's path on the Mac, published by the dropx command. Empty if the server was started another way. */
    static String sharedFolder(Server server) {
        try {
            HttpURLConnection c = server.open("/.dropx/info.json");
            try {
                if (c.getResponseCode() != 200) return "";
                return new JSONObject(Server.readBody(c)).optString("folder");
            } finally {
                c.disconnect();
            }
        } catch (IOException | JSONException e) {
            return "";
        }
    }

    private static Refused wrongPassword() {
        return new Refused("Wrong password. Tap Change to fix it.");
    }

    private static void read(JSONArray items, String base, boolean folders, List<Entry> into) throws JSONException {
        Set<String> names = new HashSet<>();
        for (int i = 0; i < items.length(); i++) {
            names.add(Uri.decode(items.getJSONObject(i).getString("href").split("\\?")[0]));
        }
        for (int i = 0; i < items.length(); i++) {
            JSONObject item = items.getJSONObject(i);
            String href = item.getString("href").split("\\?")[0];
            String name = Uri.decode(href).replaceAll("/$", "");
            // Half-received uploads show up as the file plus a .PARTIAL twin.
            if (name.startsWith(".") || name.endsWith(".PARTIAL")
                    || names.contains(name + ".PARTIAL") || names.contains("." + name + ".PARTIAL")) {
                continue;
            }
            into.add(new Entry(name, base + href, item.optLong("sz"), item.optLong("ts"), folders));
        }
    }
}
