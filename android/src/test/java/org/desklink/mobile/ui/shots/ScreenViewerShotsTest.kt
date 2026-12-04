/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import org.desklink.mobile.plugins.mousepad.PeerViewerStatus
import org.desklink.mobile.webrtc.ScreenViewerState
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The viewer of a phone or tablet's screen, one image per state: `-Ddesklink.shots=<dir>`, `<form>-viewer-<state>-<theme>.png`. */
abstract class ScreenViewerShots : ShotTest() {
    private fun state(s: ScreenViewerState) = @Composable {
        Box(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
            PeerViewerStatus(s, "Pixel 8", onRetry = {}, onClose = {})
        }
    }

    @Test fun requesting() = shootDark("viewer-requesting", state(ScreenViewerState.Requesting))
    @Test fun waiting() = shootDark("viewer-waiting-for-approval", state(ScreenViewerState.WaitingForApproval))
    @Test fun declined() = shootDark("viewer-declined", state(ScreenViewerState.Declined))
    @Test fun timedOut() = shootDark("viewer-timed-out", state(ScreenViewerState.TimedOut))
    @Test fun stopped() = shootDark("viewer-stopped", state(ScreenViewerState.Stopped))

    private fun stoppedLockedContent() = @Composable {
        Box(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
            PeerViewerStatus(ScreenViewerState.Stopped, "Xiaomi Pad 7", onRetry = {}, onClose = {}, reason = "device_locked")
        }
    }

    @Test fun stoppedLocked() = shoot("viewer-stopped-locked", stoppedLockedContent())
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w800dp-h360dp-xxhdpi")
class LandscapeScreenViewerShots : ScreenViewerShots() { override val form = "landscape" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi")
class PhoneScreenViewerShots : ScreenViewerShots() { override val form = "phone" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w800dp-h1280dp-xxhdpi")
class TabletScreenViewerShots : ScreenViewerShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi")
class PhoneLargeFontScreenViewerShots : ScreenViewerShots() {
    override val form = "phone-font13"
    @org.junit.Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}
