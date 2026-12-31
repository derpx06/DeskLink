import AppKit

// AppKit's own life cycle, not SwiftUI's: DeskLink starts hidden at login, and goes on when its window is closed.
MainActor.assumeIsolated {
    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate
    // Kept for as long as the app runs: the application does not hold on to its delegate.
    withExtendedLifetime(delegate) { app.run() }
}
