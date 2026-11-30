/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.os.Build
import org.desklink.mobile.plugins.permissions.Grant
import org.desklink.mobile.plugins.permissions.LocalFacts
import org.desklink.mobile.plugins.permissions.LocalPermissions
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.ui.compose.screen.home.GlideSetup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The guided Accessibility card shows only for Glide wanted + service off + a computer; it is read from this device's own effective report. */
class GlideSetupTest {
    private val none = LocalFacts(
        screen = Grant.ASK, accessibility = false, keyguardLocked = false, glide = false, clipboard = false, notifications = false,
        files = false, photos = false, contacts = false, calls = false, media = false, dndAccess = false,
        notificationListener = false, contactsPermission = false, callsPermission = false,
    )

    private fun needed(f: LocalFacts, peer: PeerKind = PeerKind.DESKTOP) = GlideSetup.needed(LocalPermissions.build(f), peer)

    @Test fun glideWantedAndServiceOffShowsTheCard() = assertTrue(needed(none.copy(glide = true)))

    @Test fun glideNotWantedShowsNothing() = assertFalse(needed(none))

    @Test fun onceTheServiceRunsTheCardGoes() = assertFalse(needed(none.copy(glide = true, accessibility = true)))

    @Test fun aLockedKeyguardIsNotThisProblem() = assertFalse(needed(none.copy(glide = true, accessibility = true, keyguardLocked = true)))

    @Test fun aPhoneOrTabletPeerNeverAsksForIt() {
        assertFalse(needed(none.copy(glide = true), PeerKind.PHONE))
    }

    @Test fun theRestrictedSettingsStepIsOnlyFromAndroid13() {
        assertFalse(GlideSetup.restrictedStep(Build.VERSION_CODES.S_V2))
        assertTrue(GlideSetup.restrictedStep(Build.VERSION_CODES.TIRAMISU))
        assertEquals(true, GlideSetup.restrictedStep(34))
    }
}
