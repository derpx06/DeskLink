/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.backends.lan

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A12: the UDP listener could be set up twice (its own recovery racing a network change), leaking a socket bound to the
 * discovery port that nobody read or closed; and it was bound again after the provider stopped.
 */
@RunWith(AndroidJUnit4::class)
class UdpListenerOnceTest {
    @Test
    fun aSecondSetupKeepsTheOneSocketAndNoneIsBoundOnceStopped() {
        val provider = LanLinkProvider(ApplicationProvider.getApplicationContext<Application>())
        val socket = LanLinkProvider::class.java.getDeclaredField("udpServer").apply { isAccessible = true }
        val setup = LanLinkProvider::class.java.getDeclaredMethod("setupUdpListener").apply { isAccessible = true }
        provider.onStart()
        try {
            val first = socket.get(provider)
            setup.invoke(provider)
            assertSame("bound once", first, socket.get(provider))
        } finally {
            provider.onStop()
        }
        setup.invoke(provider)
        assertNull("nothing is bound after onStop", socket.get(provider))
    }
}
