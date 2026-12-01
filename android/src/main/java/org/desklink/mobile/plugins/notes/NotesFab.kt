/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.tokens

/** The New note button (60 dp, radius 22, a shadow in the accent): a tap starts a blank note; the long press is kept for templates ([onLongClick]). */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun NotesFab(onClick: () -> Unit, modifier: Modifier = Modifier, onLongClick: (() -> Unit)? = null) {
    val t = tokens
    val description = stringResource(R.string.notes_new)
    Box(
        modifier.size(60.dp).shadow(14.dp, RoundedCornerShape(22.dp), ambientColor = t.accent.copy(alpha = 0.34f), spotColor = t.accent.copy(alpha = 0.34f)).clip(RoundedCornerShape(22.dp)).background(t.accent)
            .combinedClickable(role = Role.Button, onLongClick = onLongClick, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.sym_add), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(24.dp))
    }
}
