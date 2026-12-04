/*
 * SPDX-FileCopyrightText: 2021 Maxim Leshchenko <cnmaks90@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.about

import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.screen.licenses.LicensesEvent
import org.desklink.mobile.ui.compose.screen.licenses.LicensesScreen

class LicensesActivity : AppCompatActivity() {

    private val scrollEvents = MutableSharedFlow<LicensesEvent>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            DeskLinkTheme(this) {
                LicensesScreen(
                    eventFlow = scrollEvents,
                    onBack = { onBackPressedDispatcher.onBackPressed() },
                    onScrollTop = { lifecycleScope.launch { scrollEvents.emit(LicensesEvent.ScrollToTop) } },
                    onScrollBottom = { lifecycleScope.launch { scrollEvents.emit(LicensesEvent.ScrollToBottom) } },
                )
            }
        }
    }
}
