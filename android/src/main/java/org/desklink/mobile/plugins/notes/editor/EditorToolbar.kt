/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.draw.shadow
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.components.CappedFontScale
import org.desklink.mobile.ui.compose.components.FrostSource
import org.desklink.mobile.ui.compose.components.frosted
import org.desklink.mobile.ui.compose.tokens

/**
 * One tool of the editor strip, as data: the editor builds the list and owns what [action] does. The face is a drawable
 * ([icon]) or, without one, the letters in [glyph]; [name] is what a screen reader says, [tip] the tooltip (name and shortcut).
 * [groupStart]: a divider goes in front.
 */
class EditorTool(
    val id: String,
    @DrawableRes val icon: Int?,
    val glyph: String,
    @StringRes val name: Int,
    @StringRes val tip: Int,
    val selected: Boolean = false,
    val enabled: Boolean = true,
    val groupStart: Boolean = false,
    val action: () -> Unit,
)

/** The tools in the order they sit in the strip; [of] fills them with the editor's state and actions. */
object EditorTools {
    private class Spec(val id: String, val icon: Int?, val glyph: String, val name: Int, val tip: Int, val groupStart: Boolean = false)

    private val specs = listOf(
        Spec("h1", null, "H1", R.string.ne_tool_h1, R.string.ne_tip_h1),
        Spec("h2", null, "H2", R.string.ne_tool_h2, R.string.ne_tip_h2),
        Spec("h3", null, "H3", R.string.ne_tool_h3, R.string.ne_tip_h3),
        Spec("bold", null, "B", R.string.ne_tool_bold, R.string.ne_tip_bold, groupStart = true),
        Spec("italic", null, "I", R.string.ne_tool_italic, R.string.ne_tip_italic),
        Spec("strike", null, "S", R.string.ne_tool_strike, R.string.ne_tip_strike),
        Spec("todo", null, "☐", R.string.ne_tool_todo, R.string.ne_tip_todo, groupStart = true),
        Spec("bullets", null, "•", R.string.ne_tool_bullets, R.string.ne_tip_bullets),
        Spec("numbers", null, "1.", R.string.ne_tool_numbers, R.string.ne_tip_numbers),
        Spec("undo", R.drawable.sym_undo, "", R.string.ne_tool_undo, R.string.ne_tip_undo, groupStart = true),
        Spec("redo", R.drawable.sym_redo, "", R.string.ne_tool_redo, R.string.ne_tip_redo),
    )

    val ids: List<String> = specs.map { it.id }

    /** [selected] and [disabled] are tool ids; [run] receives the id of the tool tapped. */
    fun of(selected: Set<String> = emptySet(), disabled: Set<String> = emptySet(), run: (String) -> Unit): List<EditorTool> =
        specs.map { s -> EditorTool(s.id, s.icon, s.glyph, s.name, s.tip, s.id in selected, s.id !in disabled, s.groupStart) { run(s.id) } }
}

/** A name that shows on long-press (touch) or hover (mouse, pen) over [content]. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Tip(text: String, content: @Composable () -> Unit) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
        tooltip = { PlainTooltip { Text(text, style = DeskLinkType.chip) } },
        state = rememberTooltipState(),
        content = content,
    )
}

/** A 48 dp tool button: [name] is what a screen reader says, [tip] the tooltip; [on] shows it is active and is announced as selected. */
@Composable
fun ToolButton(name: String, tip: String, on: Boolean, enabled: Boolean = true, onClick: () -> Unit, glyph: @Composable (Color) -> Unit) {
    val t = tokens
    val fill by animateColorAsState(if (on) t.accentContainer else t.accentContainer.copy(alpha = 0f), tween(if (LocalReducedMotion.current) 0 else 160), label = "tool")
    val ink = when { !enabled -> t.textFaint; on -> t.onAccentContainer; else -> t.text }
    Tip(tip) {
        IconButton(onClick = onClick, enabled = enabled, modifier = Modifier.size(48.dp).semantics { contentDescription = name; selected = on }) {
            Box(Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(fill), contentAlignment = Alignment.Center) { glyph(ink) }
        }
    }
}

@Composable
private fun Letters(tool: EditorTool, color: Color) {
    val style = when (tool.id) {
        "bold" -> DeskLinkType.rowTitle.copy(fontWeight = FontWeight.ExtraBold)
        "italic" -> DeskLinkType.rowTitle.copy(fontStyle = FontStyle.Italic)
        "strike" -> DeskLinkType.rowTitle.copy(textDecoration = TextDecoration.LineThrough)
        else -> DeskLinkType.rowTitle.copy(fontWeight = FontWeight.Bold)
    }
    Text(tool.glyph, style = style.copy(fontSize = 16.sp, lineHeight = 20.sp), color = color, maxLines = 1)
}

/**
 * The formatting strip: a frosted bar (the bottom bar's surface; [frost] is what it blurs, null gives the plain translucent
 * tint) that scrolls sideways when the window is narrower than its tools. Each tool is a 48 dp target; the font stays at 1x.
 */
@Composable
fun EditorToolbar(tools: List<EditorTool>, modifier: Modifier = Modifier, frost: FrostSource? = null) {
    val shape = RoundedCornerShape(26.dp)
    CappedFontScale(1f) {
        Row(
            modifier.fillMaxWidth().widthIn(max = 720.dp).height(56.dp).shadow(10.dp, shape, clip = false).frosted(frost, shape)
                .horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            tools.forEach { tool ->
                if (tool.groupStart && tool !== tools.first()) Box(Modifier.padding(horizontal = 4.dp).size(1.dp, 24.dp).background(tokens.hairline))
                ToolButton(stringResource(tool.name), stringResource(tool.tip), tool.selected, tool.enabled, tool.action) { ink ->
                    if (tool.icon != null) Icon(painterResource(tool.icon), null, tint = ink, modifier = Modifier.size(22.dp)) else Letters(tool, ink)
                }
            }
        }
    }
}
