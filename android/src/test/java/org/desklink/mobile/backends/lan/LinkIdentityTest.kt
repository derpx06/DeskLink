/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.backends.lan

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.helpers.security.SslHelper
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** After a first pairing over a link the phone dialed, neither side knew where to dial the other. */
@RunWith(AndroidJUnit4::class)
class LinkIdentityTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun aLinksIdentitySaysThePortReallyListenedOnAndNoneWhenNotListening() {
        RsaHelper.initialiseRsaKeys(app)
        DeviceHelper.initializeDeviceId(app)
        SslHelper.initialiseCertificate(app)
        val provider = LanLinkProvider(app)
        assertFalse("not listening yet", provider.linkIdentity().has("tcpPort"))
        provider.onStart()
        try {
            assertTrue(provider.isTcpListenerUp)
            assertEquals(provider.tcpPort, provider.linkIdentity().getInt("tcpPort"))
        } finally {
            provider.onStop()
        }
        assertFalse("stopped", provider.linkIdentity().has("tcpPort"))
    }

    /** No JVM seam (TLS sockets, the application's pairing callback): pinned by source. */
    @Test
    fun aCompletedPairingRemembersTheLinksAddress() {
        val main = "src/main/java/org/desklink/mobile/"
        val paired = File(main + "DeskLinkApplication.kt").readText()
            .substringAfter("override fun pairingSuccessful()").substringBefore("RelayLinkProvider")
        assertTrue(paired.contains("rememberPaired(device.deviceId)"))
        val remember = File(main + "backends/lan/LanLinkProvider.java").readText()
            .substringAfter("public void rememberPaired(").substringBefore("\n    }\n")
        assertTrue(remember.contains("LastLanAddress.INSTANCE.remember(context, deviceId, address, link.deskPort)"))
    }
}
