package dev.rs.dropx;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import java.io.IOException;
import java.util.Objects;

/** Remembers which of the Mac's files are already on this phone. */
final class Saved {
    private Saved() {
    }

    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("saved", Context.MODE_PRIVATE);
    }

    static void remember(Context c, Transfer t) {
        prefs(c).edit().putString(t.remote + "|" + t.size, t.uri.toString()).apply();
    }

    static boolean has(Context c, Entry e) {
        return prefs(c).contains(e.path + "|" + e.size);
    }

    /** Null when the copy has since been deleted from the phone. */
    static Uri copyOf(Context c, Entry e) {
        String stored = prefs(c).getString(e.path + "|" + e.size, null);
        if (Objects.isNull(stored)) return null;
        Uri uri = Uri.parse(stored);
        try (ParcelFileDescriptor file = c.getContentResolver().openFileDescriptor(uri, "r")) {
            return Objects.isNull(file) ? null : uri;
        } catch (IOException | RuntimeException gone) {
            prefs(c).edit().remove(e.path + "|" + e.size).apply();
            return null;
        }
    }
}
