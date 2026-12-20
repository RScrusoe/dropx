package dev.rs.dropx;

import android.content.Context;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/** Finds the Mac server through the Bonjour record that copyparty announces (run with -z). */
final class Finder {
    interface Callback {
        void found(String address);
    }

    private static final String SERVICE_TYPE = "_webdav._tcp";
    private static final long SEARCH_MS = 10_000;

    private final NsdManager nsd;
    private final Handler main = new Handler(Looper.getMainLooper());
    private NsdManager.DiscoveryListener listener;

    Finder(Context context) {
        nsd = context.getSystemService(NsdManager.class);
    }

    void start(Callback callback, Runnable notFound) {
        stop();
        NsdManager.DiscoveryListener l = new NsdManager.DiscoveryListener() {
            @Override
            public void onServiceFound(NsdServiceInfo info) {
                // copyparty names its records "<server name>-c-<protocol>".
                if (info.getServiceName().endsWith("-c-webdav")) resolve(info, this, callback);
            }

            @Override
            public void onStartDiscoveryFailed(String type, int error) {
                main.post(() -> {
                    if (listener == this) listener = null;
                });
            }

            @Override public void onStopDiscoveryFailed(String type, int error) {}
            @Override public void onDiscoveryStarted(String type) {}
            @Override public void onDiscoveryStopped(String type) {}
            @Override public void onServiceLost(NsdServiceInfo info) {}
        };
        listener = l;
        nsd.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, l);
        main.postDelayed(() -> {
            stop();
            notFound.run();
        }, SEARCH_MS);
    }

    void stop() {
        main.removeCallbacksAndMessages(null);
        if (Objects.isNull(listener)) return;
        try {
            nsd.stopServiceDiscovery(listener);
        } catch (IllegalArgumentException ignored) {
        }
        listener = null;
    }

    @SuppressWarnings("deprecation")
    private void resolve(NsdServiceInfo info, NsdManager.DiscoveryListener owner, Callback callback) {
        nsd.resolveService(info, new NsdManager.ResolveListener() {
            @Override
            public void onServiceResolved(NsdServiceInfo resolved) {
                String ip = ipv4(resolved);
                if (Objects.isNull(ip)) return;
                main.post(() -> {
                    if (listener != owner) return;
                    stop();
                    callback.found(ip + ":" + resolved.getPort());
                });
            }

            @Override
            public void onResolveFailed(NsdServiceInfo i, int error) {
            }
        });
    }

    @SuppressWarnings("deprecation")
    private static String ipv4(NsdServiceInfo info) {
        List<InetAddress> addresses = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                ? info.getHostAddresses()
                : Objects.isNull(info.getHost()) ? Collections.emptyList() : Collections.singletonList(info.getHost());
        for (InetAddress a : addresses) {
            if (a instanceof Inet4Address) return a.getHostAddress();
        }
        return null;
    }
}
