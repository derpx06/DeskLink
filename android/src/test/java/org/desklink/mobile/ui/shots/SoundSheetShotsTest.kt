/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.desklink.mobile.plugins.audio.PhoneAudio
import org.desklink.mobile.ui.compose.screen.sound.SoundSheetContent
import org.desklink.mobile.ui.compose.tokens
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Home's Sound sheet: nothing on, the computer's sound here with its volume, this phone heard there. */
abstract class SoundSheetShots : ShotTest() {
    @Before fun aPhone() = shadowOf(RuntimeEnvironment.getApplication().packageManager).setSystemFeature(android.content.pm.PackageManager.FEATURE_TELEPHONY, true)
    @After fun quiet() { PhoneAudio.hearingFrom = null; PhoneAudio.sendingTo = null; PhoneAudio.sendingSource = null }

    private fun sheet(name: String, desk: String = "arch-desk") = shoot("sound-$name") {
        Box(Modifier.fillMaxSize().background(tokens.surface2).padding(top = 24.dp)) { SoundSheetContent("desk", desk, ready = true, desk = true) }
    }

    @Test fun off() = sheet("off")
    @Test fun hearing() { PhoneAudio.hearingFrom = "desk"; sheet("hearing") }
    @Test fun heardThere() { PhoneAudio.sendingTo = "desk"; PhoneAudio.sendingSource = "system"; sheet("sending") }
    @Test fun longName() = sheet("long", "Manas's very long named workstation computer")
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class SoundSheet412Shots : SoundSheetShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1200dp-xhdpi")
class SoundSheet360Font13Shots : SoundSheetShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}
