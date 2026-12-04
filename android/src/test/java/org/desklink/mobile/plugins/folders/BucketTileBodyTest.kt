/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.folders

import android.graphics.Bitmap
import org.desklink.mobile.ui.compose.screen.transfers.FilePreview
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Which body a Bucket tile shows: the shimmer only while a wanted load is running, never for a file with nothing to load. */
@RunWith(RobolectricTestRunner::class) @Config(sdk = [34])
class BucketTileBodyTest {
    private val bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)

    @Test fun aFolderIsAFolder() = assertEquals(TileBody.FOLDER, tileBody(true, false, null))
    @Test fun noUriNeverShimmers() = assertEquals(TileBody.KIND, tileBody(false, false, null))
    @Test fun aWantedLoadShimmersUntilItAnswers() {
        assertEquals(TileBody.SHIMMER, tileBody(false, true, null))
        assertEquals(TileBody.SHIMMER, tileBody(false, true, FilePreview()))
    }
    @Test fun aBitmapIsShown() = assertEquals(TileBody.PICTURE, tileBody(false, true, FilePreview(loading = false, bitmap = bitmap)))
    @Test fun failedRefusedAndMissingFallToTheKindTile() {
        assertEquals(TileBody.KIND, tileBody(false, true, FilePreview(loading = false)))
        assertEquals(TileBody.KIND, tileBody(false, true, FilePreview(loading = false, notAllowed = true)))
        assertEquals(TileBody.KIND, tileBody(false, true, FilePreview(loading = false, missing = true)))
    }
}
