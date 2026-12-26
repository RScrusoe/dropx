package dev.rs.dropx;

import android.net.Uri;
import android.os.SystemClock;

import java.net.HttpURLConnection;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

/** One file in the queue, in either direction. The UI polls these fields. */
final class Transfer {
    enum State { WAITING, PREPARING, MOVING, RETRYING, DONE, FAILED, CANCELLED }

    /** Highest first; the order is what the scheduler compares. */
    enum Priority { HIGH, NORMAL, LOW }

    private static final AtomicLong created = new AtomicLong();

    final boolean upload;
    final long order = created.getAndIncrement();
    volatile Priority priority = Priority.NORMAL;
    /** Source for uploads; destination for finished downloads. */
    volatile Uri uri;
    /** Server path of a download, already URL-encoded. */
    final String remote;
    volatile String name;
    volatile long size;
    volatile State state = State.WAITING;
    volatile String error = "";
    volatile boolean cancelled;
    /** Folder below Downloads for a download that came as part of a folder; empty otherwise. */
    volatile String dir = "";
    volatile long startedAt, finishedAt;
    final AtomicLong done = new AtomicLong();
    final Set<HttpURLConnection> connections = ConcurrentHashMap.newKeySet();

    private long sampleBytes, sampleTime, speed;

    private Transfer(boolean upload, Uri uri, String remote, String name, long size) {
        this.upload = upload;
        this.uri = uri;
        this.remote = remote;
        this.name = name;
        this.size = size;
    }

    static Transfer upload(Uri uri, String name, long size) {
        return new Transfer(true, uri, null, name, size);
    }

    static Transfer download(String remote, String name, long size) {
        return new Transfer(false, null, remote, name, size);
    }

    boolean finished() {
        return state == State.DONE || state == State.FAILED || state == State.CANCELLED;
    }

    void cancel() {
        if (finished()) return;
        cancelled = true;
        if (state == State.WAITING) state = State.CANCELLED;
        TransferService.slots.wake();
        TransferService.readers.wake();
        // Disconnecting can block on the socket, so keep it off the main thread.
        new Thread(this::disconnect).start();
    }

    void disconnect() {
        for (HttpURLConnection c : connections) c.disconnect();
    }

    void reset() {
        cancelled = false;
        error = "";
        done.set(0);
        state = State.WAITING;
    }

    synchronized long speed() {
        long now = SystemClock.elapsedRealtime();
        long bytes = done.get();
        if (state != State.MOVING) {
            sampleTime = 0;
            speed = 0;
        } else if (sampleTime == 0) {
            sampleTime = now;
            sampleBytes = bytes;
        } else if (now - sampleTime >= 1000) {
            long current = Math.max(0, bytes - sampleBytes) * 1000 / (now - sampleTime);
            speed = speed == 0 ? current : (speed + current) / 2;
            sampleTime = now;
            sampleBytes = bytes;
        }
        return speed;
    }

    long remaining() {
        return Math.max(0, size - done.get());
    }

    int percent() {
        if (state == State.DONE) return 100;
        return size <= 0 ? 0 : (int) Math.min(100, done.get() * 100 / size);
    }
}
