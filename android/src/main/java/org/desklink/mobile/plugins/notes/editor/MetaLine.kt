/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tokens

/** Words and characters of the note, recounted [debounceMs] after the last change and off the main thread (a 20 KB note is a lot of regex). */
@Composable
fun rememberCounts(c: EditorController, debounceMs: Long = 250): androidx.compose.runtime.State<Pair<Int, Int>> {
    val state = c.state
    return produceState(state.wordCount to state.charCount, c.version, state) {
        delay(debounceMs)
        value = withContext(Dispatchers.Default) { state.wordCount to state.charCount }
    }
}

/** "Edited <date> | N words | N characters" (the date is the locale's own; absent for a note not saved yet). */
@Composable
fun MetaLine(modified: Long?, words: Int, chars: Int, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val parts = buildList {
        if (modified != null && modified > 0) {
            add(stringResource(R.string.ne_meta_edited, DateUtils.formatDateTime(context, modified, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH)))
        }
        add(pluralStringResource(R.plurals.ne_meta_words, words, words))
        add(pluralStringResource(R.plurals.ne_meta_chars, chars, chars))
    }
    Text(parts.joinToString(" \u00b7 "), style = DeskLinkType.metaSmall.copy(fontFamily = org.desklink.mobile.ui.compose.screen.tabs.TabFonts.mono, fontSize = 11.sp), color = tokens.textDim, modifier = modifier)
}

/** The note's #tags as small chips (a 48 dp target each); [onTagClick] gets the tag without the `#`. */
@Composable
fun TagsRow(tags: List<String>, onTagClick: (String) -> Unit, modifier: Modifier = Modifier) {
    if (tags.isEmpty()) return
    val t = tokens
    val label = stringResource(R.string.ne_tags)
    Row(modifier.horizontalScroll(rememberScrollState()).semantics { contentDescription = label }, verticalAlignment = Alignment.CenterVertically) {
        tags.forEach { tag ->
            val desc = stringResource(R.string.ne_tag_open, tag)
            Box(
                Modifier.heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = desc) { onTagClick(tag) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    "#$tag", style = DeskLinkType.chip, color = t.accentText, maxLines = 1,
                    modifier = Modifier.padding(end = 6.dp).background(t.accentContainer, RoundedCornerShape(50)).padding(horizontal = 10.dp, vertical = 4.dp),
                )
            }
        }
    }
}
