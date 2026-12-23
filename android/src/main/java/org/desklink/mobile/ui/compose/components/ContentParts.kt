/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.background
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.annotation.DrawableRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.DeskLinkFixed
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.tokens

// The content screens' shared parts, to the design's numbers (docs/design/PARITY-content.md).

/** The gap between the page's blocks: 32 on a phone, 14 in a tablet's list pane. */
fun pageGap(wide: Boolean): Dp = if (wide) 14.dp else 32.dp

/** `--bg2`: the well a PDF's pages sit in. */
val DeskLinkColors.bg2: Color get() = if (isDark) lerp(bg, text, 0.03f) else lerp(bg, Color.White, 0.6f)

/** The tab's title block: "Files" 36 light, one line of 13/500 dim under it (6 above), and a control at the end, bottom-aligned. */
@Composable
fun TabHeader(title: String, subtitle: String?, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.Bottom) {
        Column(Modifier.weight(1f)) {
            Text(title, style = DeskLinkType.tabTitle, color = tokens.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
            if (subtitle != null) Text(subtitle, style = DeskLinkType.tabSub, color = tokens.textDim, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = trailing)
    }
}

/** `.ib`: a 38 dp glass circle with an 18 dp glyph, inside a 48 dp target. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun CircleIconButton(@DrawableRes icon: Int, description: String, onClick: () -> Unit, modifier: Modifier = Modifier, onLongClick: (() -> Unit)? = null, onLongClickLabel: String? = null) {
    val t = tokens
    Box(
        modifier.size(48.dp).pressScale().clip(CircleShape).combinedClickable(role = Role.Button, onLongClick = onLongClick, onLongClickLabel = onLongClickLabel, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(38.dp).glass(CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = t.text, modifier = Modifier.size(18.dp))
        }
    }
}

/** "Today": 12/600 faint, 14 above and 2 below (the rows under it bring their own 15). */
@Composable
fun GroupLabel(text: String, modifier: Modifier = Modifier, top: Dp = 14.dp) {
    Text(text, style = DeskLinkType.group, color = tokens.textFaint, modifier = modifier.fillMaxWidth().padding(top = top, bottom = 2.dp).semantics { heading() })
}

/**
 * One terminal line in the design's colours: a leading time dim, "$" blue, "PASS"/"ok" and a tick green, the rest the terminal text.
 */
fun termLine(line: String): AnnotatedString = buildAnnotatedString {
    var rest = line
    Regex("""^(\s*\d{1,2}:\d{2})(\s+)""").find(rest)?.let { m ->
        withStyle(SpanStyle(color = DeskLinkFixed.termDim)) { append(m.groupValues[1]) }
        append(m.groupValues[2]); rest = rest.removeRange(m.range)
    }
    when {
        rest.startsWith("$ ") -> { withStyle(SpanStyle(color = DeskLinkFixed.termBlue)) { append("$") }; append(rest.substring(1)) }
        rest.startsWith("PASS") -> { withStyle(SpanStyle(color = DeskLinkFixed.termGreen)) { append("PASS") }; append(rest.substring(4)) }
        rest.startsWith("✓") -> { withStyle(SpanStyle(color = DeskLinkFixed.termGreen)) { append("✓") }; append(rest.substring(1)) }
        else -> append(rest)
    }
}

enum class PaneButtonKind { INVERSE, GLASS, TEXT }

/**
 * `.pb`: 11 x 18 inside, 13/700, a stadium. INVERSE is filled with the text colour (the background colour on it), GLASS is glass-2 with
 * a hairline, TEXT is the accent word alone (8 dp sides). The pill is drawn inside a 48 dp target.
 */
@Composable
fun PaneButton(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, kind: PaneButtonKind = PaneButtonKind.GLASS, enabled: Boolean = true) {
    val t = tokens
    val shape = CircleShape
    val fg = when (kind) { PaneButtonKind.INVERSE -> t.bg; PaneButtonKind.GLASS -> t.text; PaneButtonKind.TEXT -> t.accentText }
    Box(
        modifier.heightIn(min = 48.dp).pressScale().clip(shape).clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        val look = when (kind) {
            PaneButtonKind.INVERSE -> Modifier.background(t.text, shape)
            PaneButtonKind.GLASS -> Modifier.glass(shape, strong = true)
            PaneButtonKind.TEXT -> Modifier
        }
        Text(label, style = DeskLinkType.paneButton, color = fg, maxLines = 2, modifier = look.padding(horizontal = if (kind == PaneButtonKind.TEXT) 8.dp else 18.dp, vertical = 11.dp))
    }
}
