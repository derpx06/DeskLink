/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.FilterChips

/** Whose notes are shown: one chip per computer, only when there is more than one notebook. */
@Composable
internal fun NotebookPicker(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val revision by NotesStore.revision.collectAsState()
    val (books, shown) = remember(revision) { NotesStore.notebooks(context) }
    if (books.size < 2) return
    val thisDevice = stringResource(R.string.notes_this_device)
    FilterChips(
        books.map { it.second.ifEmpty { thisDevice } }, books.indexOfFirst { it.first == shown },
        { NotesStore.select(context, books[it].first) }, modifier.padding(top = 4.dp),
    )
}
