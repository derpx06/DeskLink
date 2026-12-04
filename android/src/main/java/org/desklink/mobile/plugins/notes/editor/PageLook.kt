/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.MonoFamily

/**
 * How a note page looks: emoji [icon], [cover] and [font] and [width] as theme-token NAMES (never a colour or a size), [small] text.
 * Each is a `meta.f.*` field of the note (notes-meta-v1 section 2), so it syncs by last-writer-wins and a peer that does not know
 * a name still keeps it. An unknown name here draws as the default.
 */
data class PageLook(
    val icon: String = "",
    val cover: String = NONE,
    val font: String = "sans",
    val width: String = "normal",
    val small: Boolean = false,
) {
    val full: Boolean get() = width == FULL

    /** This look with the meta field [field] set to [value] (a field this look does not use is ignored). */
    fun with(field: String, value: Any): PageLook = when (field) {
        "icon" -> copy(icon = value as? String ?: icon)
        "cover" -> copy(cover = value as? String ?: cover)
        "font" -> copy(font = value as? String ?: font)
        "width" -> copy(width = value as? String ?: width)
        "small" -> copy(small = value as? Boolean ?: small)
        else -> this
    }

    /** The fields that differ from a fresh page, as meta writes (what a new note flushes once it has an id). */
    fun changes(): List<Pair<String, Any>> = buildList {
        val d = PageLook()
        if (icon != d.icon) add("icon" to icon)
        if (cover != d.cover) add("cover" to cover)
        if (font != d.font) add("font" to font)
        if (width != d.width) add("width" to width)
        if (small != d.small) add("small" to small)
    }

    /** [base] in this page's font and size (code keeps its own mono face). */
    fun style(base: TextStyle, code: Boolean = false): TextStyle {
        var s = base
        if (!code) when (font) { "serif" -> s = s.copy(fontFamily = FontFamily.Serif); "mono" -> s = s.copy(fontFamily = MonoFamily) }
        if (small && base.fontSize.isSp && base.fontSize.value <= 20f) s = s.copy(fontSize = base.fontSize * SMALL, lineHeight = base.lineHeight * SMALL)
        return s
    }

    companion object {
        const val NONE = "none"
        const val FULL = "full"
        const val SMALL = 0.875f
        val COVERS = listOf(NONE, "accent", "sky", "teal", "leaf", "sand", "rose", "violet")
        val FONTS = listOf("sans", "serif", "mono")
        val ICONS = listOf(
            "📝", "📌", "⭐", "💡", "📚", "🎯", "✅", "🔥", "💼", "🏠", "🛒", "✈️", "🎵", "🎬", "🍽️", "💪",
            "🧠", "💰", "📅", "🔒", "🧪", "🛠️", "🌱", "❤️", "🎓", "📖", "💻", "📞", "🎁", "🐾", "☀️", "🌙",
        )

        /** The look of a note's fields (null/absent = the default). */
        fun of(icon: String?, cover: String?, font: String?, width: String?, small: Boolean) =
            PageLook(icon.orEmpty(), cover ?: NONE, font ?: "sans", width ?: "normal", small)

        /** The cover's colour from the theme (null for none or a name this build does not know). */
        fun coverColour(name: String, t: DeskLinkColors): Color? = when (name) {
            "accent" -> t.accent; "sky" -> t.hue.sky; "teal" -> t.hue.teal; "leaf" -> t.hue.leaf
            "sand" -> t.hue.sand; "rose" -> t.hue.rose; "violet" -> t.hue.violet; else -> null
        }
    }
}

/** The page look the editor is drawing, read by the block rows and the title. */
val LocalPageLook = compositionLocalOf { PageLook() }
