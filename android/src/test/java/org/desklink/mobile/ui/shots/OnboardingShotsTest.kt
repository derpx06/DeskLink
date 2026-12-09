/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.onboarding.StayConnectedScreen
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The first run, in every window it meets: the welcome and "Stay connected" on a phone (portrait, landscape, font 1.5 and 2.0), a
 * tablet both ways and a floating window. `./gradlew testDebugUnitTest --tests "*OnboardingShots*"`; images land in
 * `~/.cache/android-ui/shots/` as `onb-<form>-<screen>-<theme>.png`.
 */
abstract class OnboardingShots : ShotTest() {
    private fun row(id: String, icon: Int, title: String, summary: String, granted: Boolean, unknown: Boolean = false) =
        PermissionRow(icon, title, summary, granted, unknown, id = id) { }

    private val stay = listOf(
        row("battery", R.drawable.sym_battery_full, "Unrestricted battery", "Stay reachable in the background", granted = false),
        row("oem", R.drawable.sym_restart_alt, "Keep DeskLink running", "HyperOS stops apps with the screen off. Allow Autostart and set Battery saver to No restrictions so arch-desk stays connected.", granted = false, unknown = true),
    )

    @Test fun welcome() = shoot("welcome") { OnboardingScreen(paired = false, onPair = {}, onSkip = {}) }
    @Test fun stayConnected() = shoot("stay") { StayConnectedScreen("arch-desk", stay, manufacturer = "Xiaomi", onDone = {}) }
    @Test fun stayConnectedDone() = shoot("stay-done") {
        StayConnectedScreen("arch-desk", stay.map { row(it.id, it.icon, it.title, it.summary, granted = true) }, manufacturer = "Google", onDone = {})
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class PhoneOnboardingShots : OnboardingShots() { override val form = "onb-phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h360dp-xhdpi")
class PhoneLandOnboardingShots : OnboardingShots() { override val form = "onb-phoneland" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class Font15OnboardingShots : OnboardingShots() { override val form = "onb-font15"; @Before fun f() = RuntimeEnvironment.setFontScale(1.5f) }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class Font20OnboardingShots : OnboardingShots() { override val form = "onb-font20"; @Before fun f() = RuntimeEnvironment.setFontScale(2.0f) }

/** The owner's tablet in landscape (3200 x 2136 at 2.5x). */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h854dp-mdpi")
class TabletLandOnboardingShots : OnboardingShots() { override val form = "onb-tabletland" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w854dp-h1280dp-mdpi")
class TabletPortOnboardingShots : OnboardingShots() { override val form = "onb-tabletport" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h854dp-mdpi")
class TabletFontOnboardingShots : OnboardingShots() { override val form = "onb-tabletfont15"; @Before fun f() = RuntimeEnvironment.setFontScale(1.5f) }

/** A floating (freeform) window on the tablet. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w520dp-h700dp-mdpi")
class FloatingOnboardingShots : OnboardingShots() { override val form = "onb-float" }
