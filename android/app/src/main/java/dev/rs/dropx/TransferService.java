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

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.Semaphore;

/** Works through the queue with the app closed or the screen off. */
public class TransferService extends Service {
    static final int CONNECTIONS = 6;
    private static final int FILES_AT_ONCE = 6;
    private static final String ACTION_CANCEL = "dev.rs.dropx.CANCEL";
    private static final String CHANNEL = "transfers";
    private static final int ONGOING_ID = 1;
    private static final int DONE_ID = 2;

    static final List<Transfer> queue = new CopyOnWriteArrayList<>();
    // Fair, so a small file gets the next free connection instead of waiting out the big ones.
    static final Semaphore slots = new Semaphore(CONNECTIONS, true);

    private final Handler main = new Handler(Looper.getMainLooper());
    private NotificationManager notifications;
    private PowerManager.WakeLock wakeLock;
    private final List<WifiManager.WifiLock> wifiLocks = new ArrayList<>();
    private int running;

    private final Runnable ticker = new Runnable() {
        @Override
        public void run() {
            fill();
            if (running > 0) {
                notifications.notify(ONGOING_ID, ongoing());
                main.postDelayed(this, 700);
            }
        }
    };

    static void upload(Context context, List<Uri> uris) {
        if (uris.isEmpty()) return;
        Intent i = new Intent(context, TransferService.class);
        ClipData clip = ClipData.newRawUri("files", uris.get(0));
        for (int k = 1; k < uris.size(); k++) clip.addItem(new ClipData.Item(uris.get(k)));
        i.setClipData(clip);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        context.startForegroundService(i);
    }

    /** Starts the service for transfers already placed in the queue. */
    static void wake(Context context) {
        try {
            context.startForegroundService(new Intent(context, TransferService.class));
        } catch (IllegalStateException e) {
            // API 31+ refuses to start a foreground service from the background. The queue keeps
            // its items; MainActivity wakes the service again when the app comes back.
        }
    }

    static boolean busy() {
        for (Transfer t : queue) if (!t.finished()) return true;
        return false;
    }

    @Override
    public void onCreate() {
        System.setProperty("http.maxConnections", String.valueOf(CONNECTIONS));
        notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(
                new NotificationChannel(CHANNEL, "Transfers", NotificationManager.IMPORTANCE_LOW));
        wakeLock = getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "dropx:transfer");
        wakeLock.acquire();
        WifiManager wifi = getSystemService(WifiManager.class);
        // Low latency switches off Wi-Fi power saving while the app is on screen; high perf covers the rest.
        for (int mode : new int[]{WifiManager.WIFI_MODE_FULL_LOW_LATENCY, WifiManager.WIFI_MODE_FULL_HIGH_PERF}) {
            WifiManager.WifiLock lock = wifi.createWifiLock(mode, "dropx:transfer");
            lock.acquire();
            wifiLocks.add(lock);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startForeground(ONGOING_ID, ongoing(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        if (Objects.nonNull(intent) && ACTION_CANCEL.equals(intent.getAction())) {
            for (Transfer t : queue) t.cancel();
        }
        ClipData clip = Objects.isNull(intent) ? null : intent.getClipData();
        if (Objects.nonNull(clip)) {
            for (int k = 0; k < clip.getItemCount(); k++) {
                Uri uri = clip.getItemAt(k).getUri();
                if (Objects.nonNull(uri)) queue.add(describe(uri));
            }
        }
        main.removeCallbacks(ticker);
        fill();
        if (running == 0) finish();
        else main.postDelayed(ticker, 700);
        return START_NOT_STICKY;
    }

    @Override
    public void onTimeout(int startId, int fgsType) {
        for (Transfer t : queue) t.cancel();
        finish();
    }

    @Override
    public void onDestroy() {
        main.removeCallbacks(ticker);
        if (wakeLock.isHeld()) wakeLock.release();
        for (WifiManager.WifiLock lock : wifiLocks) if (lock.isHeld()) lock.release();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private Transfer describe(Uri uri) {
        String name = "file";
        long size = 0;
        try (Cursor c = getContentResolver().query(uri,
                new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (Objects.nonNull(c) && c.moveToFirst()) {
                if (!c.isNull(0)) name = c.getString(0);
                if (!c.isNull(1)) size = c.getLong(1);
            }
        } catch (RuntimeException ignored) {
        }
        return Transfer.upload(uri, name, size);
    }

    // Main thread only, so starting and finishing cannot race.
    private void fill() {
        for (Transfer t : queue) {
            if (running >= FILES_AT_ONCE) return;
            if (t.state != Transfer.State.WAITING) continue;
            t.state = Transfer.State.PREPARING;
            running++;
            t.startedAt = SystemClock.elapsedRealtime();
            new Thread(() -> {
                transfer(t);
                main.post(() -> {
                    running--;
                    fill();
                    if (running == 0) finish();
                });
            }).start();
        }
    }

    private void transfer(Transfer t) {
        try {
            if (t.upload) Up2k.upload(this, t);
            else Download.run(this, t);
            t.state = t.cancelled ? Transfer.State.CANCELLED : Transfer.State.DONE;
        } catch (Fatal e) {
            t.error = e.getMessage();
            t.state = t.cancelled ? Transfer.State.CANCELLED : Transfer.State.FAILED;
        } catch (Exception e) {
            t.error = e instanceof SecurityException ? "No longer allowed to read this file, share it again"
                    : "Can't reach the Mac (" + e.getMessage() + ")";
            t.state = t.cancelled ? Transfer.State.CANCELLED : Transfer.State.FAILED;
        }
        t.finishedAt = SystemClock.elapsedRealtime();
        if (!t.upload && t.state == Transfer.State.DONE) Saved.remember(this, t);
    }

    private void finish() {
        main.removeCallbacks(ticker);
        stopForeground(STOP_FOREGROUND_REMOVE);
        int done = 0, failed = 0;
        for (Transfer t : queue) {
            if (t.state == Transfer.State.DONE) done++;
            if (t.state == Transfer.State.FAILED) failed++;
        }
        if (done + failed > 0) {
            String title = failed == 0 ? done + (done == 1 ? " file" : " files") + " transferred"
                    : failed + " of " + (done + failed) + " failed";
            notifications.notify(DONE_ID, new Notification.Builder(this, CHANNEL)
                    .setSmallIcon(android.R.drawable.stat_sys_upload_done)
                    .setContentTitle(title)
                    .setContentIntent(openApp())
                    .setAutoCancel(true)
                    .build());
        }
        stopSelf();
    }

    private Notification ongoing() {
        long total = 0, moved = 0, speed = 0;
        int finished = 0;
        for (Transfer t : queue) {
            total += t.size;
            moved += t.state == Transfer.State.DONE ? t.size : t.done.get();
            speed += t.speed();
            if (t.finished()) finished++;
        }
        Notification.Builder b = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_upload)
                .setContentTitle(finished + " of " + queue.size() + " files transferred")
                .setContentText(speed > 0 ? Server.size(speed) + "/s" : null)
                .setProgress(100, total == 0 ? 0 : (int) (moved * 100 / total), total == 0)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(openApp())
                .addAction(new Notification.Action.Builder(null, "Cancel all", PendingIntent.getService(this, 1,
                        new Intent(this, TransferService.class).setAction(ACTION_CANCEL),
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).build());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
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
