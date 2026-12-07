/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.backends.lan

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A9: two handshakes for one device finishing together both saw no link, both built a LanLink and skipped the link race;
 * the second replaced the first and the first one's registration then closed both. The wiring has no JVM seam (TLS
 * sockets, a LanLink reading them): pinned by source.
 */
class ConcurrentLinkTest {
    @Test
    fun theLinkOfOneDeviceIsAddedOrUpdatedOneHandshakeAtATime() {
        val lan = File("src/main/java/org/desklink/mobile/backends/lan/LanLinkProvider.java").readText()
        val entry = lan.substringAfter("private void addOrUpdateLink(SSLSocket socket, DeviceInfo deviceInfo, boolean weDialed)")
            .substringBefore("\n    }\n")
        assertTrue(
            "the lookup, the link race and the put run under one lock per device id",
            entry.contains("synchronized (linkLocks.computeIfAbsent(deviceInfo.id") && entry.contains("addOrUpdateLinkLocked("),
        )
        val locked = lan.substringAfter("private void addOrUpdateLinkLocked(").substringBefore("\n    }\n")
        assertTrue(locked.contains("visibleDevices.get(deviceInfo.id)") && locked.contains("linkRace.arrive("))
    }
}
