/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.tabs

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.progressSemantics
import androidx.compose.animation.core.animateFloat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.ui.compose.edgeFadeBrush
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.tokens

// Small pieces shared by the Files, Notes and Terminals tabs only (kept here so the shared design system is not touched).
// TabFonts is the one place to swap the families.
object TabFonts {
    /** Instrument Serif: regular and italic (one weight). */
    val serif: FontFamily = FontFamily(Font(R.font.instrument_serif_regular, FontWeight.Normal), Font(R.font.instrument_serif_italic, FontWeight.Normal, FontStyle.Italic))
    /** Geist Mono: regular and medium. */
    val mono: FontFamily = FontFamily(Font(R.font.geist_mono_regular, FontWeight.Normal), Font(R.font.geist_mono_medium, FontWeight.Medium))
}

/** False where the side rail already shows the app's mark: the page titles then leave their own out (two marks crowded the title). */
val LocalTitleMark = androidx.compose.runtime.compositionLocalOf { true }

/** The tab's title: a 40 sp serif, 500, tight tracking. */
@Composable
fun SerifTitle(text: String, modifier: Modifier = Modifier, size: Int = 40, italic: String? = null, mark: Boolean = false) {
    val shown = androidx.compose.ui.text.buildAnnotatedString {
        val at = if (italic.isNullOrEmpty()) -1 else text.indexOf(italic)
        if (at < 0) append(text) else {
            append(text.substring(0, at))
            withStyle(androidx.compose.ui.text.SpanStyle(fontStyle = FontStyle.Italic)) { append(italic) }
            append(text.substring(at + italic!!.length))
        }
    }
    val style = TextStyle(fontFamily = TabFonts.serif, fontWeight = FontWeight.Normal, fontSize = size.sp, lineHeight = (size + 4).sp, letterSpacing = (-0.03 * size).sp)
    // A tab's own header carries the app's mark, 32 dp at the start, as Home's greeting does; in a narrow pane or at a huge font the title keeps the room.
    if (mark && LocalTitleMark.current) {
        androidx.compose.foundation.layout.BoxWithConstraints(modifier) {
            // The mark, its gap and the longest title ("Terminals") need about this much.
            val room = androidx.compose.ui.platform.LocalDensity.current.fontScale.let { it <= 1.3f && maxWidth >= 200.dp * it }
            if (room) androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically, horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp)) {
                org.desklink.mobile.ui.compose.components.AppMark(size = 32.dp)
                Text(shown, style = style, color = tokens.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false).semantics { heading() })
            } else Text(shown, style = style, color = tokens.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
        }
        return
    }
    Text(shown, style = style, color = tokens.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = modifier.semantics { heading() })
}

/** "Pinned", "Earlier": a section name, as on every other page. */
@Composable
fun MicroLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, style = DeskLinkType.group, color = tokens.textDim, modifier = modifier.semantics { heading() })
}

/** Rows on one surface: radius [radius], a 1 dp hairline round it; the rows bring their own dividers. */
@Composable
fun SurfaceGroup(modifier: Modifier = Modifier, radius: Int = 24, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(radius.dp)
    Column(modifier.fillMaxWidth().clip(shape).background(tokens.surface).border(1.dp, tokens.hairline, shape)) { content() }
}

/** Notes' and Terminals' search: the app's one search field ([org.desklink.mobile.ui.compose.components.GlassSearchField]). */
@Composable
fun PillSearchField(
    value: String, onValueChange: (String) -> Unit, placeholder: String, clearLabel: String,
    modifier: Modifier = Modifier, focusRequester: FocusRequester? = null,
) = org.desklink.mobile.ui.compose.components.GlassSearchField(
    value, onValueChange, placeholder, clearLabel, modifier, focusRequester,
)

/** The mono date at the end of a row ("NOV 20"): 11 sp, dim. */
@Composable
fun MonoWhen(text: String, modifier: Modifier = Modifier, color: Color = tokens.textDim) {
    Text(text.uppercase(), style = TextStyle(fontFamily = TabFonts.mono, fontSize = 11.sp, lineHeight = 16.sp), color = color, maxLines = 1, modifier = modifier)
}

/** Tonal filter chips: 34 dp pills (48 dp targets), the chosen one in the accent container, the rest on glass (surface-2 is a warm beige that reads as yellow on the light page's lavender); one row that scrolls sideways. */
@Composable
fun TonalChips(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val rest = if (t.isDark || t.isHighContrast) t.surface2 else t.glass
    val scroll = rememberScrollState()
    Row(modifier.scrollFade(scroll).horizontalScroll(scroll), horizontalArrangement = Arrangement.spacedBy(0.dp)) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier.selectable(selected = on, role = Role.RadioButton, onClick = { onSelect(i) }).minimumInteractiveComponentSize().padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label, style = DeskLinkType.chip.copy(fontSize = 14.sp, fontWeight = FontWeight.Medium), maxLines = 1,
                    color = if (on) t.onAccentContainer else t.textDim,
                    modifier = Modifier.heightIn(min = 34.dp).background(if (on) t.accentContainer else rest, CircleShape).padding(horizontal = 16.dp, vertical = 6.dp).wrapContentHeight(),
                )
            }
        }
    }
}

/**
 * A 24 dp fade at each end a sideways row can still scroll towards, so a chip under the edge reads as "more this way",
 * not as a cut. Nothing is faded at an end the row has reached.
 */
fun Modifier.scrollFade(scroll: androidx.compose.foundation.ScrollState): Modifier = this
    .graphicsLayer(compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen)
    .drawWithContent {
        drawContent()
        val w = 24.dp.toPx().coerceAtMost(size.width / 2)
        val rtl = layoutDirection == androidx.compose.ui.unit.LayoutDirection.Rtl
        val left = if (rtl) scroll.canScrollForward else scroll.canScrollBackward
        val right = if (rtl) scroll.canScrollBackward else scroll.canScrollForward
        if (left) drawRect(edgeFadeBrush(atStart = true, 0f, w), size = androidx.compose.ui.geometry.Size(w, size.height), blendMode = androidx.compose.ui.graphics.BlendMode.DstIn)
        if (right) drawRect(
            edgeFadeBrush(atStart = false, size.width - w, size.width),
            topLeft = androidx.compose.ui.geometry.Offset(size.width - w, 0f), size = androidx.compose.ui.geometry.Size(w, size.height),
            blendMode = androidx.compose.ui.graphics.BlendMode.DstIn,
        )
    }

/** The round accent "+" (44 dp visible, 48 dp target): a tap acts, a long press may choose. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun AccentPlus(description: String, onClick: () -> Unit, modifier: Modifier = Modifier, onLongClick: (() -> Unit)? = null, onLongClickLabel: String? = null) {
    val t = tokens
    Box(
        modifier.size(48.dp).pressScale().clip(CircleShape).combinedClickable(role = Role.Button, onLongClick = onLongClick, onLongClickLabel = onLongClickLabel, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(44.dp).background(t.accent, CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.sym_add), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(22.dp))
        }
    }
}

/**
 * A terminal session: a surface card (24 dp, hairline), a live dot, the name, the mono size at the end ([trailing] is the menu), and a
 * dark mono well (16 dp) with the last lines and a cursor. Colours of the well are the terminal tokens. [footer] sits under the well.
 */
@Composable
fun SessionCard(
    name: String, meta: String, live: Boolean, lines: List<String>, emptyHint: String, selected: Boolean,
    onClick: () -> Unit, trailing: @Composable () -> Unit, footer: @Composable () -> Unit, modifier: Modifier = Modifier,
) {
    val t = tokens
    val shape = RoundedCornerShape(24.dp)
    Column(
        modifier.fillMaxWidth().clip(shape).background(t.surface).border(if (selected) 2.dp else 1.dp, if (selected) t.accent else t.hairline, shape)
            .selectable(selected = selected, role = Role.Button, onClick = onClick),
    ) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.size(8.dp).background(if (live) t.mintText else t.textFaint, CircleShape))
            Text(name, style = DeskLinkType.rowTitle.copy(fontWeight = FontWeight.SemiBold), color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Text(meta, style = TextStyle(fontFamily = TabFonts.mono, fontSize = 11.sp, lineHeight = 16.sp), color = t.textDim, maxLines = 1)
            trailing()
        }
        val well = RoundedCornerShape(16.dp)
        Column(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 10.dp).fillMaxWidth().background(org.desklink.mobile.ui.compose.DeskLinkFixed.termBg, well).padding(horizontal = 14.dp, vertical = 12.dp)) {
            if (lines.isEmpty()) Text(emptyHint, style = DeskLinkType.monoPreview, color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg.copy(alpha = 0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            lines.takeLast(2).forEach { line ->
                Text(
                    org.desklink.mobile.ui.compose.components.termLine(org.desklink.mobile.ui.compose.ltrRun(line)),
                    style = DeskLinkType.monoPreview.copy(fontSize = 12.sp, lineHeight = 19.sp), color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg,
                    maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Box(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp)) { Column { footer() } }
    }
}

/** A mono chip (surface-2 pill, 11 sp): the size and date of a file in the preview. */
@Composable
fun MonoChip(text: String, modifier: Modifier = Modifier) {
    Text(
        text, style = TextStyle(fontFamily = TabFonts.mono, fontSize = 12.sp, lineHeight = 16.sp), color = tokens.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis,
        modifier = modifier.background(tokens.surface2, CircleShape).padding(horizontal = 12.dp, vertical = 6.dp),
    )
}

/** An action tile: a glyph over a short label on surface-2 (radius 12, 72 dp tall, the whole tile is the 48 dp+ target). */
@Composable
fun ActionTile(@androidx.annotation.DrawableRes icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, danger: Boolean = false) {
    val t = tokens
    Column(
        modifier.heightIn(min = 72.dp).clip(RoundedCornerShape(12.dp)).background(t.surface2).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 4.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
    ) {
        Icon(painterResource(icon), contentDescription = null, tint = if (danger) t.coralText else t.text, modifier = Modifier.size(22.dp))
        Text(label, style = DeskLinkType.metaSmall.copy(fontWeight = FontWeight.Medium), color = if (danger) t.coralText else t.text, maxLines = 2, textAlign = androidx.compose.ui.text.style.TextAlign.Center, overflow = TextOverflow.Ellipsis)
    }
}

/** The corners of a row in a grouped surface: the first rounds the top, the last the bottom. */
fun groupShape(first: Boolean, last: Boolean, radius: Int = 24): RoundedCornerShape =
    RoundedCornerShape(topStart = if (first) radius.dp else 0.dp, topEnd = if (first) radius.dp else 0.dp, bottomStart = if (last) radius.dp else 0.dp, bottomEnd = if (last) radius.dp else 0.dp)

/** A 6 dp progress bar with a sheen sliding across the filled part (still with "Remove animations"). */
@Composable
fun ShimmerProgress(progress: Float, modifier: Modifier = Modifier) {
    val t = tokens
    val reduced = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    val sweep = if (reduced) 0.5f else androidx.compose.animation.core.rememberInfiniteTransition(label = "sheen").animateFloat(
        0f, 1f, androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(1600, easing = androidx.compose.animation.core.LinearEasing)), label = "sheen-x",
    ).value
    val p by androidx.compose.animation.core.animateFloatAsState(progress.coerceIn(0f, 1f), label = "bar")
    Box(modifier.fillMaxWidth().heightIn(min = 6.dp).height(6.dp).clip(CircleShape).background(t.fill).progressSemantics(progress.coerceIn(0f, 1f))) {
        Box(
            Modifier.fillMaxWidth(p).height(6.dp).background(t.accent).drawWithContent {
                drawContent()
                if (!reduced) {
                    // A plain translucent band (no gradient) sliding across the filled part.
                    val band = size.width * 0.2f
                    val x = (size.width + band) * sweep - band
                    clipRect { drawRect(Color.White.copy(alpha = 0.3f), topLeft = androidx.compose.ui.geometry.Offset(x, 0f), size = androidx.compose.ui.geometry.Size(band, size.height)) }
                }
            },
        )
    }
}
