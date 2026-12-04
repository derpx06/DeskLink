/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.update

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.update.Note

/** One "what's new" row, flat on the sheet: a 24 dp monochrome glyph, a medium line and one dim line. Plain text only: never markup from the manifest. */
@Composable
internal fun UpdateNoteRow(note: Note, modifier: Modifier = Modifier) {
    val t = tokens
    Row(
        modifier.fillMaxWidth().padding(vertical = 6.dp)
            .semantics(mergeDescendants = true) { contentDescription = listOfNotNull(note.title, note.detail).joinToString(". ") },
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(glyphRes(note.glyph)), contentDescription = null, tint = t.textDim, modifier = Modifier.padding(top = 1.dp).size(24.dp).clearAndSetSemantics { })
        Column(Modifier.weight(1f)) {
            Text(note.title, style = org.desklink.mobile.ui.compose.DeskLinkType.section.copy(fontWeight = FontWeight.Medium), color = t.text)
            note.detail?.let { Text(it, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim) }
        }
    }
}

/** The glyph names a manifest may use (`Component.GLYPHS`) to the app's own icons; anything else is the star. */
internal fun glyphRes(glyph: String): Int = when (glyph) {
    "refresh" -> R.drawable.sym_refresh
    "swap" -> R.drawable.sym_swap_vert
    "check" -> R.drawable.sym_check_circle
    "files" -> R.drawable.sym_folder
    "terminal" -> R.drawable.sym_terminal
    "speed" -> R.drawable.sym_speed
    "shield" -> R.drawable.sym_shield
    else -> R.drawable.sym_star
}
