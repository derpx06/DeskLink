/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/**
 * Colours and gradients come from the tokens (DeskLinkTheme, Accent), never from a literal at a call site: a screen that writes
 * `Color(0xFF...)` or its own `Brush.linearGradient(...)` is a screen that will not follow the accent, high contrast or dark mode.
 * New gradients go to Gradients.kt; new fixed colours to DeskLinkFixed.
 */
class ColourLiteralScanTest {
    private val root = (File("src/main/java").takeIf { it.exists() } ?: File("desklink-mobile/src/main/java"))

    private fun sources(): List<File> = root.walkTopDown().filter { it.isFile && it.extension == "kt" }.toList()
    private fun rel(f: File) = f.relativeTo(root).path.removePrefix("org/desklink/mobile/")

    /** The files that may write a colour literal: the tokens themselves. */
    private val colourFiles = setOf("ui/compose/DeskLinkTheme.kt", "ui/compose/Accent.kt", "ui/compose/Background.kt") // Background.kt: the Midnight palette is a token set

    /**
     * Gradients that are built from tokens at the place that draws them, kept as they were when this test began (each could move to
     * Gradients.kt when its screen is next touched). A new file here needs a reason; a new gradient elsewhere fails.
     */
    private val gradientFiles = setOf(
        "ui/compose/DeskLinkTheme.kt", "ui/compose/Accent.kt", "ui/compose/Gradients.kt", "plugins/folders/BucketUi.kt", "ui/compose/screen/transfers/FilesDesign.kt", // slice B: file-tile art built from tokens
         "ui/compose/Atmosphere.kt", "ui/compose/components/FrostedBar.kt",
        "ui/compose/components/Surfaces.kt", "ui/compose/components/DeskLinkComponents.kt", "ui/compose/components/DesignParts.kt",
        "ui/compose/shell/TabsShell.kt", "ui/compose/screen/home/HomeMediaUi.kt",
        "plugins/mousepad/DeskControls.kt", "plugins/terminal/TerminalChrome.kt",
        "ui/compose/components/DesignKit.kt", "ui/compose/screen/pairing/PairingFlowScreens.kt", "ui/compose/screen/pairing/WelcomeArt.kt", // onboarding art and bento cards: built from accent tokens
    )

    @Test
    fun noColourLiteralOutsideTheTokens() {
        val bad = sources().filter { rel(it) !in colourFiles }.flatMap { f ->
            f.readLines().mapIndexedNotNull { i, line -> if (Regex("""\bColor\(0[xX]""").containsMatchIn(line)) "${rel(f)}:${i + 1}: ${line.trim().take(90)}" else null }
        }
        assertEquals("colour literals outside DeskLinkTheme/Accent:\n" + bad.joinToString("\n"), emptyList<String>(), bad)
    }

    @Test
    fun noGradientBuiltOutsideTheAllowedFiles() {
        val bad = sources().filter { rel(it) !in gradientFiles }.flatMap { f ->
            f.readLines().mapIndexedNotNull { i, line -> if (Regex("""Brush\.(linear|radial|vertical|horizontal|sweep)Gradient\(""").containsMatchIn(line)) "${rel(f)}:${i + 1}: ${line.trim().take(90)}" else null }
        }
        assertEquals("gradients outside Gradients.kt:\n" + bad.joinToString("\n"), emptyList<String>(), bad)
    }

    @Test
    fun theWelcomeFlowCanBeOpenedOnlyByADebugBuild() {
        val main = root.resolve("org/desklink/mobile/ui/MainActivity.kt").readText()
        assertEquals(true, Regex("""BuildConfig\.DEBUG && intent\.getBooleanExtra\(EXTRA_DEBUG_WELCOME""").containsMatchIn(main))
    }
}
