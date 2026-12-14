/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.update

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import org.desklink.mobile.ui.compose.updateBannerBrush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.tokens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.sp
import org.desklink.mobile.ui.compose.SerifFamily
import org.desklink.mobile.ui.compose.isHighContrast

/**
 * The sheet's picture: the app's accent gradient (coral for a required update) with the new version large on the left and a
 * computer and phone on the right, the arrow badge on the phone. Flat in high contrast. Decorative: the title says it all.
 */
@Composable
internal fun UpdateIllustrationCard(version: String, modifier: Modifier = Modifier, warning: Boolean = false) {
    val t = tokens
    val base = if (warning) t.coralText else t.accent
    // Deep enough for white on it in light and dark; high contrast stays a plain surface.
    val top = if (t.isHighContrast) t.surface2 else lerp(base, Color.Black, if (warning) 0.45f else 0.12f)
    val bottom = if (t.isHighContrast) t.surface2 else lerp(base, Color.Black, if (warning) 0.68f else 0.52f)
    val ink = if (t.isHighContrast) t.text else Color.White
    Box(
        modifier.fillMaxWidth().height(148.dp).clip(RoundedCornerShape(28.dp))
            .background(updateBannerBrush(top, bottom)).clearAndSetSemantics { },
    ) {
        Canvas(Modifier.matchParentSize()) {
            val u = size.height / 148f
            val right = size.width - 26f * u
            fun at(x: Float, y: Float) = Offset(right - x * u, y * u)
            fun box(x: Float, y: Float, w: Float, h: Float, r: Float, color: Color, line: Float? = null) =
                drawRoundRect(color, at(x, y), Size(w * u, h * u), CornerRadius(r * u), style = line?.let { Stroke(it * u) } ?: Fill)
            for (i in 1..3) drawCircle(ink.copy(alpha = 0.09f / i + 0.02f), radius = (34f + 34f * i) * u, center = at(48f, 74f), style = Stroke(u))
            // The computer behind, the phone in front of its right side.
            box(136f, 36f, 104f, 68f, 9f, ink.copy(alpha = 0.14f))
            box(136f, 36f, 104f, 68f, 9f, ink.copy(alpha = 0.75f), line = 2f)
            box(150f, 108f, 132f, 6f, 3f, ink.copy(alpha = 0.75f))
            box(52f, 46f, 44f, 80f, 11f, bottom)
            box(52f, 46f, 44f, 80f, 11f, ink, line = 2.5f)
            box(37f, 52f, 14f, 3f, 1.5f, ink.copy(alpha = 0.6f))
            // The badge: a filled disc with the arrow cut in the ground's colour.
            val c = at(10f, 46f)
            drawCircle(ink, radius = 19f * u, center = c)
            val arrow = Path().apply {
                moveTo(c.x, c.y + 8f * u); lineTo(c.x, c.y - 8f * u)
                moveTo(c.x - 7f * u, c.y - 1f * u); lineTo(c.x, c.y - 8f * u); lineTo(c.x + 7f * u, c.y - 1f * u)
            }
            drawPath(arrow, bottom, style = Stroke(3.5f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        Text(
            version, style = TextStyle(fontFamily = SerifFamily, fontSize = 52.sp, lineHeight = 56.sp), color = ink, maxLines = 1,
            modifier = Modifier.align(Alignment.BottomStart).padding(start = 22.dp, bottom = 14.dp),
        )
    }
}
