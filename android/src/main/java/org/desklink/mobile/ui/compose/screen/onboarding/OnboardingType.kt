/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.onboarding

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.tokens

// The first-run screens' three faces, in one place: swap here when the shared typography tokens carry them.
val SerifFamily = FontFamily(Font(R.font.instrument_serif_regular), Font(R.font.instrument_serif_italic, style = FontStyle.Italic))
val GeistFamily = FontFamily(Font(R.font.geist_regular), Font(R.font.geist_medium, FontWeight.Medium), Font(R.font.geist_semibold, FontWeight.SemiBold))
val GeistMonoFamily = FontFamily(Font(R.font.geist_mono_regular), Font(R.font.geist_mono_medium, FontWeight.Medium))

/** The serif headline of a screen: [plain] then [accent] in italic and the accent colour ("Pair your" + "computer."). Large text scales, but stops at 1.3x so two lines stay two. */
@Composable
fun SerifHeadline(plain: String, accent: String, modifier: Modifier = Modifier, size: TextUnit = 48.sp, align: TextAlign = TextAlign.Start) {
    val t = tokens
    org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) {
        Text(
            buildAnnotatedString {
                append(plain)
                withStyle(SpanStyle(fontStyle = FontStyle.Italic, color = t.accentText)) { append(accent) }
            },
            modifier = modifier.androidx_heading(),
            color = t.text,
            textAlign = align,
            style = TextStyle(fontFamily = SerifFamily, fontSize = size, lineHeight = size * 1.04f, letterSpacing = (-0.025f * size.value).sp),
        )
    }
}

private fun Modifier.androidx_heading(): Modifier = this.then(Modifier.semantics { heading() })

/** A small mono label above a headline ("STEP 1 OF 2"). */
@Composable
fun Eyebrow(text: String, modifier: Modifier = Modifier, color: androidx.compose.ui.graphics.Color = tokens.textDim) {
    Text(text.uppercase(), modifier, color = color, style = TextStyle(fontFamily = GeistMonoFamily, fontSize = 11.sp, lineHeight = 16.sp, letterSpacing = 1.4.sp))
}
