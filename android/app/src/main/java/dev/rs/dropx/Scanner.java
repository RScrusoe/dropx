package dev.rs.dropx;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.net.URL;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/** Brute-force scan of the local /24s for the Mac, for when Bonjour is unavailable. */
final class Scanner {
    private Scanner() {
    }

    /** Blocking; call off the main thread. Returns "192.168.1.5:3923" or null. */
    static String find(int port) {
        ExecutorService pool = Executors.newFixedThreadPool(48);
        AtomicReference<String> match = new AtomicReference<>();
        try {
            for (InetAddress local : localAddresses()) {
                String own = local.getHostAddress();
                String subnet = own.substring(0, own.lastIndexOf('.') + 1);
                for (int host = 1; host <= 254 && Objects.isNull(match.get()); host++) {
                    String ip = subnet + host;
                    if (ip.equals(own)) continue;
                    pool.execute(() -> {
                        if (Objects.nonNull(match.get())) return;
                        if (probe(ip, port) && match.compareAndSet(null, ip + ":" + port)) pool.shutdownNow();
                    });
                }
            }
            pool.shutdown();
            pool.awaitTermination(15, TimeUnit.SECONDS);
            return match.get();
        } catch (Exception e) {
            return match.get();
        } finally {
            pool.shutdownNow();
        }
    }

    private static List<InetAddress> localAddresses() throws Exception {
        List<InetAddress> addresses = new ArrayList<>();
        for (NetworkInterface n : Collections.list(NetworkInterface.getNetworkInterfaces())) {
            if (!n.isUp() || n.isLoopback()) continue;
            for (InetAddress a : Collections.list(n.getInetAddresses()))
                if (a instanceof Inet4Address && a.isSiteLocalAddress()) addresses.add(a);
        }
        return addresses;
    }

    private static boolean probe(String host, int port) {
        HttpURLConnection c = null;
        try (Socket socket = new Socket()) {
            socket.connect(new InetSocketAddress(host, port), 500);
            c = (HttpURLConnection) new URL("http://" + host + ":" + port + "/?ls").openConnection();
            c.setConnectTimeout(1000);
            c.setReadTimeout(1500);
            if (c.getResponseCode() != 200) return false;
            String body = body(c);
            return body.contains("\"srvinf\"") && body.contains("dropx");
        } catch (Exception e) {
            return false;
        } finally {
            if (Objects.nonNull(c)) c.disconnect();
        }
    }

    private static String body(HttpURLConnection c) throws Exception {
        try (InputStream in = c.getInputStream()) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
            return out.toString("UTF-8");
        }
    }
}
