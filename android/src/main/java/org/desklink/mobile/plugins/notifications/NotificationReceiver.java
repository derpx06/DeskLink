/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/

package org.desklink.mobile.plugins.notifications;

import android.util.Log;
import android.app.Service;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.provider.Settings;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;

import java.util.ArrayList;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;

public class NotificationReceiver extends NotificationListenerService {


    // Reading notifications uses a different kind of permission, because it was added before the runtime permissions model
    public static boolean hasReadNotificationsPermission(Context context) {
        String notificationListenerList = Settings.Secure.getString(context.getContentResolver(), "enabled_notification_listeners");
        if (notificationListenerList == null) {
            return false;
        }
        String thisComponentName = new ComponentName(context, NotificationReceiver.class).flattenToString();
        return notificationListenerList.contains(thisComponentName);
    }


    private boolean connected;

    public interface NotificationListener {
        void onNotificationPosted(StatusBarNotification statusBarNotification);

        void onNotificationRemoved(StatusBarNotification statusBarNotification);

        void onListenerConnected(NotificationReceiver service);

        /** Android unbound the listener: what a plugin shows from it is no longer known. */
        default void onListenerDisconnected() {}
    }

    private final ArrayList<NotificationListener> listeners = new ArrayList<>();

    /** The connected listener, for reading the ranking (a channel's lock-screen setting) of a notification. */
    private static volatile NotificationReceiver connectedInstance;

    /**
     * The lock-screen visibility of the notification's channel as the person set it (API 26+), or
     * {@link NotificationPrivacy#CHANNEL_NO_OVERRIDE} when it is not set or cannot be read.
     */
    public static int channelLockscreenVisibility(StatusBarNotification sbn) {
        NotificationReceiver service = connectedInstance;
        if (service == null || sbn == null || android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.O) {
            return NotificationPrivacy.CHANNEL_NO_OVERRIDE;
        }
        try {
            RankingMap map = service.getCurrentRanking();
            Ranking ranking = new Ranking();
            if (map != null && map.getRanking(sbn.getKey(), ranking) && ranking.getChannel() != null) {
                return ranking.getChannel().getLockscreenVisibility();
            }
        } catch (RuntimeException ignored) {
        }
        return NotificationPrivacy.CHANNEL_NO_OVERRIDE;
    }

    public void addListener(NotificationListener listener) {
        // Once: MprisMediaSession (a singleton) adds itself on every MPRIS plugin start and never left, so each
        // reconnect added another copy that ran every notification callback again on the main thread.
        if (!listeners.contains(listener)) listeners.add(listener);
    }

    public void removeListener(NotificationListener listener) {
        listeners.remove(listener);
    }

    @Override
    public void onNotificationPosted(StatusBarNotification statusBarNotification) {
        //Log.e("NotificationReceiver.onNotificationPosted","listeners: " + listeners.size());
        for (NotificationListener listener : listeners) {
            listener.onNotificationPosted(statusBarNotification);
        }
    }

    @Override
    public void onNotificationRemoved(StatusBarNotification statusBarNotification) {
        for (NotificationListener listener : listeners) {
            listener.onNotificationRemoved(statusBarNotification);
        }
    }

    @Override
    public void onListenerConnected() {
        super.onListenerConnected();
        connectedInstance = this;
        // Android guarantees that querying active notifications is safe only
        // after this lifecycle callback. Publish the state before notifying
        // DeskLink plugins so their initial WebRTC resync cannot race a
        // still-disconnected listener.
        connected = true;
        for (NotificationListener listener : listeners) {
            listener.onListenerConnected(this);
        }
        // Notification access was just granted (this service only connects with it): the plugins that waited for it load now.
        org.desklink.mobile.helpers.PluginAccess.reloadGranted();
    }

    @Override
    public void onListenerDisconnected() {
        if (connectedInstance == this) connectedInstance = null;
        super.onListenerDisconnected();
        connected = false;
        for (NotificationListener listener : new ArrayList<>(listeners)) {
            listener.onListenerDisconnected();
        }
        if (hasReadNotificationsPermission(this)) {
            org.desklink.mobile.helpers.PluginAccess.changed();
        } else {
            // Taken away, not a momentary unbind: what needed it is unloaded (so granting it again loads it), and the desks hear it.
            for (org.desklink.mobile.Device device : org.desklink.mobile.DeskLinkApplication.getInstance().getDevices().values()) {
                device.launchBackgroundReloadPluginsFromSettings();
            }
            org.desklink.mobile.plugins.desksettings.Asks.INSTANCE.reportAll();
        }
        // Android may leave the listener unbound after this; ask for it back (rate limited, only while access is on).
        org.desklink.mobile.helpers.ListenerRebind.INSTANCE.requestIfNeeded(getApplicationContext(), false);
    }

    public static boolean isListenerConnected() {
        NotificationReceiver service = connectedInstance;
        return service != null && service.connected;
    }

    public boolean isConnected() {
        return connected;
    }

    //To use the service from the outer (name)space

    public interface InstanceCallback {
        void onServiceStart(NotificationReceiver service);
    }

    private final static ArrayList<InstanceCallback> callbacks = new ArrayList<>();

    private final static Lock mutex = new ReentrantLock(true);

    //This will be called for each intent launch, even if the service is already started and is reused
    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        //Log.e("NotificationReceiver", "onStartCommand");
        mutex.lock();
        try {
            for (InstanceCallback c : callbacks) {
                try {
                    c.onServiceStart(this);
                } catch (RuntimeException e) {
                    // Access taken away while DeskLink ran: Android refuses the call, which must not end the app.
                    Log.w("NotificationReceiver", "Refused (" + e.getClass().getSimpleName() + ")");
                }
            }
            callbacks.clear();
        } finally {
            mutex.unlock();
        }
        return Service.START_STICKY;
    }


    public static void Start(Context c) {
        WithService(c, null);
    }

    public static void WithService(Context c, final InstanceCallback callback) {
        if (callback != null) {
            mutex.lock();
            try {
                callbacks.add(callback);
            } finally {
                mutex.unlock();
            }
        }
        Intent serviceIntent = new Intent(c, NotificationReceiver.class);
        c.startService(serviceIntent);
    }

}
