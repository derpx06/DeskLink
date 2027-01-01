/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.home

import android.content.Context
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.R
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.clipboard.ClipboardPlugin
import org.desklink.mobile.plugins.mpris.MprisPlugin
import org.desklink.mobile.plugins.permissions.Effective
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerFeatures
import org.desklink.mobile.protocol.desklinkv9.Caps
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.plugins.mpris.MediaControl as MprisControlState
import org.desklink.mobile.plugins.screen.PhoneScreenCaptureService
import org.desklink.mobile.plugins.screen.ScreenControlPlugin
import org.desklink.mobile.plugins.share.TransferProgress
import org.desklink.mobile.ui.compose.components.SessionPreviews
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.extensions.device.toUiModel

/** Reads Home's state from the live device objects; called on every refresh tick. */
object HomeModel {
    val clipboardKey: String = Plugin.getPluginKey(ClipboardPlugin::class.java)

    fun pairedDevices(): List<Device> =
        DeskLinkApplication.getInstance().devices.values.filter { it.isPaired }.sortedBy { it.name.lowercase() }

    fun build(context: Context, device: Device, paired: List<Device>, history: List<org.desklink.mobile.plugins.share.TransferRecord> = emptyList()): HomeState {
        val app = DeskLinkApplication.getInstance()
        val id = device.deviceId
        val connection = device.toUiModel().connection
        val terminal = app.terminalClient(id)?.state?.value
        val unlock = effective(device, PaletteModel.Action.UNLOCK)
        val previews = SessionPreviews.of(context, id, lineCount = 2)
        return HomeState(
            deviceId = id,
            name = device.name,
            connection = connection,
            updateNeeded = org.desklink.mobile.DeviceInfo.updateNeeded(device.hasActiveWebRtcFeatureTransport, device.isReachable, org.desklink.mobile.BuildConfig.VERSION_NAME, device.deviceInfo.appVersion),
            away = org.desklink.mobile.backends.relay.RelayLinkProvider.unreachableWords(device),
            computers = paired.map { ComputerRow(it.deviceId, it.name, it.toUiModel().connection, it.connectionPath, it.deviceType, PeerFeatures.allowed(it.deviceId).size) },
            notificationsOff = HomeDerive.notificationsOff(android.os.Build.VERSION.SDK_INT, androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED),
            live = LiveSessions(
                screen = device.getPlugin(ScreenControlPlugin::class.java)?.remoteLive == true,
                terminals = terminal?.sessions?.count { it.attached && !it.gone } ?: 0,
                phoneScreen = PhoneScreenCaptureService.sharingDeviceId == id,
                audio = org.desklink.mobile.plugins.audio.PhoneAudio.sendingSource
                    .takeIf { org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo == id },
                hearing = org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom == id,
                glide = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.isGliding(id),
            ),
            media = media(context, device),
            terminalCount = terminal?.sessions?.count { !it.gone } ?: 0,
            terminalLines = previews.firstOrNull { it.lines.isNotEmpty() }?.lines?.takeLast(2).orEmpty(),
            terminalNewest = previews.lastOrNull()?.name ?: terminal?.sessions?.lastOrNull { !it.gone }?.title?.ifBlank { null },
            transfer = TransferProgress.visibleFor(id)?.let { tr ->
                HomeTransfer(
                    name = tr.title,
                    label = when {
                        tr.resuming -> context.getString(R.string.home_transfer_resuming)
                        tr.failed -> context.getString(R.string.home_transfer_failed)
                        tr.finished -> context.getString(if (tr.upload) R.string.home_transfer_sent else R.string.home_transfer_received)
                        // The percent stands beside the name; the words are the way it travels.
                        else -> org.desklink.mobile.plugins.share.TransferNotification.laneWord(context, id, tr.upload, tr.title)
                            ?: context.getString(if (tr.upload) R.string.home_transfer_sending else R.string.home_transfer_receiving)
                    },
                    progress = if (tr.finished) 1f else tr.percent?.let { it / 100f },
                    upload = tr.upload,
                    active = !tr.finished && !tr.failed && !tr.saving,
                    state = when {
                        tr.failed -> org.desklink.mobile.ui.compose.screen.transfers.LiveState.FAILED
                        tr.resuming -> org.desklink.mobile.ui.compose.screen.transfers.LiveState.PAUSED
                        else -> org.desklink.mobile.ui.compose.screen.transfers.LiveState.RUNNING
                    },
                )
            },
            clipboardOn = device.isPluginEnabled(clipboardKey),
            deskSoundOn = org.desklink.mobile.plugins.audio.PhoneAudio.playDeskSound(context, id),
            historyCount = history.size,
            recent = HomeDerive.recentFiles(history),
            clipboardPreview = if (device.isPluginEnabled(clipboardKey)) org.desklink.mobile.plugins.clipboard.ClipboardListener.instance(context).preview().let(HomeDerive::clipboardPreview) else null,
            canUnlock = !device.cannot(Caps.UNLOCK_NONE) && connection == DeviceConnection.LOCAL && unlock == Effective.Enabled &&
                device.getPlugin(org.desklink.mobile.plugins.deskunlock.DeskUnlockPlugin::class.java) != null,
            unlockBlocker = if (device.cannot(Caps.UNLOCK_NONE)) Blocker.CANT_UNLOCK else unlockBlocker(unlock, device.getPlugin(org.desklink.mobile.plugins.deskunlock.DeskUnlockPlugin::class.java) != null),
            offers = offers(context, device),
            history = history.take(HISTORY_SEARCHED),
            terminalAttention = org.desklink.mobile.plugins.terminal.TerminalAttentionBadge.has(id),
            phone = PhoneFacts(glide = glide(context, device)),
            relayAvailable = org.desklink.mobile.backends.relay.RelaySettings.enabled() &&
                org.desklink.mobile.backends.relay.RelayLinkProvider.statusLive.value == org.desklink.mobile.backends.relay.RelayLinkProvider.Status.ONLINE,
        )
    }

    /** How many files the palette can search. */
    const val HISTORY_SEARCHED = 50

    private fun offers(context: Context, device: Device): HomeOffers {
        fun menu(name: Int) = device.loadedPlugins.values.any { p -> p.getUiMenuEntries().any { it.name == context.getString(name) } }
        val share = device.getPlugin(org.desklink.mobile.plugins.share.SharePlugin::class.java) != null
        val why = PLUGIN_FOR.mapNotNull { (action, cls) -> blocker(device, Plugin.getPluginKey(cls))?.let { action to it } }.toMap()
        val health = PEER_FEATURES.keys.mapNotNull { action -> health(device, action)?.let { action to it } }.toMap()
        return HomeOffers(
            lacks = device.lacks,
            why = why,
            peer = health.mapValues { HomeDerive.fromHealth(it.value) },
            health = health,
            files = share,
            clipboard = device.getPlugin(ClipboardPlugin::class.java) != null,
            link = share,
            screen = device.getPlugin(ScreenControlPlugin::class.java) != null,
            ring = menu(R.string.ring),
            ping = menu(R.string.send_ping),
            lock = menu(R.string.lock_remote_device),
            terminals = org.desklink.mobile.plugins.permissions.Compat.supported(org.desklink.mobile.plugins.permissions.PeerKind.PHONE, org.desklink.mobile.plugins.permissions.PeerKind.of(device.deviceType), Neutral.TERMINALS),
        )
    }

    /** The handover types and the peer's grant behind each action of Home that reads the effective view (null key: only the handover). */
    class PeerFeature(val key: String?, val types: List<String>)

    val PEER_FEATURES: Map<String, PeerFeature> = mapOf(
        PaletteModel.Action.SEND_FILES to PeerFeature(Neutral.FILES, listOf(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST)),
        PaletteModel.Action.SEND_LINK to PeerFeature(Neutral.FILES, listOf(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST)),
        // The screen's control plane is the remote-session channel, not a bridge packet: it needs the handover and the peer's grant.
        PaletteModel.Action.DESK_SCREEN to PeerFeature(Neutral.SCREEN, emptyList()),
        PaletteModel.Action.RING to PeerFeature(null, listOf(DeskLinkProtocol.PACKET_TYPE_FINDMYPHONE_REQUEST)),
        PaletteModel.Action.PING to PeerFeature(null, listOf(DeskLinkProtocol.PACKET_TYPE_PING)),
        PaletteModel.Action.LOCK to PeerFeature(null, listOf(DeskLinkProtocol.PACKET_TYPE_LOCK_REQUEST)),
        PaletteModel.Action.UNLOCK to PeerFeature(Neutral.UNLOCK, listOf(DeskLinkProtocol.PACKET_TYPE_UNLOCK_REQUEST)),
    )

    /** [action] with [device] as the effective view says it (handover, the peer's grant and its own blocks). */
    fun effective(device: Device, action: String): Effective {
        val f = PEER_FEATURES.getValue(action)
        return PeerFeatures.effective(device.deviceId, f.key, f.types)
    }

    /** Why [action] cannot work with [device] (handover, the peer's grant and reported requirements); null when it can. */
    fun health(device: Device, action: String): org.desklink.mobile.plugins.permissions.Health.Blocker? {
        val f = PEER_FEATURES.getValue(action)
        return PeerFeatures.health(device.deviceId, f.key, f.types)
    }

    /** The effective view as Home's reasons: null when usable. */
    fun blockerOf(e: Effective): Blocker? = when (e) {
        Effective.Enabled -> null
        is Effective.AskPeer -> Blocker.ASK_PEER
        is Effective.Disabled -> when (e.reason) {
            Effective.CONNECTING -> Blocker.CONNECTING
            Neutral.NOT_SUPPORTED -> Blocker.DESK_OFF
            else -> Blocker.PEER_BLOCKED
        }
    }

    /** Why "Unlock" cannot be used (it is dimmed with this line); [NOT_SAME_WIFI] when only the network is missing. */
    fun unlockBlocker(e: Effective, plugin: Boolean): Blocker = when {
        !plugin -> Blocker.DESK_OFF
        e is Effective.AskPeer -> Blocker.UNLOCK_OFF
        e is Effective.Disabled -> blockerOf(e) ?: Blocker.DESK_OFF
        else -> Blocker.NOT_SAME_WIFI
    }

    /** The phone's plugin behind each of Home's computer actions: what [blocker] looks at, and what "Turn on" or "Allow" acts on. */
    val PLUGIN_FOR: Map<String, Class<out Plugin>> = mapOf(
        PaletteModel.Action.SEND_FILES to org.desklink.mobile.plugins.share.SharePlugin::class.java,
        PaletteModel.Action.SEND_LINK to org.desklink.mobile.plugins.share.SharePlugin::class.java,
        PaletteModel.Action.SEND_CLIPBOARD to ClipboardPlugin::class.java,
        PaletteModel.Action.DESK_SCREEN to ScreenControlPlugin::class.java,
        PaletteModel.Action.SHARE_SCREEN to ScreenControlPlugin::class.java,
        PaletteModel.Action.RING to org.desklink.mobile.plugins.findremotedevice.FindRemoteDevicePlugin::class.java,
        PaletteModel.Action.PING to org.desklink.mobile.plugins.ping.PingPlugin::class.java,
        PaletteModel.Action.LOCK to org.desklink.mobile.plugins.lockdevice.LockDevicePlugin::class.java,
        // This phone's per-computer features listed by "Everything DeskLink does".
        Everything.NOTIFICATIONS to org.desklink.mobile.plugins.notifications.NotificationsPlugin::class.java,
        Everything.DESK_NOTIFICATIONS to org.desklink.mobile.plugins.receivenotifications.ReceiveNotificationsPlugin::class.java,
        Everything.CALLS to org.desklink.mobile.plugins.telephony.TelephonyPlugin::class.java,
        Everything.CONTACTS to org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java,
        Everything.MEDIA to MprisPlugin::class.java,
    )

    /** Glide with [device]: whether its DeskLink takes it, this phone's switch and service, and what it last asked or was refused. */
    private fun glide(context: Context, device: Device): GlideFacts {
        val id = device.deviceId
        val glide = org.desklink.mobile.plugins.inputdevicesreceiver.Glide
        return GlideFacts(
            deskCan = device.getPlugin(org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin::class.java) != null &&
                device.featureActive(org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol.PACKET_TYPE_SHARE_INPUT_DEVICES),
            on = glide.allowed(context, id),
            service = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            asking = glide.asking(id),
            refusedLocked = glide.refusedLocked(id),
            setupNeeded = GlideSetup.needed(org.desklink.mobile.plugins.permissions.LocalPermissions.report(context, device), org.desklink.mobile.plugins.permissions.PeerKind.of(device.deviceType)),
            serviceListed = org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.enabled(context),
        )
    }

    /** Why a plugin is not working: off on this phone, waiting for a permission, or (anything else) not offered by the computer. */
    fun blocker(device: Device, key: String): Blocker? = blocker(
        loaded = device.loadedPlugins[key] != null && !device.pluginsWithoutPermissions.containsKey(key),
        enabledHere = device.isPluginEnabled(key),
        needsPermission = device.waitsForPermission(key),
    )

    fun blocker(loaded: Boolean, enabledHere: Boolean, needsPermission: Boolean): Blocker? = when {
        loaded -> null
        !enabledHere -> Blocker.PHONE_OFF
        needsPermission -> Blocker.PERMISSION
        else -> Blocker.DESK_OFF
    }

    /** How many of the computer's notifications are in this phone's shade now (0 when it does not mirror them). */
    fun deskNotificationCount(context: Context, device: Device): Int {
        val key = Plugin.getPluginKey(org.desklink.mobile.plugins.receivenotifications.ReceiveNotificationsPlugin::class.java)
        if (!device.isPluginEnabled(key)) return 0
        val prefix = device.deviceId + "/"
        val manager = context.getSystemService(android.app.NotificationManager::class.java) ?: return 0
        return runCatching { manager.activeNotifications.count { it.tag?.startsWith(prefix) == true } }.getOrDefault(0)
    }

    /** The time of the last position report; 0 when there is none (a value built from the clock would tick Home every second). */
    internal fun positionStamp(lastPositionTime: Long?): Long = lastPositionTime ?: 0L

    /**
     * The desk's current player ([MprisPlugin.currentPlayerName]); null (no card) only when the
     * desk has no player at all.
     */
    private fun media(context: Context, device: Device): HomeMedia? {
        val plugin = device.getPlugin(MprisPlugin::class.java) ?: return null
        @Suppress("UNUSED_VARIABLE") val changed = plugin.revision // recompose on every push
        val name = plugin.currentPlayerName() ?: return null
        val player = plugin.getPlayerStatus(name)
        val now = android.os.SystemClock.elapsedRealtime()
        // Without the feature link the desk's report may be out of date: shown as it was, still,
        // with the controls off ("Waiting for <desk>…") until the next snapshot replaces it.
        val stale = !device.hasActiveWebRtcFeatureTransport
        val reported = player?.isPlaying == true && !stale
        // The desk's inline cover first, then an http(s) one; otherwise the card draws a gradient.
        // A title that is only the player's name means no track: the desk's art is then the app's logo, not a cover.
        val hasTrack = !player?.title.isNullOrBlank() && player?.title != name
        val art = if (hasTrack) player?.art() else null
        return HomeMedia(
            player = name,
            players = plugin.playerList,
            title = player?.title?.takeIf(String::isNotBlank) ?: name,
            artist = player?.artist.orEmpty(),
            playing = MprisControlState.shownPlaying(reported, plugin.pendingPlaying, plugin.pendingSince, now),
            pending = MprisControlState.isPending(reported, plugin.pendingPlaying, plugin.pendingSince, now),
            canPlayPause = !stale && (player == null || player.isPlayAllowed || player.isPauseAllowed),
            canNext = !stale && (player?.isGoNextAllowed ?: true),
            canPrevious = !stale && (player?.isGoPreviousAllowed ?: true),
            canSeek = !stale && player != null && player.seekAllowed && player.length > 0,
            lengthMs = player?.length ?: -1,
            positionMs = player?.lastPosition ?: 0,
            // MprisPlayer stamps positions with the wall clock. Unknown is 0, never "now": a state built every second must not differ
            // from the last one, or the whole of Home recomposes (and the seek bar restarts) once a second.
            positionAt = positionStamp(player?.lastPositionTime),
            reportedPlaying = reported,
            volume = player?.volume?.takeIf { it in 0..100 },
            art = art?.image,
            vibrant = art?.vibrant,
            artKey = player?.artId ?: player?.albumArtUrl?.takeIf { art != null } ?: "title:" + (player?.title ?: name),
            desk = device.name,
            subtitleFallback = context.getString(R.string.home_media_on, device.name),
            stale = stale,
            waiting = context.getString(R.string.settings_waiting_for, device.name),
        )
    }
}
