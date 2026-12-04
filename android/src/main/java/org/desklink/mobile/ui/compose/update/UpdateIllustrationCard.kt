/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.update

import android.provider.Settings
import androidx.compose.foundation.Canvas
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.tokens

/**
 * The sheet's picture (docs/UPDATES.md 6.3, 6.4), calm: a flat tonal container (amber-toned for a required update) with a phone
 * and an up arrow in it and one thin ring, drawn on a Canvas (360x120 units) from the app's tokens, so it follows light, dark and
 * high contrast. No gradient, glow or sparkles; no drawable, no raster. Decorative.
 */
@Composable
internal fun UpdateIllustrationCard(modifier: Modifier = Modifier, warning: Boolean = false) {
    val t = tokens
    val ground = if (warning) t.coralContainer else t.accentContainer
    val ink = if (warning) t.coralText else t.onAccentContainer
    val body = t.surface2
    Canvas(
        // At most 120 dp tall, however wide the sheet is (a tablet): the drawing keeps its proportions and is centred.
        modifier.fillMaxWidth().layout { m, c ->
            val h = minOf((c.maxWidth * 120f / 360f).toInt(), 120.dp.roundToPx())
            val p = m.measure(androidx.compose.ui.unit.Constraints.fixed(c.maxWidth, h))
            layout(p.width, p.height) { p.place(0, 0) }
        }.clip(RoundedCornerShape(28.dp)).clearAndSetSemantics { },
    ) {
        val s = minOf(size.width / 360f, size.height / 120f)
        val dx = (size.width - 360f * s) / 2f
        fun p(x: Float, y: Float) = Offset(dx + x * s, y * s)
        drawRect(ground)
        drawCircle(ink.copy(alpha = 0.16f), radius = 46f * s, center = p(180f, 60f), style = Stroke(1.5f * s))
        // The phone: body with an outline, screen, arrow.
        drawRoundRect(body, p(154f, 16f), Size(52f * s, 88f * s), CornerRadius(13f * s))
        drawRoundRect(ink, p(154f, 16f), Size(52f * s, 88f * s), CornerRadius(13f * s), style = Stroke(2f * s))
        arrow(s, dx, ink)
    }
}

private fun DrawScope.arrow(s: Float, dx: Float, color: Color) {
    val path = Path().apply {
        moveTo(dx + 180f * s, 78f * s); lineTo(dx + 180f * s, 46f * s)
        moveTo(dx + 169f * s, 57f * s); lineTo(dx + 180f * s, 46f * s); lineTo(dx + 191f * s, 57f * s)
    }
    drawPath(path, color, style = Stroke(5.5f * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
}
