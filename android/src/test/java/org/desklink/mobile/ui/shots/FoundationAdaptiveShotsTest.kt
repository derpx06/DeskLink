/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.AllowRow
import org.desklink.mobile.ui.compose.components.DeskCard
import org.desklink.mobile.ui.compose.components.DeskScreenFrame
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.HeroCard
import org.desklink.mobile.ui.compose.components.TwoPane
import org.desklink.mobile.ui.compose.tokens
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The shared frame, TwoPane, AllowRow, rows and hero card at sw320 / sw600 / sw840 and in landscape. Touch targets are checked by the shot harness. */
abstract class FoundationAdaptiveShots : ShotTest() {
    @Test fun frame() = shoot("fnd-frame") {
        DeskScreenFrame(title = "Computers", onBack = {}) {
            TwoPane(
                list = {
                    Column(Modifier.padding(16.dp)) {
                        DeskCard {
                            GroupRow("manas-82xf", icon = R.drawable.sym_desktop_windows, subtitle = "Connected", chevron = true, onClick = {})
                            GroupRow("Notifications", icon = R.drawable.sym_info, subtitle = "Showing 3 here", checked = true, onClick = {})
                            AllowRow("Notification access", "Allow it so manas-82xf shows your notifications") {}
                        }
                    }
                },
                detail = {
                    Column(Modifier.fillMaxSize().padding(16.dp)) {
                        HeroCard {
                            Text("manas-82xf", color = tokens.text)
                            PrimaryButton("Send files", {})
                        }
                    }
                },
            )
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h640dp-xhdpi")
class Sw320FoundationShots : FoundationAdaptiveShots() { override val form = "sw320" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h960dp-mdpi")
class Sw600FoundationShots : FoundationAdaptiveShots() { override val form = "sw600" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1100dp-mdpi")
class Sw840FoundationShots : FoundationAdaptiveShots() { override val form = "sw840" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h360dp-land-xhdpi")
class LandFoundationShots : FoundationAdaptiveShots() { override val form = "land" }
