/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.slot
import io.mockk.verify
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class LocalPermissionsTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val id = "cccccccc-1111-2222-3333-444444444444"

    private val none = LocalFacts(
        screen = Grant.ASK, accessibility = false, keyguardLocked = false, glide = false, clipboard = false, notifications = false,
        files = false, photos = false, contacts = false, calls = false, media = false, dndAccess = false,
        notificationListener = false, contactsPermission = false, callsPermission = false,
    )

    private val everything = none.copy(
        accessibility = true, glide = true, clipboard = true, notifications = true, files = true, photos = true, contacts = true,
        calls = true, media = true, dndAccess = true, notificationListener = true, contactsPermission = true, callsPermission = true,
    )

    @After
    fun tearDown() {
        DeskLinkApplication.getInstance().devices.remove(id)
        PeerPermissions.clear()
    }

    // ---- the mapping from this device's real state ----

    @Test
    fun withEverythingOnAndAllowedThePeerSeesEverythingThisDeviceHosts() {
        val r = LocalPermissions.build(everything)
        listOf(Neutral.CONTROL, Neutral.GLIDE, Neutral.CLIPBOARD, Neutral.NOTIFICATIONS, Neutral.FILES, Neutral.PHOTOS, Neutral.CONTACTS, Neutral.CALLS, Neutral.MEDIA, Neutral.DND)
            .forEach { assertEquals(it, Grant.ON, r.grantOf(it)) }
        assertEquals(Grant.ASK, r.grantOf(Neutral.SCREEN))
        assertTrue("nothing is blocked but what this kind of device does not host", r.blocked.keys == setOf(Neutral.TERMINALS, Neutral.UNLOCK, Neutral.KEEP_AWAKE))
        r.blocked.values.forEach { assertEquals(Neutral.NOT_SUPPORTED, it) }
    }

    @Test
    fun everyKeyIsInTheReportAndSwitchesThatAreOffReadOffWithoutAReason() {
        val r = LocalPermissions.build(none)
        assertEquals(Neutral.KEYS.toSet(), r.grants.keys)
        listOf(Neutral.GLIDE, Neutral.CLIPBOARD, Neutral.NOTIFICATIONS, Neutral.FILES, Neutral.PHOTOS, Neutral.CONTACTS, Neutral.CALLS, Neutral.MEDIA, Neutral.DND)
            .forEach {
                assertEquals(it, Grant.OFF, r.grantOf(it))
                assertNull("$it: off is plain off (the peer may ask)", r.blockedReason(it))
            }
        assertEquals(Grant.OFF, r.grantOf(Neutral.CONTROL))
        assertEquals(Neutral.ACCESSIBILITY_OFF, r.blockedReason(Neutral.CONTROL))
    }

    @Test
    fun aSwitchThatIsOnWithoutWhatAndroidMustGrantIsBlockedWithTheReason() {
        val r = LocalPermissions.build(everything.copy(accessibility = false, notificationListener = false, contactsPermission = false, callsPermission = false))
        assertEquals(Neutral.ACCESSIBILITY_OFF, r.blockedReason(Neutral.CONTROL))
        assertEquals(Neutral.ACCESSIBILITY_OFF, r.blockedReason(Neutral.GLIDE))
        assertEquals(Neutral.OS_PERMISSION_MISSING, r.blockedReason(Neutral.NOTIFICATIONS))
        assertEquals(Neutral.OS_PERMISSION_MISSING, r.blockedReason(Neutral.MEDIA))
        assertEquals(Neutral.OS_PERMISSION_MISSING, r.blockedReason(Neutral.CONTACTS))
        assertEquals(Neutral.OS_PERMISSION_MISSING, r.blockedReason(Neutral.CALLS))
        // Blocked reads off, yet the person's own switch is kept in the grants.
        assertEquals(Grant.OFF, r.grantOf(Neutral.NOTIFICATIONS))
        assertEquals(Grant.ON, r.grants.getValue(Neutral.NOTIFICATIONS))
        assertNull("files need no OS permission", r.blockedReason(Neutral.FILES))
        assertNull(r.blockedReason(Neutral.CLIPBOARD))
    }

    @Test
    fun doNotDisturbIsGrantedByTheSystemAccessAlone() {
        assertEquals(Grant.ON, LocalPermissions.build(none.copy(dndAccess = true)).grantOf(Neutral.DND))
        assertEquals(Grant.OFF, LocalPermissions.build(none).grantOf(Neutral.DND))
    }

    @Test
    fun theKeyguardBlocksControlAndGlideOnlyWhileAccessibilityWouldOtherwiseWork() {
        val locked = LocalPermissions.build(everything.copy(keyguardLocked = true))
        assertEquals(Neutral.LOCKED, locked.blockedReason(Neutral.CONTROL))
        assertEquals(Neutral.LOCKED, locked.blockedReason(Neutral.GLIDE))
        assertEquals(Grant.OFF, locked.grantOf(Neutral.CONTROL))
        // A glide that is switched off is not "locked": asking comes first.
        assertNull(LocalPermissions.build(everything.copy(keyguardLocked = true, glide = false)).blockedReason(Neutral.GLIDE))
        // Accessibility off is the reason that matters more.
        assertEquals(Neutral.ACCESSIBILITY_OFF, LocalPermissions.build(everything.copy(keyguardLocked = true, accessibility = false)).blockedReason(Neutral.CONTROL))
    }

    @Test
    fun theReportChangesWhenAnythingItSaysChanges() {
        val base = LocalPermissions.build(everything).rev
        assertEquals("same facts, same rev", base, LocalPermissions.build(everything).rev)
        assertTrue(base != LocalPermissions.build(everything.copy(files = false)).rev)
        assertTrue(base != LocalPermissions.build(everything.copy(keyguardLocked = true)).rev)
        assertTrue(base != LocalPermissions.build(everything.copy(screen = Grant.ON)).rev)
    }

    @Test
    fun theScreenGrantDefaultsToAskPerPeerAndIsRemembered() {
        assertEquals(Grant.ASK, LocalPermissions.screenGrant(app, id))
        LocalPermissions.setScreenGrant(app, id, Grant.ON)
        assertEquals(Grant.ON, LocalPermissions.screenGrant(app, id))
        assertEquals("another peer is untouched", Grant.ASK, LocalPermissions.screenGrant(app, "dddddddd-1111-2222-3333-444444444444"))
        org.desklink.mobile.helpers.PeerState.forget(app, id)
        assertEquals("forgotten with the peer", Grant.ASK, LocalPermissions.screenGrant(app, id))
    }

    // ---- the plugin ----

    private fun device(ready: Boolean = true): Device = mockk<Device>(relaxed = true).also {
        every { it.deviceId } returns id
        every { it.name } returns "Studio"
        every { it.isPluginEnabled(any()) } returns false
        every { it.hasActiveWebRtcFeatureTransport } returns ready
    }

    private fun plugin(device: Device) = PermissionsPlugin().also { it.setContext(app, device) }

    @Test
    fun featureReadySendsTheWholeReportThroughTheDeltaCheck() {
        val device = device()
        val packets = slot<List<NetworkPacket>>()
        val rev = slot<String>()
        every { device.sendSnapshot("permissions", capture(rev), capture(packets), any()) } returns true
        plugin(device).onFeatureReady()
        assertEquals(1, packets.captured.size)
        assertEquals(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, packets.captured.single().type)
        assertEquals(rev.captured, packets.captured.single().getString("rev"))
        assertTrue(PermissionReport.parse(packets.captured.single())!!.grants.keys.containsAll(Neutral.KEYS))
    }

    @Test
    fun aChangeSendsAReportOnlyWhenItsContentDiffersAndNeverBeforeTheLinkIsReady() {
        val device = device()
        val sent = mutableListOf<NetworkPacket>()
        every { device.sendPacket(any(), any()) } answers { sent += firstArg<NetworkPacket>() }
        val p = plugin(device)
        p.sendReport()
        assertEquals(1, sent.size)
        p.sendReport()
        assertEquals("nothing changed: nothing sent", 1, sent.size)
        every { device.isPluginEnabled(any()) } returns true
        p.sendReport()
        assertEquals("a per-peer switch changed", 2, sent.size)
        assertTrue(PermissionReport.parse(sent.last())!!.rev != PermissionReport.parse(sent.first())!!.rev)

        val down = device(ready = false)
        val none = mutableListOf<NetworkPacket>()
        every { down.sendPacket(any(), any()) } answers { none += firstArg<NetworkPacket>() }
        plugin(down).sendReport()
        assertTrue("queued reports would only go stale", none.isEmpty())
    }

    @Test
    fun aFeatureReadyAfterAChangeResendsEvenWhenTheRevIsTheSame() {
        val device = device()
        every { device.sendSnapshot(any(), any(), any(), any()) } returns true
        val sent = mutableListOf<NetworkPacket>()
        every { device.sendPacket(any(), any()) } answers { sent += firstArg<NetworkPacket>() }
        val p = plugin(device)
        p.onFeatureReady()
        p.sendReport()
        assertTrue("onFeatureReady already told this rev", sent.isEmpty())
        p.onFeatureReady()
        verify(exactly = 2) { device.sendSnapshot("permissions", any(), any(), any()) }
    }

    @Test
    fun aPeersReportIsOnlyStoredNeverActedOn() {
        val device = device()
        val p = plugin(device)
        val report = PermissionReport.of(mapOf(Neutral.CONTROL to Grant.ON, Neutral.FILES to Grant.ASK))
        assertTrue(p.onPacketReceived(report.toPacket()))
        assertEquals(report, PeerPermissions.get(id))
        verify(exactly = 0) { device.setPluginEnabled(any(), any()) }
        verify(exactly = 0) { device.sendPacket(any(), any()) }
    }

    @Test
    fun aMalformedOrForeignPacketIsNotHandledAndStoresNothing() {
        val p = plugin(device())
        assertFalse(p.onPacketReceived(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS)))
        assertFalse(p.onPacketReceived(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PING)))
        assertNull(PeerPermissions.get(id))
    }

    @Test
    fun thePluginSupportsAndSendsTheTypeSoItIsAdvertised() {
        val p = plugin(device())
        assertEquals(listOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST), p.supportedPacketTypes.toList())
        assertEquals(listOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST), p.outgoingPacketTypes.toList())
    }

    @Test
    fun theReporterTellsAPairedPeersPluginWhenSomethingChanges() {
        val device = device()
        every { device.isPaired } returns true
        val p = plugin(device)
        every { device.getPlugin(PermissionsPlugin::class.java) } returns p
        val sent = mutableListOf<NetworkPacket>()
        every { device.sendPacket(any(), any()) } answers { sent += firstArg<NetworkPacket>() }
        DeskLinkApplication.getInstance().devices[id] = device
        PermissionsReporter.reportAll()
        // Off the calling thread: wait for it.
        org.robolectric.shadows.ShadowLooper.idleMainLooper()
        val deadline = System.currentTimeMillis() + 5_000
        while (sent.isEmpty() && System.currentTimeMillis() < deadline) Thread.sleep(20)
        assertEquals(1, sent.size)
    }

    @Test
    fun aReportThatWasNotSentGoesAgainAtTheNextLook() {
        val device = device()
        var tries = 0
        every { device.sendPacket(any(), any()) } answers {
            if (++tries == 1) secondArg<Device.SendPacketStatusCallback>().onFailure(IllegalStateException("no link"))
        }
        val p = plugin(device)
        p.sendReport()
        p.sendReport()
        assertEquals("the desk never heard the first", 2, tries)
        p.sendReport()
        assertEquals("it heard the second", 2, tries)
    }

    /** Two changes at once: the report read first must not be sent last. */
    @Test
    fun theLastReportSentIsTheLastOneRead() {
        val device = device()
        val sentBy = java.util.Collections.synchronizedList(mutableListOf<Thread>())
        every { device.sendPacket(any(), any()) } answers { sentBy += Thread.currentThread() }
        val p = plugin(device)
        val reading = java.util.concurrent.CountDownLatch(1)
        val slow = Thread { p.sendReport() }
        every { device.isPluginEnabled(any()) } answers {
            if (Thread.currentThread() !== slow) return@answers true
            if (reading.count > 0) {
                reading.countDown()
                Thread.sleep(500)
            }
            false
        }
        slow.start()
        assertTrue(reading.await(5, java.util.concurrent.TimeUnit.SECONDS))
        p.sendReport()
        slow.join(5_000)
        assertEquals(listOf(slow, Thread.currentThread()), sentBy.toList())
    }
}
