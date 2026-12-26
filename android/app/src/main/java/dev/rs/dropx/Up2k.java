package dev.rs.dropx;

import android.content.Context;
import android.os.ParcelFileDescriptor;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;
import android.util.Base64;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/** Client for copyparty's up2k protocol: hash in chunks, ask what is missing, send only that. */
final class Up2k {
    private static final long MIB = 1024 * 1024;
    // A connection changes files only between requests, so smaller ones make priorities act sooner.
    private static final long REQUEST_BYTES = 8 * MIB;
    private static final int MAX_STITCHED = 32;

    private Up2k() {
    }

    static void upload(Context context, Transfer t) throws Exception {
        File spool = null;
        ParcelFileDescriptor pfd = context.getContentResolver().openFileDescriptor(t.uri, "r");
        if (Objects.isNull(pfd)) throw new Fatal("Can't open this file");
        try {
            StructStat stat = Os.fstat(pfd.getFileDescriptor());
            long modified = stat.st_mtime > 0 ? stat.st_mtime : System.currentTimeMillis() / 1000;
            if (!OsConstants.S_ISREG(stat.st_mode)) {
                spool = File.createTempFile("spool", null, context.getCacheDir());
                try (InputStream in = new FileInputStream(pfd.getFileDescriptor());
                     OutputStream out = new FileOutputStream(spool)) {
                    byte[] buf = new byte[256 * 1024];
                    for (int n; !t.cancelled && (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
                }
            }
            try (FileInputStream in = Objects.isNull(spool)
                    ? new FileInputStream(pfd.getFileDescriptor()) : new FileInputStream(spool)) {
                send(context, t, in.getChannel(), modified);
            }
        } finally {
            pfd.close();
            if (Objects.nonNull(spool)) spool.delete();
        }
    }

    private static void send(Context context, Transfer t, FileChannel file, long modified) throws Exception {
        long size = file.size();
        t.size = size;
        long chunk = chunkSize(size);
        String[] ids = hash(t, file, size, chunk);
        Map<String, Integer> index = new HashMap<>();
        for (int i = 0; i < ids.length; i++) index.putIfAbsent(ids[i], i);

        JSONObject request = new JSONObject()
                .put("hash", new JSONArray(ids))
                .put("name", t.name)
                .put("lmod", modified)
                .put("size", size);

        Retry.run(t, () -> {
            Server server = Server.load(context);
            JSONObject reply = handshake(server, t, request);
            if (Objects.isNull(reply)) return;
            JSONArray missing = reply.getJSONArray("hash");
            if (missing.length() == 0) {
                t.done.set(size);
                return;
            }
            List<int[]> runs = runs(missing, index, chunk);
            long pending = 0;
            for (int[] run : runs) pending += Math.min(size, (run[1] + 1L) * chunk) - run[0] * chunk;
            t.done.set(Math.max(0, size - pending));
            t.state = Transfer.State.MOVING;
            String path = reply.getString("purl");
            String wark = reply.getString("wark");
            // Without sparse-file support the server needs chunks strictly in order.
            int workers = reply.optBoolean("sprs", true) ? TransferService.CONNECTIONS : 1;
            Parallel.forEach(runs, workers,
                    run -> post(server, t, path, wark, file, ids, run, chunk, size));
            throw new IOException("server still waiting for data");
        });
    }

    static long chunkSize(long size) {
        long chunk = MIB;
        long step = MIB / 2;
        while (true) {
            for (int mul = 1; mul <= 2; mul++) {
                long count = (size + chunk - 1) / chunk;
                if (count <= 256 || (chunk >= 32 * MIB && count <= 4096)) return chunk;
                chunk += step;
                step *= mul;
            }
        }
    }

    private static String[] hash(Transfer t, FileChannel file, long size, long chunk) throws Exception {
        t.state = Transfer.State.PREPARING;
        String[] ids = new String[(int) ((size + chunk - 1) / chunk)];
        List<Integer> all = new ArrayList<>();
        for (int i = 0; i < ids.length; i++) all.add(i);
        Parallel.forEach(all, TransferService.READERS, i -> {
            if (!TransferService.readers.acquire(t)) return;
            try {
                ids[i] = hashChunk(t, file, i * chunk, Math.min(size, (i + 1) * chunk));
            } finally {
                TransferService.readers.release(t);
            }
        });
        t.done.set(0);
        return ids;
    }

    private static String hashChunk(Transfer t, FileChannel file, long position, long end) throws Exception {
        MessageDigest sha;
        try {
            sha = MessageDigest.getInstance("SHA-512");
        } catch (NoSuchAlgorithmException e) {
            throw new IOException(e);
        }
        ByteBuffer buf = ByteBuffer.allocate(256 * 1024);
        while (position < end && !t.cancelled) {
            buf.clear();
            buf.limit((int) Math.min(buf.capacity(), end - position));
            int n = file.read(buf, position);
            if (n < 0) throw new Fatal("File changed while reading");
            sha.update(buf.array(), 0, n);
            position += n;
            t.done.addAndGet(n);
        }
        byte[] digest = sha.digest();
        return Base64.encodeToString(digest, 0, 33, Base64.URL_SAFE | Base64.NO_WRAP);
    }

    /** Returns null when the server already has the file. */
    private static JSONObject handshake(Server server, Transfer t, JSONObject request)
            throws IOException, JSONException {
        HttpURLConnection c = server.open("/");
        t.connections.add(c);
        try {
            byte[] body = request.toString().getBytes(StandardCharsets.UTF_8);
            c.setRequestMethod("POST");
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type", "application/json");
            c.setRequestProperty("Accept", "application/json");
            c.setFixedLengthStreamingMode(body.length);
            try (OutputStream out = c.getOutputStream()) {
                out.write(body);
            }
            int code = c.getResponseCode();
            String reply = Server.readBody(c);
            if (code == 200) return new JSONObject(reply);
            if (code == 401 || code == 403) throw new Fatal("Wrong password, or uploads are not allowed");
            if (code == 409 && reply.contains("already exists")) {
                t.done.set(t.size);
                return null;
            }
            throw new IOException("Mac replied " + code);
        } finally {
            t.connections.remove(c);
        }
    }

    /** Groups neighbouring missing chunks so one request carries up to REQUEST_BYTES. */
    private static List<int[]> runs(JSONArray missing, Map<String, Integer> index, long chunk)
            throws JSONException {
        boolean[] wanted = new boolean[index.values().stream().mapToInt(i -> i).max().orElse(0) + 1];
        for (int k = 0; k < missing.length(); k++) wanted[index.get(missing.getString(k))] = true;
        int perRequest = (int) Math.max(1, Math.min(MAX_STITCHED, REQUEST_BYTES / chunk));
        List<int[]> runs = new ArrayList<>();
        int[] current = null;
        for (int i = 0; i < wanted.length; i++) {
            if (!wanted[i]) {
                current = null;
            } else if (Objects.nonNull(current) && i - current[0] < perRequest) {
                current[1] = i;
            } else {
                current = new int[]{i, i};
                runs.add(current);
            }
        }
        return runs;
    }

    private static void post(Server server, Transfer t, String path, String wark, FileChannel file,
                             String[] ids, int[] run, long chunk, long size) throws Exception {
        StringBuilder header = new StringBuilder(ids[run[0]]);
        if (run[1] > run[0]) {
            int prefix = Math.max(2, Math.min(9, 192 / (run[1] - run[0] + 1)));
            header.append(',').append(prefix).append(',');
            for (int i = run[0] + 1; i <= run[1]; i++) header.append(ids[i], 0, prefix);
        }
        long position = run[0] * chunk;
        long end = Math.min(size, (run[1] + 1L) * chunk);

        if (!TransferService.slots.acquire(t)) return;
        HttpURLConnection c = null;
        try {
            if (t.cancelled) return;
            c = server.open(path);
            t.connections.add(c);
            c.setRequestMethod("POST");
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type", "application/octet-stream");
            c.setRequestProperty("X-Up2k-Hash", header.toString());
            c.setRequestProperty("X-Up2k-Wark", wark);
            c.setFixedLengthStreamingMode(end - position);
            try (OutputStream out = c.getOutputStream()) {
                ByteBuffer buf = ByteBuffer.allocate(256 * 1024);
                while (position < end && !t.cancelled) {
                    buf.clear();
                    buf.limit((int) Math.min(buf.capacity(), end - position));
                    int n = file.read(buf, position);
                    if (n < 0) throw new Fatal("File changed while sending");
                    out.write(buf.array(), 0, n);
                    position += n;
                    t.done.addAndGet(n);
                }
            }
            int code = c.getResponseCode();
            // Draining the reply lets the connection be reused for the next chunk.
            Server.readBody(c);
            if (code != 200) throw new IOException("Mac replied " + code);
        } finally {
            if (Objects.nonNull(c)) t.connections.remove(c);
            TransferService.slots.release(t);
        }
    }
}
