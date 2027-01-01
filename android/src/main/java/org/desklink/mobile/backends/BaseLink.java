/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/

package org.desklink.mobile.backends;

import android.content.Context;
import android.util.Log;

import androidx.annotation.NonNull;
import androidx.annotation.WorkerThread;

import org.desklink.mobile.Device;
import org.desklink.mobile.DeviceInfo;
import org.desklink.mobile.NetworkPacket;
import org.json.JSONException;

import java.io.IOException;


public abstract class BaseLink {

    public interface PacketReceiver {
        void onPacketReceived(@NonNull NetworkPacket np);
    }

    protected final Context context;
    private final BaseLinkProvider linkProvider;
    // (The reader thread delivers while another adds or removes.)
    private final java.util.concurrent.CopyOnWriteArrayList<PacketReceiver> receivers = new java.util.concurrent.CopyOnWriteArrayList<>();

    /** What came before the first receiver was added (the reader starts first), in order. Guarded by {@link #receivers}; unused for good after. */
    private final java.util.ArrayDeque<NetworkPacket> early = new java.util.ArrayDeque<>();
    private int earlyBytes = 0;
    private volatile boolean hadReceiver = false;
    static final int MAX_EARLY_PACKETS = 16;
    static final int MAX_EARLY_BYTES = 256 * 1024;

    protected BaseLink(@NonNull Context context, @NonNull BaseLinkProvider linkProvider) {
        this.context = context;
        this.linkProvider = linkProvider;
    }

    /* To be implemented by each link for pairing handlers */
    public abstract String getName();

    public abstract DeviceInfo getDeviceInfo();

    /** The carrier, as far as pairing is concerned (see {@link PairingTransport}); a new carrier names itself here. */
    public PairingTransport.Kind pairingTransport() {
        return PairingTransport.Kind.LAN;
    }

    public String getDeviceId() {
        return getDeviceInfo().id;
    }

    public BaseLinkProvider getLinkProvider() {
        return linkProvider;
    }

    public void addPacketReceiver(@NonNull PacketReceiver pr) {
        synchronized (receivers) {
            receivers.add(pr);
            if (hadReceiver) return;
            // Under the lock, so a packet arriving meanwhile waits its turn behind these.
            for (NetworkPacket np : early) {
                try {
                    pr.onPacketReceived(np);
                } catch (RuntimeException e) {
                    Log.w("DeskLink/BaseLink", "An early " + np.getType() + " packet failed", e);
                }
            }
            early.clear();
            hadReceiver = true;
        }
    }
    public void removePacketReceiver(@NonNull PacketReceiver pr) {
        receivers.remove(pr);
    }

    //Should be called from a background thread listening for packets
    public void packetReceived(@NonNull NetworkPacket np) {
        if (!hadReceiver) {
            synchronized (receivers) {
                if (!hadReceiver) {
                    hold(np);
                    return;
                }
            }
        }
        for(PacketReceiver pr : receivers) {
            pr.onPacketReceived(np);
        }
    }

    private void hold(NetworkPacket np) {
        int bytes;
        try {
            bytes = np.serialize().length();
        } catch (JSONException e) {
            return;
        }
        if (early.size() >= MAX_EARLY_PACKETS || earlyBytes + bytes > MAX_EARLY_BYTES) {
            Log.w("DeskLink/BaseLink", "Dropped a " + np.getType() + " packet: too much before the link was ready");
            return;
        }
        earlyBytes += bytes;
        early.add(np);
    }

    public void disconnect() {
        linkProvider.onConnectionLost(this);
    }

    //TO OVERRIDE, should be sync. If sendPayloadFromSameThread is false, it should only block to send the packet but start a separate thread to send the payload.
    @WorkerThread
    public abstract boolean sendPacket(@NonNull NetworkPacket np, @NonNull Device.SendPacketStatusCallback callback, boolean sendPayloadFromSameThread) throws IOException;
}
