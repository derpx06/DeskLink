/*
 * SPDX-FileCopyrightText: 2024 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.helpers

import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.preference.PreferenceManager
import android.util.Log
import androidx.core.content.edit
import com.univocity.parsers.common.TextParsingException
import com.univocity.parsers.csv.CsvParser
import com.univocity.parsers.csv.CsvParserSettings
import org.desklink.mobile.DeviceInfo
import org.desklink.mobile.DeviceType
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.plugins.PluginFactory
import java.io.BufferedReader
import java.io.IOException
import java.io.InputStreamReader
import java.net.URL
import java.nio.charset.StandardCharsets
import java.util.UUID

object DeviceHelper {
    const val PROTOCOL_VERSION = DeskLinkProtocol.PROTOCOL_VERSION

    const val KEY_DEVICE_NAME_PREFERENCE = "device_name_preference"
    const val KEY_WEBRTC_ENABLED_PREFERENCE = "webrtc_enabled"
    const val KEY_WEBRTC_STUN_SERVERS_PREFERENCE = "webrtc_stun_servers"
    const val KEY_WEBRTC_TURN_SERVERS_PREFERENCE = "webrtc_turn_servers"
    private const val KEY_DEVICE_NAME_FETCHED_FROM_THE_INTERNET = "device_name_downloaded_preference"
    private const val KEY_DEVICE_ID_PREFERENCE = "device_id_preference"

    private var fetchingName = false

    private const val DEVICE_DATABASE = "https://storage.googleapis.com/play_public/supported_devices.csv"

    private val NAME_INVALID_CHARACTERS_REGEX = "[\"',;:.!?()\\[\\]<>]".toRegex()
    const val MAX_DEVICE_NAME_LENGTH = 32

    /**
     * A tablet is 600 dp or more on its short side (Android's own rule). The system resources' screenLayout bucket
     * alone read "normal" in this process on the Xiaomi Pad 7 (800 dp, xlarge), so it announced itself as a phone and
     * every other device wrote "Phone screen" for it (2026-11-25).
     */
    val isTablet: Boolean by lazy {
        val config = Resources.getSystem().configuration
        val metrics = Resources.getSystem().displayMetrics
        val processDp = minOf(metrics.widthPixels, metrics.heightPixels) / metrics.density
        // The process's metrics follow its window on some builds: a Xiaomi Pad that first started DeskLink in a HyperOS floating
        // window announced itself as a phone, so the desk paired it as one and never matched it with its earlier record
        // (2026-12-09). The panel itself, at its stable density, does not change with any window.
        isTabletBySize(maxOf(processDp, panelSmallestDp() ?: 0f), config.screenLayout and Configuration.SCREENLAYOUT_SIZE_MASK)
    }

    /** The built-in panel's short side in dp at the device's stable density, or null when it cannot be read. */
    private fun panelSmallestDp(): Float? = runCatching {
        val context = org.desklink.mobile.DeskLinkApplication.getInstance()
        val display = context.getSystemService(android.hardware.display.DisplayManager::class.java)
            ?.getDisplay(android.view.Display.DEFAULT_DISPLAY) ?: return null
        panelDp(display.mode.physicalWidth, display.mode.physicalHeight, android.util.DisplayMetrics.DENSITY_DEVICE_STABLE)
    }.getOrNull()

    /** A panel of [widthPx] x [heightPx] at [densityDpi]: its short side in dp. */
    internal fun panelDp(widthPx: Int, heightPx: Int, densityDpi: Int): Float? =
        if (widthPx <= 0 || heightPx <= 0 || densityDpi <= 0) null else minOf(widthPx, heightPx) * 160f / densityDpi

    internal fun isTabletBySize(smallestWidthDp: Float, screenLayoutSize: Int): Boolean =
        smallestWidthDp >= 600f || screenLayoutSize >= Configuration.SCREENLAYOUT_SIZE_LARGE

    val isTv: Boolean by lazy {
        val uiMode = Resources.getSystem().configuration.uiMode
        (uiMode and Configuration.UI_MODE_TYPE_MASK) == Configuration.UI_MODE_TYPE_TELEVISION
    }

    @JvmStatic
    val deviceType: DeviceType by lazy {
        if (isTv) {
            DeviceType.TV
        } else if (isTablet) {
            DeviceType.TABLET
        } else {
            DeviceType.PHONE
        }
    }

    @JvmStatic
    /**
     * The default preferences through the application context. An activity's own context keeps its own table of
     * preference paths, so its first lookup of a file checks the disk again - on the main thread, as a StrictMode
     * DiskRead. The application context has these cached from start-up. Same file, same id.
     */
    private fun prefs(context: Context) = PreferenceManager.getDefaultSharedPreferences(context.applicationContext ?: context)

    fun getDeviceName(context: Context): String {
        val preferences = prefs(context)
        if (!preferences.contains(KEY_DEVICE_NAME_PREFERENCE)
            && !preferences.getBoolean(KEY_DEVICE_NAME_FETCHED_FROM_THE_INTERNET, false)
            && !fetchingName
        ) {
            fetchingName = true
            backgroundFetchDeviceName(context)
            return Build.MODEL
        }
        return preferences.getString(KEY_DEVICE_NAME_PREFERENCE, Build.MODEL)!!
    }

    private fun backgroundFetchDeviceName(context: Context) {
        ThreadHelper.execute {
            try {
                val url = URL(DEVICE_DATABASE)
                val connection = url.openConnection()

                // If we get here we managed to download the file. Mark that as done so we don't try again even if we don't end up finding a name.
                val preferences = prefs(context)
                preferences.edit { putBoolean(KEY_DEVICE_NAME_FETCHED_FROM_THE_INTERNET, true) }

                BufferedReader(
                    InputStreamReader(connection.getInputStream(), StandardCharsets.UTF_16)
                ).use { reader ->
                    val settings = CsvParserSettings()
                    settings.isHeaderExtractionEnabled = true
                    val parser = CsvParser(settings)
                    var found = false
                    for (records in parser.iterate(reader)) {
                        if (records.size < 4) {
                            continue
                        }
                        val buildModel = records[3]
                        if (Build.MODEL.equals(buildModel, ignoreCase = true)) {
                            val deviceName = records[1]
                            Log.i("DeviceHelper", "Got device name: $deviceName")
                            // Update the shared preference. Places that display the name should be listening to this change and update it
                            setDeviceName(context, deviceName)
                            found = true
                            break
                        }
                    }
                    if (!found) {
                        Log.e("DeviceHelper", "Didn't find a device name for " + Build.MODEL)
                    }
                }
            } catch (e: IOException) {
                Log.w("DeviceHelper", "Could not read the device list (${e.javaClass.simpleName})")
            } catch (e: TextParsingException) {
                Log.w("DeviceHelper", "Could not read the device list (${e.javaClass.simpleName})")
            }
            fetchingName = false
        }
    }

    fun setDeviceName(context: Context, name: String) {
        val filteredName = filterInvalidCharactersFromDeviceNameAndLimitLength(name)
        val preferences = prefs(context)
        preferences.edit { putString(KEY_DEVICE_NAME_PREFERENCE, filteredName) }
    }

    fun initializeDeviceId(context: Context) {
        val preferences = prefs(context)
        val deviceId = preferences.getString(KEY_DEVICE_ID_PREFERENCE, "")!!
        if (DeviceInfo.isValidDeviceId(deviceId)) {
            return // We already have an ID
        }
        val deviceName = UUID.randomUUID().toString().replace("-", "")
        preferences.edit { putString(KEY_DEVICE_ID_PREFERENCE, deviceName) }
    }

    @JvmStatic
    fun getDeviceId(context: Context): String {
        val preferences = prefs(context)
        return preferences.getString(KEY_DEVICE_ID_PREFERENCE, null)!!
    }

    @JvmStatic
    fun getDeviceInfo(context: Context): DeviceInfo {
        val incoming = PluginFactory.incomingCapabilities.toMutableSet()
        val outgoing = PluginFactory.outgoingCapabilities.toMutableSet()
        // Signaling is not a plugin. WebRTC is the mandatory paired-feature
        // transport, so a historical disabled preference must never remove
        // signaling from the secure identity and leave a paired device in a
        // misleading bootstrap-only "Connected" state.
        incoming += DeskLinkProtocol.PACKET_TYPE_WEBRTC_SIGNAL_V1
        outgoing += DeskLinkProtocol.PACKET_TYPE_WEBRTC_SIGNAL_V1
        // The delta-resync `have` is handled by Device itself, not by a plugin: without these two entries the handover
        // never lists it, and the desk (which sends only what the phone confirmed) never sent its own.
        incoming += DeskLinkProtocol.PACKET_TYPE_SYNC_HAVE
        outgoing += DeskLinkProtocol.PACKET_TYPE_SYNC_HAVE
        // Bulk lanes (W18) are a marker, not a plugin: both lists, so the handover intersection can contain it.
        incoming += DeskLinkProtocol.PACKET_TYPE_FILELANE_V1
        outgoing += DeskLinkProtocol.PACKET_TYPE_FILELANE_V1
        // Notes meta v1 (a marker like the lane): Shelf/NoteMeta merge it and NotesPlugin sends it.
        incoming += DeskLinkProtocol.PACKET_TYPE_NOTES_META_V1
        outgoing += DeskLinkProtocol.PACKET_TYPE_NOTES_META_V1
        // Notes attachments v1 (notes-att-v1): the attneed/attack/attnone handlers and the `notes-att` transfer exist on this build.
        incoming += DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1
        outgoing += DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1
        return DeviceInfo(
            getDeviceId(context),
            SslHelper.certificate,
            getDeviceName(context),
            deviceType,
            PROTOCOL_VERSION,
            incoming,
            outgoing,
            caps = org.desklink.mobile.protocol.desklinkv9.Caps.local(incoming, outgoing)
        )
    }

    @JvmStatic
    fun filterInvalidCharactersFromDeviceNameAndLimitLength(input: String): String = filterInvalidCharactersFromDeviceName(input).trim().take(MAX_DEVICE_NAME_LENGTH)

    @JvmStatic
    fun filterInvalidCharactersFromDeviceName(input: String): String = input.replace(NAME_INVALID_CHARACTERS_REGEX, "")

}
