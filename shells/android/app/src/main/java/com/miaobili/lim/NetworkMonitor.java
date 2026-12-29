package com.miaobili.lim;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.ProxyInfo;
import android.net.RouteInfo;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.net.InetAddress;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * Watches the Android default network and emits coalesced network-change
 * notifications when the active network handle, transport set, or route/IP
 * signature actually changes (ignoring initial registration and RSSI jitter).
 */
final class NetworkMonitor {
    private static final String TAG = "MiaoBiliNet";
    private static final long COALESCE_AVAILABLE_MS = 150L;

    interface Listener {
        void onNetworkChanged(boolean available, boolean unmetered, boolean initial);
    }

    private final ConnectivityManager connectivity;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Listener listener;

    private boolean registered;
    private boolean closed;

    // Main-thread-only baseline state.
    private boolean activeAvailable;
    private long activeHandle;
    private boolean hasActiveTransports;
    private int activeTransports;
    private boolean activeUnmetered;
    private String activeRouteSignature;

    private boolean pendingNotify;
    private boolean pendingAvailable;
    private boolean pendingUnmetered;
    private final Runnable emitPending = this::emitPendingOnMain;

    private void emitPendingOnMain() {
        pendingNotify = false;
        if (closed) return;
        listener.onNetworkChanged(pendingAvailable, pendingUnmetered, false);
    }

    private final ConnectivityManager.NetworkCallback callback = new ConnectivityManager.NetworkCallback() {
        @Override
        public void onAvailable(Network network) {
            if (closed || network == null) return;
            long handle = network.getNetworkHandle();
            NetworkCapabilities caps = safeCapabilities(network);
            LinkProperties lp = safeLinkProperties(network);
            boolean hasCaps = caps != null;
            int transports = hasCaps ? transportMask(caps) : 0;
            boolean unmetered = hasCaps && isUnmetered(caps);
            String sig = lp != null ? routeSignature(lp) : null;
            main.post(() -> handleAvailable(handle, hasCaps, transports, unmetered, sig));
        }

        @Override
        public void onLost(Network network) {
            if (closed || network == null) return;
            long handle = network.getNetworkHandle();
            main.post(() -> handleLost(handle));
        }

        @Override
        public void onCapabilitiesChanged(Network network, NetworkCapabilities caps) {
            if (closed || network == null || caps == null) return;
            long handle = network.getNetworkHandle();
            int transports = transportMask(caps);
            boolean unmetered = isUnmetered(caps);
            main.post(() -> handleCapabilities(handle, transports, unmetered));
        }

        @Override
        public void onLinkPropertiesChanged(Network network, LinkProperties lp) {
            if (closed || network == null || lp == null) return;
            long handle = network.getNetworkHandle();
            String sig = routeSignature(lp);
            main.post(() -> handleLinkProperties(handle, sig));
        }
    };

    NetworkMonitor(Context context, Listener listener) {
        this.connectivity = context.getApplicationContext().getSystemService(ConnectivityManager.class);
        this.listener = listener;
    }

    void start() {
        if (closed || registered || connectivity == null) return;
        seedBaseline();
        listener.onNetworkChanged(activeAvailable, activeUnmetered, true);
        try {
            connectivity.registerDefaultNetworkCallback(callback);
            registered = true;
        } catch (RuntimeException failure) {
            Log.w(TAG, "Cannot register default network callback", failure);
        }
    }

    /**
     * Re-checks the active default network on Activity resume in case the OS
     * deferred or dropped callbacks while the app was frozen in the background.
     */
    void recheckOnResume() {
        if (closed || connectivity == null) return;
        Network active = safeActiveNetwork();
        if (active == null) {
            if (activeAvailable) {
                activeAvailable = false;
                activeHandle = 0L;
                hasActiveTransports = false;
                activeTransports = 0;
                activeUnmetered = false;
                activeRouteSignature = null;
                emitImmediate(false, false, false);
            }
            return;
        }
        long handle = active.getNetworkHandle();
        NetworkCapabilities caps = safeCapabilities(active);
        LinkProperties lp = safeLinkProperties(active);
        boolean hasCaps = caps != null;
        int transports = hasCaps ? transportMask(caps) : activeTransports;
        boolean unmetered = hasCaps ? isUnmetered(caps) : activeUnmetered;
        String sig = lp != null ? routeSignature(lp) : activeRouteSignature;
        boolean changed = !activeAvailable
                || handle != activeHandle
                || (hasCaps && hasActiveTransports && transports != activeTransports)
                || (sig != null && activeRouteSignature != null && !sig.equals(activeRouteSignature));
        boolean unmeteredChanged = hasCaps && hasActiveTransports && unmetered != activeUnmetered;
        activeAvailable = true;
        activeHandle = handle;
        if (hasCaps) {
            hasActiveTransports = true;
            activeTransports = transports;
            activeUnmetered = unmetered;
        }
        if (sig != null) {
            activeRouteSignature = sig;
        }
        if (changed) {
            emitImmediate(true, activeUnmetered, false);
        } else if (unmeteredChanged) {
            emitImmediate(true, activeUnmetered, true);
        }
    }

    void close() {
        if (closed) return;
        closed = true;
        pendingNotify = false;
        main.removeCallbacks(emitPending);
        if (registered && connectivity != null) {
            registered = false;
            try {
                connectivity.unregisterNetworkCallback(callback);
            } catch (RuntimeException ignored) {
                // Already unregistered or system tearing down.
            }
        }
    }

    private void seedBaseline() {
        Network active = safeActiveNetwork();
        if (active == null) {
            activeAvailable = false;
            activeHandle = 0L;
            hasActiveTransports = false;
            activeTransports = 0;
            activeUnmetered = false;
            activeRouteSignature = null;
            return;
        }
        activeAvailable = true;
        activeHandle = active.getNetworkHandle();
        NetworkCapabilities caps = safeCapabilities(active);
        if (caps != null) {
            hasActiveTransports = true;
            activeTransports = transportMask(caps);
            activeUnmetered = isUnmetered(caps);
        }
        LinkProperties lp = safeLinkProperties(active);
        activeRouteSignature = lp != null ? routeSignature(lp) : null;
    }

    private void handleAvailable(long handle, boolean hasCaps, int transports, boolean unmetered, String sig) {
        if (closed) return;
        boolean changed = !activeAvailable || handle != activeHandle;
        activeAvailable = true;
        activeHandle = handle;
        if (hasCaps) {
            hasActiveTransports = true;
            activeTransports = transports;
            activeUnmetered = unmetered;
        } else if (changed) {
            hasActiveTransports = false;
            activeTransports = 0;
            activeUnmetered = false;
        }
        if (changed) {
            activeRouteSignature = sig;
            scheduleAvailable(activeUnmetered);
        } else {
            if (hasCaps && pendingNotify && pendingAvailable) {
                pendingUnmetered = activeUnmetered;
            }
            if (sig != null) {
                if (activeRouteSignature != null && !activeRouteSignature.equals(sig)) {
                    activeRouteSignature = sig;
                    scheduleAvailable(activeUnmetered);
                } else {
                    activeRouteSignature = sig;
                }
            }
        }
    }

    private void handleLost(long handle) {
        if (closed) return;
        if (!activeAvailable || handle != activeHandle) return;
        activeAvailable = false;
        activeHandle = 0L;
        hasActiveTransports = false;
        activeTransports = 0;
        activeUnmetered = false;
        activeRouteSignature = null;
        emitImmediate(false, false, false);
    }

    private void handleCapabilities(long handle, int transports, boolean unmetered) {
        if (closed) return;
        boolean newNetwork = !activeAvailable || handle != activeHandle;
        boolean transportChanged = !newNetwork && hasActiveTransports && transports != activeTransports;
        boolean unmeteredChanged = !newNetwork && hasActiveTransports && unmetered != activeUnmetered;
        activeAvailable = true;
        activeHandle = handle;
        hasActiveTransports = true;
        activeTransports = transports;
        activeUnmetered = unmetered;
        if (newNetwork) {
            activeRouteSignature = null;
            scheduleAvailable(unmetered);
        } else if (transportChanged) {
            scheduleAvailable(unmetered);
        } else if (pendingNotify && pendingAvailable) {
            pendingUnmetered = unmetered;
        } else if (unmeteredChanged) {
            listener.onNetworkChanged(true, unmetered, true);
        }
    }

    private void handleLinkProperties(long handle, String sig) {
        if (closed) return;
        if (!activeAvailable || handle != activeHandle) {
            activeAvailable = true;
            activeHandle = handle;
            hasActiveTransports = false;
            activeTransports = 0;
            activeRouteSignature = sig;
            scheduleAvailable(activeUnmetered);
            return;
        }
        if (activeRouteSignature == null) {
            activeRouteSignature = sig;
            return;
        }
        if (!activeRouteSignature.equals(sig)) {
            activeRouteSignature = sig;
            scheduleAvailable(activeUnmetered);
        }
    }

    private void scheduleAvailable(boolean unmetered) {
        pendingAvailable = true;
        pendingUnmetered = unmetered;
        if (!pendingNotify) {
            pendingNotify = true;
            main.postDelayed(emitPending, COALESCE_AVAILABLE_MS);
        }
    }

    private void emitImmediate(boolean available, boolean unmetered, boolean initial) {
        pendingNotify = false;
        main.removeCallbacks(emitPending);
        if (!closed) {
            listener.onNetworkChanged(available, unmetered, initial);
        }
    }

    private Network safeActiveNetwork() {
        try {
            return connectivity.getActiveNetwork();
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    private NetworkCapabilities safeCapabilities(Network network) {
        try {
            return connectivity.getNetworkCapabilities(network);
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    private LinkProperties safeLinkProperties(Network network) {
        try {
            return connectivity.getLinkProperties(network);
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    private static int transportMask(NetworkCapabilities caps) {
        int mask = 0;
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)) mask |= 1 << 0;
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) mask |= 1 << 1;
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_BLUETOOTH)) mask |= 1 << 2;
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)) mask |= 1 << 3;
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) mask |= 1 << 4;
        return mask;
    }

    private static boolean isUnmetered(NetworkCapabilities caps) {
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                && !caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR);
    }

    private static String routeSignature(LinkProperties lp) {
        StringBuilder sb = new StringBuilder(160);
        String iface = lp.getInterfaceName();
        sb.append(iface == null ? "" : iface).append('=');
        List<LinkAddress> addresses = lp.getLinkAddresses();
        if (addresses != null && !addresses.isEmpty()) {
            List<String> sorted = new ArrayList<>(addresses.size());
            for (LinkAddress addr : addresses) {
                if (addr != null) {
                    sorted.add(addr.toString());
                }
            }
            Collections.sort(sorted);
            for (int i = 0; i < sorted.size(); i++) {
                if (i > 0) sb.append(',');
                sb.append(sorted.get(i));
            }
        }
        List<RouteInfo> routes = lp.getRoutes();
        if (routes != null && !routes.isEmpty()) {
            List<String> sorted = new ArrayList<>(routes.size());
            for (RouteInfo route : routes) {
                if (route != null && route.isDefaultRoute()) {
                    sorted.add(route.toString());
                }
            }
            Collections.sort(sorted);
            for (String route : sorted) {
                sb.append("|rt:").append(route);
            }
        }
        List<InetAddress> dnsServers = lp.getDnsServers();
        if (dnsServers != null && !dnsServers.isEmpty()) {
            List<String> sorted = new ArrayList<>(dnsServers.size());
            for (InetAddress dns : dnsServers) {
                if (dns != null && dns.getHostAddress() != null) {
                    sorted.add(dns.getHostAddress());
                }
            }
            Collections.sort(sorted);
            for (String dns : sorted) {
                sb.append("|dns:").append(dns);
            }
        }
        ProxyInfo proxy = lp.getHttpProxy();
        if (proxy != null) {
            sb.append("|proxy:").append(proxy.getHost()).append(':').append(proxy.getPort());
        }
        return sb.toString();
    }
}
