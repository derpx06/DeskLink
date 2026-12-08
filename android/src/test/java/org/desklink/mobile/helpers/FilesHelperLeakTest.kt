/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.app.Application
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.io.ByteArrayInputStream

@RunWith(RobolectricTestRunner::class)
class FilesHelperLeakTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun aStreamOpenedForAPacketThatFailsIsClosed() {
        val uri = Uri.parse("content://org.desklink.test.leak/one")
        var closed = false
        shadowOf(app.contentResolver).registerInputStream(uri, object : ByteArrayInputStream(ByteArray(4)) {
            override fun close() { closed = true; super.close() }
        })
        // A null type throws after the stream is open.
        assertNull(FilesHelper.uriToNetworkPacket(app, uri, null))
        assertTrue("the opened stream leaked", closed)
    }
}
