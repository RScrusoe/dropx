package dev.rs.dropx;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Objects;

/**
 * Shares a fixed number of slots so files finish early instead of all crawling together.
 * Among the highest-priority files that want a slot, the oldest gets most of them and the one
 * closest to done gets the rest. No slot stays empty while any file can use it.
 */
final class Slots {
    private static final class Waiter {
        final Transfer transfer;
        boolean granted;

        Waiter(Transfer transfer) {
            this.transfer = transfer;
        }
    }

    private final int oldestShare;
    private final List<Waiter> waiting = new ArrayList<>();
    private final List<Transfer> holders = new ArrayList<>();
    private int free;

    Slots(int total, int oldestShare) {
        this.free = total;
        this.oldestShare = oldestShare;
    }

    /** Waits for a slot. Returns false, holding nothing, if the transfer is cancelled first. */
    synchronized boolean acquire(Transfer t) throws InterruptedException {
        Waiter self = new Waiter(t);
        waiting.add(self);
        grant();
        try {
            while (!self.granted && !t.cancelled) wait();
        } finally {
            if (!self.granted) waiting.remove(self);
        }
        return self.granted;
    }

    synchronized void release(Transfer t) {
        holders.remove(t);
        free++;
        grant();
    }

    /** Lets waiting threads notice that their transfer was cancelled. */
    synchronized void wake() {
        notifyAll();
    }

    private void grant() {
        while (free > 0 && !waiting.isEmpty()) {
            Waiter next = next();
            waiting.remove(next);
            holders.add(next.transfer);
            next.granted = true;
            free--;
        }
        notifyAll();
    }

    private Waiter next() {
        Transfer.Priority top = waiting.stream().map(w -> w.transfer.priority)
                .min(Comparator.naturalOrder()).orElseThrow();
        Waiter oldest = null;
        Waiter nearest = null;
        for (Waiter w : waiting) {
            if (w.transfer.priority != top) continue;
            if (Objects.isNull(oldest) || w.transfer.order < oldest.transfer.order) oldest = w;
        }
        long held = 0;
        for (Transfer t : holders) if (t == oldest.transfer) held++;
        if (held < oldestShare) return oldest;
        for (Waiter w : waiting) {
            if (w.transfer.priority != top || w.transfer == oldest.transfer) continue;
            if (Objects.isNull(nearest) || w.transfer.remaining() < nearest.transfer.remaining()) nearest = w;
        }
        return Objects.isNull(nearest) ? oldest : nearest;
    }
}
