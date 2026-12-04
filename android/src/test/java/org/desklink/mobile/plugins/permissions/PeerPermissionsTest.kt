/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.desklink.mobile.helpers.PeerState
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PeerPermissionsTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val a = "aaaaaaaa-1111-2222-3333-444444444444"
    private val b = "bbbbbbbb-1111-2222-3333-444444444444"

    @After
    fun tearDown() = PeerPermissions.clear()

    private fun report(vararg grants: Pair<String, Grant>) = PermissionReport.of(mapOf(*grants))

    @Test
    fun aReportIsKeptPerPeerAndReplacedByTheNext() {
        assertNull(PeerPermissions.get(a))
        PeerPermissions.put(a, report(Neutral.FILES to Grant.ON))
        PeerPermissions.put(b, report(Neutral.FILES to Grant.OFF))
        assertEquals(Grant.ON, PeerPermissions.get(a)!!.grantOf(Neutral.FILES))
        assertEquals(Grant.OFF, PeerPermissions.get(b)!!.grantOf(Neutral.FILES))
        PeerPermissions.put(a, report(Neutral.FILES to Grant.OFF))
        assertEquals(Grant.OFF, PeerPermissions.get(a)!!.grantOf(Neutral.FILES))
    }

    @Test
    fun theStoreIsObservable() = runBlocking {
        val before = PeerPermissions.all.value
        PeerPermissions.put(a, report(Neutral.SCREEN to Grant.ASK))
        val after = PeerPermissions.all.first { it.containsKey(a) }
        assertTrue(before !== after)
        assertEquals(Grant.ASK, after.getValue(a).grantOf(Neutral.SCREEN))
    }

    @Test
    fun aReportFromTheOlderSettingsPathNeverReplacesTheOwnOne() {
        PeerPermissions.putLegacy(a, report(Neutral.FILES to Grant.OFF))
        assertTrue(PeerPermissions.get(a)!!.legacy)
        PeerPermissions.put(a, report(Neutral.FILES to Grant.ON))
        assertFalse(PeerPermissions.get(a)!!.legacy)
        val own = PeerPermissions.get(a)
        PeerPermissions.putLegacy(a, report(Neutral.FILES to Grant.OFF))
        assertSame("the legacy one is ignored once the peer speaks for itself", own, PeerPermissions.get(a))
        // The legacy one does replace a legacy one.
        PeerPermissions.putLegacy(b, report(Neutral.FILES to Grant.OFF))
        PeerPermissions.putLegacy(b, report(Neutral.FILES to Grant.ON))
        assertEquals(Grant.ON, PeerPermissions.get(b)!!.grantOf(Neutral.FILES))
    }

    @Test
    fun unpairingForgetsThatPeerOnly() {
        PeerPermissions.put(a, report(Neutral.FILES to Grant.ON))
        PeerPermissions.put(b, report(Neutral.FILES to Grant.ON))
        PeerState.forget(app, a)
        assertNull(PeerPermissions.get(a))
        assertEquals(Grant.ON, PeerPermissions.get(b)!!.grantOf(Neutral.FILES))
    }
}
