package dev.rs.dropx;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.MediaStore;
import android.webkit.MimeTypeMap;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Objects;

/** Ranged, parallel download into the phone's Downloads folder. */
final class Download {
    private static final long SEGMENT = 8 * 1024 * 1024;

    private static final class Segment {
        long position;
        final long end;

        Segment(long position, long end) {
            this.position = position;
            this.end = end;
        }
    }

    private Download() {
    }

    static void run(Context context, Transfer t) throws Exception {
        ContentResolver resolver = context.getContentResolver();
        Uri target = create(resolver, t.name, t.dir);
        boolean complete = false;
        try {
            try (ParcelFileDescriptor pfd = resolver.openFileDescriptor(target, "rw");
                 FileOutputStream stream = new FileOutputStream(pfd.getFileDescriptor())) {
                fetch(context, t, stream.getChannel());
            }
            if (t.cancelled) return;
            ContentValues done = new ContentValues();
            done.put(MediaStore.Downloads.IS_PENDING, 0);
            resolver.update(target, done, null, null);
            t.uri = target;
            complete = true;
        } finally {
            if (!complete) resolver.delete(target, null, null);
        }
    }

    private static Uri create(ContentResolver resolver, String name, String dir) throws Fatal {
        String extension = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
        ContentValues values = new ContentValues();
        values.put(MediaStore.Downloads.DISPLAY_NAME, name);
        values.put(MediaStore.Downloads.MIME_TYPE, Objects.isNull(type) ? "application/octet-stream" : type);
        values.put(MediaStore.Downloads.RELATIVE_PATH,
                dir.isEmpty() ? Environment.DIRECTORY_DOWNLOADS : Environment.DIRECTORY_DOWNLOADS + "/" + dir);
        values.put(MediaStore.Downloads.IS_PENDING, 1);
        Uri uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
        if (Objects.isNull(uri)) throw new Fatal("Can't create the file on this phone");
        return uri;
    }

    private static void fetch(Context context, Transfer t, FileChannel out) throws Exception {
        List<Segment> segments = new ArrayList<>();
        for (long at = 0; at < t.size; at += SEGMENT) {
            segments.add(new Segment(at, Math.min(t.size, at + SEGMENT)));
        }
        String[] version = new String[1];
        Retry.run(t, () -> {
            Server server = Server.load(context);
            t.state = Transfer.State.MOVING;
            List<Segment> pending = new ArrayList<>(segments);
            pending.removeIf(s -> s.position >= s.end);
            Parallel.forEach(pending, TransferService.CONNECTIONS, s -> get(server, t, s, out, version));
        });
    }

    private static void get(Server server, Transfer t, Segment s, FileChannel out, String[] version)
            throws Exception {
        if (!TransferService.slots.acquire(t)) return;
        HttpURLConnection c = null;
        try {
            if (t.cancelled) return;
            c = server.open(t.remote);
            t.connections.add(c);
            c.setRequestProperty("Accept-Encoding", "identity");
            c.setRequestProperty("Range", "bytes=" + s.position + "-" + (s.end - 1));
            int code = c.getResponseCode();
            boolean wholeFile = code == 200 && s.position == 0 && s.end == t.size;
            if (code == 404) throw new Fatal("No longer on the Mac");
            if (code == 401 || code == 403) throw new Fatal("Wrong password");
            if (code != 206 && !wholeFile) throw new IOException("Mac replied " + code);
            synchronized (version) {
                String modified = c.getHeaderField("Last-Modified");
                String range = c.getHeaderField("Content-Range");
                if (Objects.isNull(version[0])) version[0] = modified;
                if (!Objects.equals(version[0], modified)
                        || (Objects.nonNull(range) && !range.endsWith("/" + t.size))) {
                    throw new Fatal("File changed on the Mac, try again");
                }
            }
            try (InputStream in = c.getInputStream()) {
                byte[] buf = new byte[256 * 1024];
                while (s.position < s.end && !t.cancelled) {
                    int n = in.read(buf, 0, (int) Math.min(buf.length, s.end - s.position));
                    if (n < 0) throw new IOException("connection closed early");
                    ByteBuffer data = ByteBuffer.wrap(buf, 0, n);
                    while (data.hasRemaining()) s.position += out.write(data, s.position);
                    t.done.addAndGet(n);
                }
            }
        } finally {
            if (Objects.nonNull(c)) t.connections.remove(c);
            TransferService.slots.release(t);
        }
    }
}
