/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import org.desklink.mobile.plugins.folders.PreviewError
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Bucket preview's error state (a PDF or picture that cannot be shown): `-Ddesklink.shots=<dir>`. */
abstract class BucketPreviewShots : ShotTest() {
    @Test fun error() = shootDark("bucket-preview-error") {
        Box(Modifier.fillMaxSize().background(Color.Black)) { PreviewError(onOpenWith = {}, onClose = {}) }
    }
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi")
class PhoneBucketPreviewShots : BucketPreviewShots() { override val form = "phone" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w800dp-h1280dp-xxhdpi")
class TabletBucketPreviewShots : BucketPreviewShots() { override val form = "tablet" }
