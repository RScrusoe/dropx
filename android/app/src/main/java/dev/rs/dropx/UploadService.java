package dev.rs.dropx;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.OpenableColumns;

import org.json.JSONObject;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.concurrent.LinkedBlockingQueue;

public class UploadService extends Service {
    static final String ACTION_CANCEL = "dev.rs.dropx.CANCEL";
    static volatile String status = "";

    private static final String CHANNEL = "upload";
    private static final int ONGOING_ID = 1;
    private static final int DONE_ID = 2;
    private static final int MAX_ATTEMPTS = 30;
    private static final int BUFFER = 256 * 1024;

    private final LinkedBlockingQueue<Uri> queue = new LinkedBlockingQueue<>();
    private final Handler main = new Handler(Looper.getMainLooper());
    private NotificationManager notifications;
    private PowerManager.WakeLock wakeLock;
    private WifiManager.WifiLock wifiLock;
    private Thread worker;
    private volatile boolean cancelled;
    private volatile HttpURLConnection active;
    private volatile int queued, sent, failed;
    private long lastUiUpdate, lastBytes, lastTime;
    private String speed = "";

    static void start(Context context, List<Uri> uris) {
        if (uris.isEmpty()) return;
        Intent i = new Intent(context, UploadService.class);
        ClipData clip = ClipData.newRawUri("files", uris.get(0));
        for (int k = 1; k < uris.size(); k++) clip.addItem(new ClipData.Item(uris.get(k)));
        i.setClipData(clip);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        context.startForegroundService(i);
    }

    @Override
    public void onCreate() {
        notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(
                new NotificationChannel(CHANNEL, "Uploads", NotificationManager.IMPORTANCE_LOW));
        wakeLock = getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "dropx:upload");
        wakeLock.acquire();
        wifiLock = getSystemService(WifiManager.class)
                .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "dropx:upload");
        wifiLock.acquire();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startForeground(ONGOING_ID, ongoing("Starting…", -1),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        if (Objects.nonNull(intent) && ACTION_CANCEL.equals(intent.getAction())) {
            cancel();
            return START_NOT_STICKY;
        }
        ClipData clip = Objects.isNull(intent) ? null : intent.getClipData();
        if (Objects.isNull(worker)) cancelled = false;
        if (Objects.nonNull(clip)) {
            for (int k = 0; k < clip.getItemCount(); k++) {
                Uri uri = clip.getItemAt(k).getUri();
                if (Objects.nonNull(uri)) {
                    queue.add(uri);
                    queued++;
                }
            }
        }
        startWorkerOrFinish();
        return START_NOT_STICKY;
    }

    @Override
    public void onTimeout(int startId, int fgsType) {
        cancel();
    }

    @Override
    public void onDestroy() {
        if (wakeLock.isHeld()) wakeLock.release();
        if (wifiLock.isHeld()) wifiLock.release();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void cancel() {
        cancelled = true;
        queue.clear();
        HttpURLConnection c = active;
        if (Objects.nonNull(c)) c.disconnect();
        startWorkerOrFinish();
    }

    // Runs on the main thread only, so it cannot race with onStartCommand adding to the queue.
    private void startWorkerOrFinish() {
        if (Objects.nonNull(worker)) return;
        if (queue.isEmpty()) {
            finish();
            return;
        }
        worker = new Thread(() -> {
            for (Uri uri; !cancelled && Objects.nonNull(uri = queue.poll()); ) {
                if (upload(uri)) sent++;
                else failed++;
            }
            main.post(() -> {
                worker = null;
                startWorkerOrFinish();
            });
        }, "dropx-upload");
        worker.start();
    }

    private void finish() {
        String summary = cancelled ? "Cancelled · sent " + sent + " of " + queued
                : failed == 0 ? "Sent " + sent + (sent == 1 ? " file" : " files")
                : "Sent " + sent + ", failed " + failed;
        status = summary;
        stopForeground(STOP_FOREGROUND_REMOVE);
        if (queued > 0) {
            notifications.notify(DONE_ID, new Notification.Builder(this, CHANNEL)
                    .setSmallIcon(android.R.drawable.stat_sys_upload_done)
                    .setContentTitle(summary)
                    .setContentIntent(openApp())
                    .setAutoCancel(true)
                    .build());
        }
        stopSelf();
    }

    private boolean upload(Uri uri) {
        String name = "file";
        long size = -1;
        try (Cursor c = getContentResolver().query(uri,
                new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (Objects.nonNull(c) && c.moveToFirst()) {
                if (!c.isNull(0)) name = c.getString(0);
                if (!c.isNull(1)) size = c.getLong(1);
            }
        } catch (RuntimeException ignored) {
        }
        name = name.replaceAll("[/\\\\\\x00]", "_").replaceFirst("^\\.+", "");
        if (name.isEmpty()) name = "file";
        if (size < 0) size = sizeFromDescriptor(uri);
        if (size < 0) {
            status = name + ": unknown size, skipped";
            return false;
        }

        String error = "";
        long offset = 0;
        for (int attempt = 0; attempt < MAX_ATTEMPTS && !cancelled; attempt++) {
            // Reloaded per attempt so an address auto-discovered mid-retry is picked up.
            Server server = Server.load(this);
            try {
                // First attempt always starts clean so a stale partial with the same name can't corrupt the file.
                if (attempt > 0) offset = remotePartial(server, name, size);
                int code = put(server, uri, name, size, offset);
                if (code == 200) return true;
                if (code != 409 && code < 500) {
                    error = "HTTP " + code;
                    break;
                }
                error = "HTTP " + code;
            } catch (IOException | RuntimeException e) {
                error = String.valueOf(e.getMessage());
            }
            if (cancelled) break;
            status = name + ": retrying (" + error + ")";
            notifications.notify(ONGOING_ID, ongoing(status, -1));
            SystemClock.sleep(Math.min(2000L * (attempt + 1), 10000L));
        }
        status = name + ": failed (" + error + ")";
        return false;
    }

    private long sizeFromDescriptor(Uri uri) {
        try (AssetFileDescriptor fd = getContentResolver().openAssetFileDescriptor(uri, "r")) {
            return Objects.isNull(fd) ? -1 : fd.getLength();
        } catch (IOException | RuntimeException e) {
            return -1;
        }
    }

    private long remotePartial(Server server, String name, long size) throws IOException {
        HttpURLConnection c = server.open("/api/stat?name=" + Uri.encode(name), "GET");
        try {
            long partial = new JSONObject(Server.readBody(c)).optLong("partial", 0);
            return partial <= size ? partial : 0;
        } catch (org.json.JSONException e) {
            return 0;
        } finally {
            c.disconnect();
        }
    }

    private int put(Server server, Uri uri, String name, long size, long offset) throws IOException {
        HttpURLConnection c = server.open("/api/up?name=" + Uri.encode(name)
                + "&offset=" + offset + "&total=" + size, "PUT");
        c.setDoOutput(true);
        c.setFixedLengthStreamingMode(size - offset);
        c.setRequestProperty("Content-Type", "application/octet-stream");
        active = c;
        try {
            lastTime = SystemClock.elapsedRealtime();
            lastBytes = offset;
            try (InputStream in = getContentResolver().openInputStream(uri);
                 OutputStream out = c.getOutputStream()) {
                if (Objects.isNull(in)) throw new IOException("cannot open file");
                skipFully(in, offset);
                byte[] buf = new byte[BUFFER];
                long done = offset;
                for (int n; !cancelled && (n = in.read(buf)) > 0; ) {
                    out.write(buf, 0, n);
                    done += n;
                    progress(name, done, size);
                }
            }
            int code = c.getResponseCode();
            Server.readBody(c);
            return code;
        } finally {
            active = null;
            c.disconnect();
        }
    }

    private static void skipFully(InputStream in, long n) throws IOException {
        while (n > 0) {
            long skipped = in.skip(n);
            if (skipped <= 0) {
                if (in.read() < 0) throw new IOException("file shorter than expected");
                skipped = 1;
            }
            n -= skipped;
        }
    }

    private void progress(String name, long done, long size) {
        long now = SystemClock.elapsedRealtime();
        if (now - lastUiUpdate < 500 && done < size) return;
        if (now - lastTime >= 1000) {
            speed = Server.size((done - lastBytes) * 1000 / (now - lastTime)) + "/s";
            lastTime = now;
            lastBytes = done;
        }
        lastUiUpdate = now;
        int pct = size == 0 ? 100 : (int) (done * 100 / size);
        int index = Math.min(sent + failed + 1, queued);
        status = name + "\n" + pct + "% · " + Server.size(done) + " / " + Server.size(size)
                + " · " + speed + " · " + index + "/" + queued;
        notifications.notify(ONGOING_ID, ongoing(status, pct));
    }

    private Notification ongoing(String text, int pct) {
        String[] lines = text.split("\n", 2);
        Notification.Builder b = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_upload)
                .setContentTitle(lines[0])
                .setContentText(lines.length > 1 ? lines[1] : null)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(openApp())
                .addAction(new Notification.Action.Builder(null, "Cancel", PendingIntent.getService(this, 1,
                        new Intent(this, UploadService.class).setAction(ACTION_CANCEL),
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).build());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        if (pct >= 0) b.setProgress(100, pct, false);
        else b.setProgress(0, 0, true);
        return b.build();
    }

    private PendingIntent openApp() {
        return PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class),
                PendingIntent.FLAG_IMMUTABLE);
    }

    @SuppressWarnings("deprecation")
    static List<Uri> urisFrom(Intent intent) {
        List<Uri> uris = new ArrayList<>();
        ClipData clip = intent.getClipData();
        if (Objects.nonNull(clip)) {
            for (int k = 0; k < clip.getItemCount(); k++) {
                Uri u = clip.getItemAt(k).getUri();
                if (Objects.nonNull(u)) uris.add(u);
            }
        } else if (Objects.nonNull(intent.getData())) {
            uris.add(intent.getData());
        } else if (Intent.ACTION_SEND.equals(intent.getAction())) {
            Uri u = intent.getParcelableExtra(Intent.EXTRA_STREAM);
            if (Objects.nonNull(u)) uris.add(u);
        }
        return uris;
    }
}
