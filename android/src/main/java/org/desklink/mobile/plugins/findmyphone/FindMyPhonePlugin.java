/*
 * SPDX-FileCopyrightText: 2015 David Edmundson <david@davidedmundson.co.uk>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/

package org.desklink.mobile.plugins.findmyphone;

import android.Manifest;
import android.app.Activity;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.SharedPreferences;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Build;
import android.os.PowerManager;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.util.Log;

import androidx.annotation.NonNull;
import androidx.core.app.NotificationCompat;
import androidx.core.content.ContextCompat;
import androidx.preference.PreferenceManager;

import org.apache.commons.lang3.ArrayUtils;
import org.desklink.mobile.helpers.DeskNames;
import org.desklink.mobile.helpers.DeviceHelper;
import org.desklink.mobile.helpers.LifecycleHelper;
import org.desklink.mobile.helpers.NotificationHelper;
import org.desklink.mobile.NetworkPacket;
import org.desklink.mobile.plugins.Plugin;
import org.desklink.mobile.plugins.PluginFactory;
import org.desklink.mobile.R;
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol;

@PluginFactory.LoadablePlugin
public class FindMyPhonePlugin extends Plugin {
    public final static String PACKET_TYPE_FINDMYPHONE_REQUEST = DeskLinkProtocol.PACKET_TYPE_FINDMYPHONE_REQUEST;

    private NotificationManager notificationManager;
    private int notificationId;
    private AudioManager audioManager;
    private MediaPlayer mediaPlayer;
    private boolean holdsVolume = false;
    private FlashlightManager flashlightManager;
    private Vibrator vibrator;
    /** Power and volume end the ring, locked or not. */
    private RingButtons buttons;
    /** The ringtone could not be played on the last ring: vibrate and flash instead. */
    private boolean silent;
    private boolean audioFailureLogged;

    @Override
    public @NonNull String getDisplayName() {
        switch (DeviceHelper.getDeviceType()) {
            case TV:
                return context.getString(R.string.findmyphone_title_tv);
            case TABLET:
                return context.getString(R.string.findmyphone_title_tablet);
            case PHONE:
            default:
                return context.getString(R.string.findmyphone_title);
        }
    }

    @Override
    public @NonNull String getDescription() {
        return context.getString(R.string.findmyphone_description);
    }

    @Override
    public boolean onCreate() {
        notificationManager = ContextCompat.getSystemService(context, NotificationManager.class);
        notificationId = (int) System.currentTimeMillis();
        audioManager = ContextCompat.getSystemService(context, AudioManager.class);
        flashlightManager = new FlashlightManager(context);

        vibrator = ContextCompat.getSystemService(context, Vibrator.class);
        buttons = new RingButtons(context, this::endRing);
        // The player is built when the phone rings, never here: a ringtone that cannot be prepared
        // (no audio device, a missing or not-yet-unlocked file) must not unload the plugin.
        return true;
    }

    @Override
    public void onDestroy() {
        stopPlaying();
        stopFlashing();
        // An ongoing "Found it" must not outlive the ring it stops.
        if (notificationManager != null) hideNotification();
        audioManager = null;
        flashlightManager = null;
    }

    @Override
    public boolean onPacketReceived(@NonNull NetworkPacket np) {
        // The plugin always rings (sound, light, the minute limit): the screen is only what is shown while it does. So a ring is never
        // lost when the screen cannot open, and a second computer ringing while a screen is up still rings.
        RingState.begin(getDevice().getDeviceId());
        startPlaying();
        startFlashing();
        if (RingRules.INSTANCE.display(Build.VERSION.SDK_INT, LifecycleHelper.isInForeground()) == RingRules.Display.ACTIVITY) {
            context.startActivity(FindMyPhoneActivity.Companion.intent(context, getDevice().getDeviceId()));
            // If the screen never comes up (Android blocked the start after the foreground check), the heads-up notification is the way.
            final String id = getDevice().getDeviceId();
            ringLimit.postDelayed(() -> {
                if (!RingState.getScreenUp() && id.equals(RingState.INSTANCE.getActive().getValue())) showBroadcastNotification();
            }, SCREEN_WAIT_MS);
        } else {
            // A full-screen intent would need USE_FULL_SCREEN_INTENT, which Play grants only to calling and alarm apps:
            // a heads-up alarm notification instead (Stop, Found it; a tap opens the ring screen).
            showBroadcastNotification();
        }
        return true;
    }

    /** How long the ring screen has to open before the notification is posted for it. */
    private static final long SCREEN_WAIT_MS = 1500;

    private void showBroadcastNotification() {
        Intent intent = new Intent(context, FindMyPhoneReceiver.class);
        intent.addFlags(Intent.FLAG_RECEIVER_FOREGROUND);
        intent.setAction(FindMyPhoneReceiver.ACTION_FOUND_IT);
        intent.putExtra(FindMyPhoneReceiver.EXTRA_DEVICE_ID, getDevice().getDeviceId());
        // Two computers may ring at once: Android takes intents that differ only in extras for one, and Stop then stopped the other.
        Uri computer = Uri.fromParts("desklink-ring", getDevice().getDeviceId(), null);
        intent.setData(computer);

        int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
        PendingIntent stop = PendingIntent.getBroadcast(context, 0, intent, flags);
        PendingIntent found = PendingIntent.getBroadcast(context, 2, intent, flags);
        PendingIntent open = PendingIntent.getActivity(context, 1, FindMyPhoneActivity.Companion.intent(context, getDevice().getDeviceId()).setData(computer), flags);

        createNotification(open, stop, found);
    }

    private void createNotification(PendingIntent open, PendingIntent stop, PendingIntent found) {
        NotificationCompat.Builder notification = new NotificationCompat.Builder(context, NotificationHelper.Channels.FIND_PHONE);
        notification
                .setSmallIcon(R.drawable.ic_notification)
                .setOngoing(false)
                .setContentIntent(open)
                .setCategory(NotificationCompat.CATEGORY_ALARM)
                .setPriority(NotificationCompat.PRIORITY_MAX)
                .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
                .setOngoing(true)
                .setOnlyAlertOnce(false)
                // Gone by itself with the ring, if nothing else cleared it.
                .setTimeoutAfter(RingVolume.RING_LIMIT_MS)
                .setContentTitle(context.getString(R.string.ring_from, DeskNames.INSTANCE.of(getDevice().getDeviceId())))
                .setContentText(context.getString(R.string.ring_notification_text))
                .setStyle(new NotificationCompat.BigTextStyle().bigText(context.getString(R.string.ring_notification_text)))
                .addAction(0, context.getString(R.string.ring_stop), stop)
                .addAction(0, context.getString(R.string.findmyphone_found), found);
        notification.setGroup("BackgroundService");

        notificationManager.notify(notificationId, notification.build());
    }

    void startPlaying() {
        if (audioManager == null || mediaPlayer != null || silent) {
            return; // destroyed, or already ringing
        }
        mediaPlayer = preparePlayer();
        if (mediaPlayer == null) {
            silent = true;
            startVibrating();
            scheduleRingLimit(); // a silent ring ends after the minute too
            return;
        }
        // Make sure we are heard even when the phone is silent, restore original volume later
        try {
            RingVolume.acquire(context, audioManager);
            holdsVolume = true;
            mediaPlayer.start();
        } catch (RuntimeException e) {
            // A throw left the player set and every later ring returned at the guard above: let it go and ring silently (PHONE-EXTRAS-9).
            try { mediaPlayer.release(); } catch (RuntimeException ignored) { }
            mediaPlayer = null;
            if (holdsVolume) { RingVolume.release(context, audioManager); holdsVolume = false; }
            silent = true;
            startVibrating();
        }
        scheduleRingLimit();
    }

    private final android.os.Handler ringLimit = new android.os.Handler(android.os.Looper.getMainLooper());

    /** A ring that nobody stops ends by itself after a minute (sound, light and notification). */
    private void scheduleRingLimit() {
        ringLimit.removeCallbacksAndMessages(null);
        ringLimit.postDelayed(this::endRing, RingVolume.RING_LIMIT_MS);
        buttons.start();
    }

    /** Sound, light and notification, all at once. */
    void endRing() {
        stopPlaying();
        stopFlashing();
        hideNotification();
    }

    private MediaPlayer preparePlayer() {
        MediaPlayer player = new MediaPlayer();
        try {
            SharedPreferences prefs = PreferenceManager.getDefaultSharedPreferences(context);
            String ringtoneString = prefs.getString(context.getString(R.string.findmyphone_preference_key_ringtone), "");
            Uri ringtone = ringtoneString.isEmpty() ? Settings.System.DEFAULT_RINGTONE_URI : Uri.parse(ringtoneString);
            player.setDataSource(context, ringtone);
            AudioAttributes audioAttributes = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ALARM)
                .setContentType(AudioAttributes.CONTENT_TYPE_UNKNOWN)
                .setFlags(AudioAttributes.FLAG_AUDIBILITY_ENFORCED)
                .build();
            player.setWakeMode(context, PowerManager.SCREEN_DIM_WAKE_LOCK); // Prevent screen turning off, requires WAKE_LOCK permission
            player.setAudioAttributes(audioAttributes);
            player.setLooping(true);
            player.prepare();
            return player;
        } catch (Exception e) {
            player.release();
            if (!audioFailureLogged) {
                audioFailureLogged = true;
                Log.e("FindMyPhonePlugin", "Ringtone cannot be played; vibrating and flashing instead", e);
            }
            return null;
        }
    }

    @SuppressWarnings("deprecation") // vibrate(long[], int) is the only option below API 26
    private void startVibrating() {
        if (vibrator == null || !vibrator.hasVibrator()) {
            return;
        }
        long[] pattern = {0, 800, 400};
        AudioAttributes alarm = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            vibrator.vibrate(VibrationEffect.createWaveform(pattern, 0), alarm);
        } else {
            vibrator.vibrate(pattern, 0, alarm);
        }
    }

    void startFlashing() {
        // Without sound the flashlight is how the phone is found, so it flashes even when not opted in.
        if ((silent || isFlashlightEnabledInSettings()) && isPermissionGranted(Manifest.permission.CAMERA)) {
            flashlightManager.startFlashing();
        }
    }

    void hideNotification() {
        notificationManager.cancel(notificationId);
    }

    void stopPlaying() {
        RingState.end(getDevice() == null ? null : getDevice().getDeviceId());
        if (buttons != null) buttons.stop();
        if (audioManager == null) {
            // The Plugin was destroyed (probably the device disconnected)
            return;
        }
        ringLimit.removeCallbacksAndMessages(null);
        if (silent) {
            silent = false;
            if (vibrator != null) {
                vibrator.cancel();
            }
        }
        if (mediaPlayer == null) {
            return;
        }
        if (holdsVolume) {
            holdsVolume = false;
            RingVolume.release(context, audioManager);
        }
        mediaPlayer.stop();
        mediaPlayer.release();
        mediaPlayer = null;
    }

    void stopFlashing() {
        if (flashlightManager != null) {
            flashlightManager.stopFlashing();
        }
    }

    @Override
    public @NonNull String[] getSupportedPacketTypes() {
        return new String[]{PACKET_TYPE_FINDMYPHONE_REQUEST};
    }

    @Override
    public @NonNull String[] getOutgoingPacketTypes() {
        return ArrayUtils.EMPTY_STRING_ARRAY;
    }

    @NonNull
    @Override
    protected String[] getRequiredPermissions() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            return new String[]{Manifest.permission.POST_NOTIFICATIONS};
        } else {
            return ArrayUtils.EMPTY_STRING_ARRAY;
        }
    }

    @Override
    protected int getPermissionExplanation() {
        return R.string.findmyphone_notifications_explanation;
    }

    /** The flashlight is a fixed default (off); with no sound it still flashes, see {@link #startPlaying}. */
    private boolean isFlashlightEnabledInSettings() {
       return false;
    }
}
