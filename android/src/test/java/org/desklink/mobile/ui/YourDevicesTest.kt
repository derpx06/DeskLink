package org.desklink.mobile.ui

import org.desklink.mobile.plugins.permissions.Negotiation
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.devices.YourDevice
import org.desklink.mobile.ui.compose.screen.devices.YourDevices
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class YourDevicesTest {
    private fun dev(id: String, introducible: Boolean) = YourDevice(id, id, PeerKind.PHONE, DeviceConnection.LOCAL, null, 0, 14, emptyList(), introducible)

    @Test
    fun aPhoneIsGreyedForWhatOnlyAComputerCanHostAndADesktopIsNot() {
        val (_, total, phoneNotHere) = YourDevices.summarise(PeerKind.PHONE, Negotiation.OK, null)
        assertEquals(Neutral.KEYS.size, total)
        assertTrue(phoneNotHere.containsAll(listOf(Neutral.KEEP_AWAKE, Neutral.UNLOCK, Neutral.TERMINALS)))
    }

    /** The computer uses these on this device: they work, so they are neither "Not available" nor missing from the count. */
    @Test
    fun whatAComputerUsesHereIsNotCalledUnavailable() {
        val (_, total, notHere) = YourDevices.summarise(PeerKind.DESKTOP, Negotiation.OK, null)
        val theirs = listOf(Neutral.GLIDE, Neutral.DND, Neutral.CALLS, Neutral.CONTACTS)
        assertTrue(notHere.none(theirs::contains))
        assertEquals(Neutral.KEYS.size - theirs.size, total)
        assertTrue("between two phones they really do not work", YourDevices.summarise(PeerKind.PHONE, Negotiation.OK, null).third.containsAll(theirs))
    }

    @Test
    fun nothingIsAvailableBeforeTheHandover() {
        assertEquals(0, YourDevices.summarise(PeerKind.DESKTOP, Negotiation.CONNECTING, null).first)
    }

    @Test
    fun onlyDevicesThatCanBeIntroducedArePairedUp() {
        val pairs = YourDevices.offers(listOf(dev("a", true), dev("b", true), dev("c", false), dev("d", true)))
        assertEquals(listOf("a-b", "a-d", "b-d"), pairs.map { it.a.id + "-" + it.b.id })
    }

    /** A tablet peer is drawn as a tablet (it was a phone glyph on the realme, and a laptop in the computers sheet). */
    @Test
    fun aTabletIsDrawnAsATablet() {
        val tablet = YourDevice("t", "Pad 7", PeerKind.PHONE, DeviceConnection.LOCAL, null, 0, 14, emptyList(), false, type = org.desklink.mobile.DeviceType.TABLET)
        assertEquals(org.desklink.mobile.R.drawable.ic_device_tablet_32dp, tablet.icon)
        assertEquals(org.desklink.mobile.R.drawable.ic_device_phone_32dp, dev("p", false).icon)
        assertEquals(org.desklink.mobile.R.string.device_kind_tablet, org.desklink.mobile.ui.compose.screen.home.HomeDerive.kindWord(org.desklink.mobile.DeviceType.TABLET))
        assertEquals(org.desklink.mobile.R.string.peer_word_tablet, org.desklink.mobile.ui.compose.screen.home.HomeDerive.peerWord(org.desklink.mobile.DeviceType.TABLET))
    }
}
