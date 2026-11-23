package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.input.TextFieldValue

/** An open slash menu: the `/` at [start], the caret at [end], and the [filter] typed after the slash. */
data class SlashQuery(val start: Int, val end: Int, val filter: String)

/** [id] names the string the UI shows; [keywords] are English search aids only. [type] null: not a block type (attachments). */
data class SlashItem(val id: String, val type: BlockType?, val enabled: Boolean, val keywords: List<String>)

object SlashMenu {
    val ITEMS = listOf(
        SlashItem("heading1", BlockType.H1, true, listOf("h1", "title", "heading", "big")),
        SlashItem("heading2", BlockType.H2, true, listOf("h2", "subtitle", "heading")),
        SlashItem("heading3", BlockType.H3, true, listOf("h3", "heading", "small")),
        SlashItem("bullet", BlockType.BULLET, true, listOf("list", "unordered", "ul")),
        SlashItem("numbered", BlockType.NUMBERED, true, listOf("ordered", "list", "ol")),
        SlashItem("todo", BlockType.TODO, true, listOf("task", "checkbox", "check", "checklist")),
        SlashItem("quote", BlockType.QUOTE, true, listOf("blockquote", "cite")),
        SlashItem("code", BlockType.CODE, true, listOf("snippet", "fence")),
        SlashItem("divider", BlockType.DIVIDER, true, listOf("line", "rule", "hr", "separator")),
        SlashItem("callout", BlockType.CALLOUT, true, listOf("note", "info", "admonition", "box")),
        SlashItem("callout_tip", BlockType.CALLOUT, true, listOf("callout", "hint", "idea")),
        SlashItem("callout_warning", BlockType.CALLOUT, true, listOf("callout", "caution", "alert")),
        SlashItem("callout_danger", BlockType.CALLOUT, true, listOf("callout", "error", "important", "critical")),
        SlashItem("table", BlockType.TABLE, true, listOf("grid")),
        SlashItem("toggle", BlockType.TOGGLE, true, listOf("collapse", "details", "fold", "accordion")),
        SlashItem("linknote", null, true, listOf("link", "page", "mention", "wiki", "backlink")),
        SlashItem("date", null, true, listOf("today", "now", "mention", "time")),
        SlashItem("datepick", null, true, listOf("calendar", "date", "pick", "day")),
        // Attachments (notes-att-v1): not block types, the controller opens a picker for them.
        SlashItem("image", null, true, listOf("photo", "picture", "video")),
        SlashItem("file", null, true, listOf("attachment", "document")),
        SlashItem("camera", null, true, listOf("photo", "take", "picture")),
    )

    /** The sections of the menu, in order: [groupOf] sorts an item into one (ids stay unique across them). */
    val GROUPS = listOf("basic", "advanced", "media")
    private val BASIC = setOf("heading1", "heading2", "heading3", "bullet", "numbered", "todo", "quote", "code", "divider")
    private val MEDIA = setOf("image", "file")

    fun groupOf(item: SlashItem): String = when (item.id) { in BASIC -> "basic"; in MEDIA -> "media"; else -> "advanced" }

    /** The callout kind a `callout*` item makes (`note` for the plain one), else null. */
    fun calloutKind(item: SlashItem): String? = when (item.id) {
        "callout" -> "note"; "callout_tip" -> "tip"; "callout_warning" -> "warning"; "callout_danger" -> "danger"; else -> null
    }

    /** [items] ordered by section (stable inside one), so a search result still reads as grouped sections. */
    fun grouped(items: List<SlashItem>): List<Pair<String, List<SlashItem>>> =
        GROUPS.mapNotNull { g -> items.filter { groupOf(it) == g }.takeIf { it.isNotEmpty() }?.let { g to it } }

    /**
     * The query a `/` opens at the caret: a `/` at the start of the text or after whitespace, with no whitespace
     * between it and the caret. Null while composing, with a range selection, or when there is none.
     */
    fun detect(v: TextFieldValue): SlashQuery? {
        if (v.composition != null || !v.selection.collapsed) return null
        val c = v.selection.start.coerceAtMost(v.text.length)
        var i = c - 1
        while (i >= 0 && !v.text[i].isWhitespace() && v.text[i] != '/') i--
        if (i < 0 || v.text[i] != '/') return null
        if (i > 0 && !v.text[i - 1].isWhitespace()) return null
        return SlashQuery(i, c, v.text.substring(i + 1, c))
    }

    /** Items matching [query] (text after the slash), best first: id prefix, keyword prefix, then contains; all when blank. */
    fun filter(query: String): List<SlashItem> {
        val q = query.trim().lowercase()
        if (q.isEmpty()) return ITEMS
        fun rank(it: SlashItem) = when {
            it.id.startsWith(q) -> 0
            it.keywords.any { k -> k.startsWith(q) } -> 1
            it.id.contains(q) || it.keywords.any { k -> k.contains(q) } -> 2
            else -> 3
        }
        return ITEMS.map { it to rank(it) }.filter { it.second < 3 }.sortedBy { it.second }.map { it.first }
    }
}
