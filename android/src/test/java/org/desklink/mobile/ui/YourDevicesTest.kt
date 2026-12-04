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
        val (_, _, deskNotHere) = YourDevices.summarise(PeerKind.DESKTOP, Negotiation.OK, null)
        assertTrue(deskNotHere.containsAll(listOf(Neutral.GLIDE, Neutral.DND, Neutral.CALLS, Neutral.CONTACTS)))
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
}
