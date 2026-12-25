/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.desksettings

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.DeviceType
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.permissions.Grant
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerPermissions
import org.desklink.mobile.plugins.permissions.PermissionReport
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

/**
 * Any-to-any: a phone or tablet's `desklink.settings` report is read (its generic parts), asks go between phones through the same
 * machinery with either key vocabulary, and the answerer's person alone turns anything on.
 */
@RunWith(RobolectricTestRunner::class)
class PeerSettingsTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val peer = "99999999-aaaa-bbbb-cccc-111111111111"
    private val sent = mutableListOf<NetworkPacket>()
    private lateinit var device: Device
    private lateinit var plugin: DeskSettingsPlugin
    private var type = DeviceType.PHONE
    private var ready = true

    @Before
    fun setUp() {
        shadowOf(app).grantPermissions(android.Manifest.permission.POST_NOTIFICATIONS)
        device = mockk(relaxed = true)
        every { device.deviceId } returns peer
        every { device.name } returns "Pixel"
        every { device.isPaired } returns true
        every { device.deviceType } answers { type }
        every { device.hasActiveWebRtcFeatureTransport } answers { ready }
        every { device.sendPacket(any()) } answers { sent += firstArg<NetworkPacket>() }
        every { device.sendPacket(any(), any()) } answers { sent += firstArg<NetworkPacket>() }
        every { device.isPluginEnabled(any()) } returns false
        plugin = DeskSettingsPlugin().also { it.setContext(app, device) }
        every { device.getPlugin(any<Class<Plugin>>()) } returns null
        every { device.getPlugin(DeskSettingsPlugin::class.java) } returns plugin
        DeskLinkApplication.getInstance().devices[peer] = device
    }

    @After
    fun tearDown() {
        DeskLinkApplication.getInstance().devices.remove(peer)
        Asks.Feature.entries.forEach { Asks.forget(app, peer, it.key) }
        PeerPermissions.clear()
    }

    private fun phoneReport(features: Map<String, Boolean>, prompts: String? = "on", declined: List<String>? = null) =
        NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS).apply {
            this["features"] = JSONObject().also { f -> features.forEach { (k, v) -> f.put(k, v) } }
            if (prompts != null) this["prompts"] = prompts
            if (declined != null) this["declined"] = JSONArray(declined)
        }

    private fun deskReport(extra: Map<String, Boolean> = emptyMap()) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS).apply {
        mapOf("keepAwake" to true, "clipboard" to false, "notifications" to true, "relayConfigured" to false, "relay" to false, "commandAlerts" to true, "unlockNearby" to true)
            .plus(extra).forEach { (k, v) -> this[k] = v }
    }

    /** A computer that says it can never do it is not asked, by a press or by itself, whatever its report says. */
    @Test
    fun aComputerThatCannotIsNeverAsked() {
        type = DeviceType.DESKTOP
        plugin.onPacketReceived(deskReport().apply { this["features"] = JSONObject().put("unlockNearby", false).put("dndSync", false).put("terminalAccess", false) })
        listOf("unlockNearby", "dndSync").forEach { assertTrue(it, plugin.askable(it)) }
        every { device.cannot("unlock.none") } returns true
        every { device.cannot("dnd.none") } returns true
        sent.clear()
        listOf("unlockNearby", "dndSync").forEach { assertFalse(it, plugin.askable(it)); assertFalse(it, plugin.askDesk(it)) }
        assertTrue(sent.isEmpty())
        assertTrue("the rest is asked as before", plugin.askable("terminalAccess") && plugin.askDesk("terminalAccess"))
    }

    // ---- the root bug: a phone's report was thrown away ----

    @Test
    fun aReportWithoutTheDesksOwnKeysStillUpdatesTheGenericParts() {
        val state = DeskSettingsPlugin.parse(phoneReport(mapOf("contacts" to false, "glide" to true, "photos" to true, "terminalAccess" to false), prompts = "off"))!!
        assertFalse(state.fromDesk)
        assertEquals(mapOf("contacts" to false, "glide" to true, "photos" to true, "terminalAccess" to false), state.features)
        assertFalse("a notifications-off phone cannot show an ask", state.prompts)
        assertNull(state.sessionPasswordSet)
    }

    @Test
    fun aDesksReportIsUnchangedWholeOrNothing() {
        assertTrue(DeskSettingsPlugin.parse(deskReport())!!.fromDesk)
        val partial = deskReport().also { _ -> }
        val missingOne = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS).apply { this["keepAwake"] = true; this["clipboard"] = false }
        assertNull("some desk keys but not all is not trusted", DeskSettingsPlugin.parse(missingOne))
        assertNotNull(partial)
    }

    @Test
    fun aReportWithNothingInItIsIgnored() {
        assertNull(DeskSettingsPlugin.parse(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS)))
        assertNull(DeskSettingsPlugin.parse(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS).apply { this["unrelated"] = true }))
    }

    @Test
    fun aPhonesReportReachesSettingsAndTheNeutralView() {
        assertTrue(plugin.onPacketReceived(phoneReport(mapOf("contacts" to false, "glide" to true, "photos" to true, "control" to false))))
        assertNotNull("settings is no longer stuck null for a phone peer", plugin.settings)
        val view = PeerPermissions.get(peer)!!
        assertTrue(view.legacy)
        assertEquals(Grant.OFF, view.grantOf(Neutral.CONTACTS))
        assertEquals(Grant.ON, view.grantOf(Neutral.GLIDE))
        assertEquals(Grant.ON, view.grantOf(Neutral.PHOTOS))
        assertEquals(Grant.OFF, view.grantOf(Neutral.CONTROL))
        assertTrue("the report is only a report: nothing was turned on", true.also { verify(exactly = 0) { device.setPluginEnabled(any(), any()) } })
        // The desk-only reaction is not run for a phone.
        verify(exactly = 0) { device.getPlugin(org.desklink.mobile.plugins.battery.BatteryPlugin::class.java) }
    }

    @Test
    fun aPhonesDeclinedAnswerEndsOurAsk() {
        type = DeviceType.PHONE
        assertTrue(plugin.askDesk("contacts"))
        assertEquals(AskBook.State.WAITING, plugin.askState("contacts"))
        plugin.onPacketReceived(phoneReport(mapOf("contacts" to false), declined = listOf("contacts")))
        assertEquals(AskBook.State.DECLINED, plugin.askState("contacts"))
        plugin.onPacketReceived(phoneReport(mapOf("contacts" to true)))
        assertNull("on ends it", plugin.askState("contacts"))
    }

    @Test
    fun aDesksReportBecomesTheNeutralViewThroughTheLegacyTable() {
        plugin.onPacketReceived(
            deskReport(mapOf("keepAwakeAllowed" to false, "galleryAccepted" to true, "dndSync" to true)).also {
                it["features"] = JSONObject().put("terminalAccess", true).put("glide", false).put("control", true)
            },
        )
        val view = PeerPermissions.get(peer)!!
        assertEquals(Grant.ON, view.grantOf(Neutral.TERMINALS))
        assertEquals(Grant.OFF, view.grantOf(Neutral.GLIDE))
        assertEquals(Grant.ON, view.grantOf(Neutral.CONTROL))
        assertEquals(Grant.ON, view.grantOf(Neutral.UNLOCK))
        assertEquals(Grant.OFF, view.grantOf(Neutral.KEEP_AWAKE))
        assertEquals(Grant.ON, view.grantOf(Neutral.PHOTOS))
        assertEquals(Grant.ON, view.grantOf(Neutral.DND))
        assertEquals(Grant.OFF, view.grantOf(Neutral.CLIPBOARD))
        assertEquals(Grant.ON, view.grantOf(Neutral.NOTIFICATIONS))
        assertEquals("an older desk never gated these", Grant.ON, view.grantOf(Neutral.SCREEN))
        assertEquals(Grant.ON, view.grantOf(Neutral.FILES))
    }

    @Test
    fun aPeersOwnReportIsNotReplacedByTheOlderOne() {
        PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.CONTACTS to Grant.ON)))
        plugin.onPacketReceived(phoneReport(mapOf("contacts" to false)))
        assertEquals(Grant.ON, PeerPermissions.get(peer)!!.grantOf(Neutral.CONTACTS))
    }

    // ---- asks between phones ----

    @Test
    fun aPhoneIsAskedWithTheNeutralNameAndADeskWithTheLegacyOne() {
        fun wire(key: String): String {
            sent.clear()
            plugin.book.clear()
            assertTrue(key, plugin.askDesk(key))
            return JSONObject(sent.single().serialize()).getJSONObject("body").getJSONObject("set").keys().asSequence().single()
        }
        type = DeviceType.PHONE
        assertEquals("photos", wire("galleryAccepted"))
        assertEquals("photos", wire("photos"))
        assertEquals("dnd", wire("dndSync"))
        type = DeviceType.TABLET
        assertEquals("contacts", wire("contacts"))
        type = DeviceType.LAPTOP
        assertEquals("galleryAccepted", wire("photos"))
        assertEquals("terminalAccess", wire("terminals"))
        assertEquals("unlockNearby", wire("unlock"))
        assertEquals("keepAwakeAllowed", wire("keepAwake"))
        assertEquals("glide", wire("glide"))
        type = DeviceType.DESKTOP
        assertEquals("dndSync", wire("dnd"))
    }

    @Test
    fun nothingIsAskedThatIsNotAskable() {
        type = DeviceType.LAPTOP
        assertFalse(plugin.askDesk("keepAwake_nonsense"))
        assertFalse("a settable key is changed directly, never asked", plugin.askDesk("clipboard"))
        assertFalse(plugin.askDesk("commandAlerts"))
        assertTrue(sent.isEmpty())
        assertTrue(Asks.mayAsk("terminalAccess", DeviceType.DESKTOP) && Asks.mayAsk("contacts", DeviceType.PHONE))
        assertFalse("a phone hosts no terminals", Asks.mayAsk("terminals", DeviceType.PHONE))
        assertFalse("a desk has no contacts to share", Asks.mayAsk("contacts", DeviceType.LAPTOP))
        assertFalse(Asks.mayAsk("keepAwake", DeviceType.PHONE))
        type = DeviceType.PHONE
        assertFalse(plugin.askDesk("terminalAccess"))
        assertFalse(plugin.askDesk("keepAwakeAllowed"))
        assertTrue(sent.isEmpty())
    }

    @Test
    fun aPeerCanBeAskedForWhatItsOwnReportHasOffUnlessItsSystemBlocksIt() {
        assertFalse("never reported", plugin.askable("contacts"))
        PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.CONTACTS to Grant.OFF, Neutral.CALLS to Grant.ON, Neutral.MEDIA to Grant.OFF), mapOf(Neutral.MEDIA to Neutral.OS_PERMISSION_MISSING)))
        assertTrue(plugin.askable("contacts"))
        assertFalse("on already", plugin.askable("calls"))
        assertFalse("blocked by its system: asking cannot fix it", plugin.askable("media"))
        // Either vocabulary.
        PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.PHOTOS to Grant.OFF)))
        assertTrue(plugin.askable("galleryAccepted") && plugin.askable("photos"))
    }

    @Test
    fun aPhonesAskInAnyVocabularyIsAPromptNeverASwitch() {
        assertTrue(plugin.onPacketReceived(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS_REQUEST).apply {
            this["set"] = JSONObject().put("galleryAccepted", true).put("dndSync", true).put("terminalAccess", true).put("contacts", false)
        }))
        val asked = Asks.waiting().filter { it.deskId == peer }.map { it.feature }.toSet()
        assertEquals("the legacy names map to this device's features; terminals and a false value ask nothing", setOf(Asks.Feature.PHOTOS, Asks.Feature.DND), asked)
        verify(exactly = 0) { device.setPluginEnabled(any(), any()) }
        assertFalse(org.desklink.mobile.plugins.inputdevicesreceiver.Glide.allowed(app, peer))
        // The neutral names too.
        Asks.forget(app, peer, "photos")
        Asks.forget(app, peer, "dnd")
        plugin.onPacketReceived(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SETTINGS_REQUEST).apply { this["set"] = JSONObject().put("photos", true) })
        assertEquals(setOf(Asks.Feature.PHOTOS), Asks.waiting().filter { it.deskId == peer }.map { it.feature }.toSet())
    }

    @Test
    fun theAskedKeysTableIsStable() {
        assertEquals(listOf(Asks.Feature.PHOTOS, Asks.Feature.GLIDE), Asks.askedKeys(JSONObject().put("galleryAccepted", true).put("photos", true).put("glide", true)))
        assertEquals(emptyList<Asks.Feature>(), Asks.askedKeys(null))
        assertEquals("terminals", Asks.wireKey("terminalAccess", DeviceType.TABLET))
        assertEquals("terminalAccess", Asks.wireKey("terminals", DeviceType.LAPTOP))
        assertEquals("zzz", Asks.wireKey("zzz", DeviceType.PHONE))
    }

    @Test
    fun keepAwakeIsUsableFromEitherKindOfReport() {
        val legacyYes = DeskSettingsPlugin.parse(deskReport(mapOf("keepAwakeAllowed" to true)))
        assertTrue(DeskSettingsPlugin.keepAwakeUsable(legacyYes))
        assertFalse(DeskSettingsPlugin.keepAwakeUsable(null))
        assertTrue(DeskSettingsPlugin.keepAwakeUsable(null, PermissionReport.of(mapOf(Neutral.KEEP_AWAKE to Grant.ASK))))
        assertFalse(DeskSettingsPlugin.keepAwakeUsable(legacyYes, PermissionReport.of(mapOf(Neutral.KEEP_AWAKE to Grant.OFF))))
        assertFalse(DeskSettingsPlugin.keepAwakeUsable(legacyYes, PermissionReport.of(mapOf(Neutral.KEEP_AWAKE to Grant.ON), mapOf(Neutral.KEEP_AWAKE to Neutral.NOT_SUPPORTED))))
        assertTrue("an older report is read from the settings", DeskSettingsPlugin.keepAwakeUsable(legacyYes, PermissionReport.of(emptyMap(), legacy = true)))
    }
}
