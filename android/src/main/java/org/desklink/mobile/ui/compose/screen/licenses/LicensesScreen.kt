/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.licenses

import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskIconButton
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.tokens

/** Lines a licence centres with spaces: they start at the left like the rest. */
private val CENTRED = Regex("(?m)^ {12,}")

/** The licence file as readable pieces: split on its rule lines, then by blank line so no piece is thousands of lines. Pure. */
internal fun licenseParagraphs(text: String): List<String> =
    text.split("-".repeat(80)).filter { it.isNotBlank() }.flatMap { chunk ->
        // An empty string between licences is where the divider is drawn.
        chunk.trim().split(Regex("\\n\\s*\\n")).map { it.replace(CENTRED, "").trim() }.filter { it.isNotEmpty() } + ""
    }.dropLastWhile { it.isEmpty() }

/** Licences: the app's own header (like every pushed screen), the text in 13 sp mono, one centred column. */
@Composable
fun LicensesScreen(
    eventFlow: SharedFlow<LicensesEvent>,
    onBack: () -> Unit = {},
    onScrollTop: () -> Unit = {},
    onScrollBottom: () -> Unit = {},
) {
    val t = tokens
    val resources = LocalResources.current
    // null = loading, empty = nothing to show (the file is missing or unreadable): said, not a spinner forever.
    var paragraphs by remember { mutableStateOf<List<String>?>(null) }
    val listState = rememberLazyListState()

    LaunchedEffect(resources) {
        paragraphs = withContext(Dispatchers.IO) {
            runCatching { resources.openRawResource(R.raw.license).bufferedReader().use { listOf(resources.getString(R.string.licenses_own), "") + licenseParagraphs(it.readText()) } }.getOrDefault(emptyList())
        }
    }
    LaunchedEffect(Unit) {
        eventFlow.collect { event ->
            val size = paragraphs?.size ?: 0
            when (event) {
                is LicensesEvent.ScrollToTop -> listState.animateScrollToItem(0)
                is LicensesEvent.ScrollToBottom -> if (size > 0) listState.animateScrollToItem(size - 1)
            }
        }
    }

    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        org.desklink.mobile.ui.compose.Atmosphere()
        Column(Modifier.widthIn(max = 720.dp).fillMaxSize().screenTopPadding()) {
            ScreenHeader(onBack = onBack) {
                DeskIconButton(R.drawable.ic_arrow_upward_black_24dp, stringResource(R.string.licenses_scroll_top), onScrollTop)
                DeskIconButton(R.drawable.ic_arrow_downward_black_24dp, stringResource(R.string.licenses_scroll_bottom), onScrollBottom)
            }
            org.desklink.mobile.ui.compose.screen.settings.PageTitle(stringResource(R.string.licenses), Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
            val loaded = paragraphs
            when {
                loaded == null -> {
                    val loading = stringResource(R.string.licenses_loading)
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(Modifier.semantics { contentDescription = loading }, color = t.accent)
                    }
                }
                loaded.isEmpty() -> Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
                    Text(stringResource(R.string.licenses_unreadable), fontSize = 15.sp, lineHeight = 22.sp, color = t.textDim)
                }
                else -> SelectionContainer {
                    // The text sits on one rounded surface like the settings groups.
                    LazyColumn(Modifier.fillMaxSize().padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 12.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(24.dp)).background(t.surface), state = listState, contentPadding = PaddingValues(16.dp)) {
                        items(loaded.size, key = { it }) { i ->
                            val text = loaded[i]
                            if (text.isEmpty()) FlatDivider(Modifier.padding(vertical = 12.dp))
                            else Text(text, fontFamily = MonoFamily, fontSize = 13.sp, lineHeight = 19.sp, color = t.text, modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp))
                        }
                    }
                }
            }
            Box(Modifier.navigationBarsPadding())
        }
    }
}
