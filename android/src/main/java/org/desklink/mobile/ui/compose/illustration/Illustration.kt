/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.illustration

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.tokens

/** The five spot illustrations (docs/ASSETS.md): each is a flat fill layer and a 2 dp line layer, tinted from the theme. */
enum class Illustration(@DrawableRes internal val fill: Int, @DrawableRes internal val line: Int) {
    Welcome(R.drawable.illus_welcome_fill, R.drawable.illus_welcome_line),
    Pair(R.drawable.illus_pair_fill, R.drawable.illus_pair_line),
    Files(R.drawable.illus_files_fill, R.drawable.illus_files_line),
    Permission(R.drawable.illus_permission_fill, R.drawable.illus_permission_line),
    Success(R.drawable.illus_success_fill, R.drawable.illus_success_line),
}

/** Decorative: no content description. Give it a width; it keeps the 4:3 ratio. */
@Composable
fun SpotIllustration(which: Illustration, modifier: Modifier = Modifier) {
    Box(modifier.aspectRatio(4f / 3f)) {
        Icon(painterResource(which.fill), null, Modifier.matchParentSize(), tint = tokens.accentContainer)
        Icon(painterResource(which.line), null, Modifier.matchParentSize(), tint = tokens.textDim)
    }
}
