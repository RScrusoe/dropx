package dev.rs.dropx;

import android.os.SystemClock;

/** Repeats an attempt until it returns, giving up only after many tries without any progress. */
final class Retry {
    interface Attempt {
        void run() throws Exception;
    }

    private static final int MAX_STALLED = 20;

    private Retry() {
    }

    static void run(Transfer t, Attempt attempt) throws Exception {
        long best = 0;
        for (int stalled = 0; !t.cancelled; ) {
            try {
                attempt.run();
                return;
            } catch (Fatal e) {
                throw e;
            } catch (Exception e) {
                if (t.cancelled) return;
                stalled = t.done.get() > best ? 0 : stalled + 1;
                best = Math.max(best, t.done.get());
                if (stalled >= MAX_STALLED) throw e;
                t.state = Transfer.State.RETRYING;
                long until = SystemClock.elapsedRealtime() + Math.min(1000L * (stalled + 1), 10_000L);
                while (!t.cancelled && SystemClock.elapsedRealtime() < until) SystemClock.sleep(200);
            }
        }
    }
}
