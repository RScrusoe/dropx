package dev.rs.dropx;

import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

final class Parallel {
    interface Task<T> {
        void run(T item) throws Exception;
    }

    private Parallel() {
    }

    /** Runs the task over all items, stopping early and rethrowing the first failure. */
    static <T> void forEach(List<T> items, int threads, Task<T> task) throws Exception {
        AtomicInteger next = new AtomicInteger();
        AtomicReference<Exception> failure = new AtomicReference<>();
        Thread[] workers = new Thread[Math.min(threads, items.size())];
        for (int w = 0; w < workers.length; w++) {
            workers[w] = new Thread(() -> {
                for (int i; failure.get() == null && (i = next.getAndIncrement()) < items.size(); ) {
                    try {
                        task.run(items.get(i));
                    } catch (Exception e) {
                        failure.compareAndSet(null, e);
                    }
                }
            });
            workers[w].start();
        }
        for (Thread worker : workers) worker.join();
        if (failure.get() != null) throw failure.get();
    }
}
