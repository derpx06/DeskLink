/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import org.desklink.mobile.plugins.findmyphone.RingScreen
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.PermissionPrimer
import org.desklink.mobile.ui.compose.components.PrimerTable
import org.desklink.mobile.ui.compose.tokens
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@Composable
private fun OverPage(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(tokens.bg)) { CompositionLocalProvider(LocalInlineDialogs provides true) { content() } }
}

/** The permission primer for each kind of request, asking and blocked, and the ring screen (always dark), for review. */
abstract class PrimerRingShots : ShotTest() {
    private fun primer(id: String, blocked: Boolean = false) = shoot("primer-$id${if (blocked) "-blocked" else ""}") {
        OverPage { PermissionPrimer(PrimerTable.all.first { it.id == id }, blocked, {}, {}, {}) }
    }

    @Test fun camera() = primer("camera")
    @Test fun cameraBlocked() = primer("camera", blocked = true)
    @Test fun notifications() = primer("notifications")
    @Test fun microphone() = primer("microphone")
    @Test fun contacts() = primer("contacts")
    @Test fun calls() = primer("calls")
    @Test fun location() = primer("location")
    @Test fun files() = primer("files")
    @Test fun ring() = shoot("ring") { DeskLinkDarkTheme(compose.activity) { RingScreen("arch-desk", {}, {}, reduced = false) } }
    @Test fun ringStill() = shoot("ring-still") { DeskLinkDarkTheme(compose.activity) { RingScreen("arch-desk", {}, {}, reduced = true) } }
    @Test fun ringLongName() = shoot("ring-long") { DeskLinkDarkTheme(compose.activity) { RingScreen("Manas's very long named workstation computer", {}, {}, reduced = true) } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class PrimerRing360Shots : PrimerRingShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class PrimerRing412Shots : PrimerRingShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1200dp-xhdpi")
class PrimerRing360Font13Shots : PrimerRingShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class PrimerRing360Font20Shots : PrimerRingShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class PrimerRing412Font13Shots : PrimerRingShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class PrimerRing412Font20Shots : PrimerRingShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1100dp-xhdpi")
class PrimerRingTabletShots : PrimerRingShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class PrimerRingRtlShots : PrimerRingShots() {
    override val form = "rtl"
    override val rtl = true
}
