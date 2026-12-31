import AppKit
import DeskLinkModel
import MediaPlayer

/// What plays on a device, in macOS' Now Playing and on the keyboard's media keys.
@MainActor
final class MediaKeys {
    static let shared = MediaKeys()
    private var shown: (device: String, media: MediaStatus)?
    private var ready = false

    /// The device that plays, or else the one the window is about.
    private func pick() -> (device: String, media: MediaStatus)? {
        func media(_ device: Device?) -> MediaStatus? {
            guard let device, device.featureTransportReady, let media = device.mediaStatus, !media.title.isEmpty else { return nil }
            return media
        }
        if let from = desk.paired.first(where: { media($0)?.isPlaying == true }), let media = media(from) { return (from.id, media) }
        return desk.current.flatMap { device in media(device).map { (device.id, $0) } }
    }

    func draw() {
        let now = pick()
        if now?.device == shown?.device, now?.media == shown?.media { return }
        let cover = shown?.media.cover
        shown = now
        let center = MPNowPlayingInfoCenter.default()
        guard let media = now?.media else {
            (center.nowPlayingInfo, center.playbackState) = (nil, .stopped)
            return
        }
        // Only once something plays: until then the keys are another player's.
        if !ready { listen() }
        let commands = MPRemoteCommandCenter.shared()
        commands.playCommand.isEnabled = media.controls?.play != false
        commands.pauseCommand.isEnabled = media.controls?.pause != false
        commands.nextTrackCommand.isEnabled = media.controls?.next != false
        commands.previousTrackCommand.isEnabled = media.controls?.previous != false
        commands.changePlaybackPositionCommand.isEnabled = media.canSeek
        var info = center.nowPlayingInfo ?? [:]
        info[MPMediaItemPropertyTitle] = media.title
        info[MPMediaItemPropertyArtist] = media.artist
        info[MPMediaItemPropertyAlbumTitle] = media.album
        info[MPMediaItemPropertyPlaybackDuration] = media.length.map { Double($0) / 1000 }
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = media.position.map { Double($0) / 1000 }
        info[MPNowPlayingInfoPropertyPlaybackRate] = media.isPlaying ? 1.0 : 0.0
        if media.cover != cover || info[MPMediaItemPropertyArtwork] == nil {
            info[MPMediaItemPropertyArtwork] = media.cover.flatMap(Pictures.cover).map { picture in MPMediaItemArtwork(boundsSize: picture.size) { _ in picture } }
        }
        (center.nowPlayingInfo, center.playbackState) = (info, media.isPlaying ? .playing : .paused)
    }

    private func listen() {
        ready = true
        let center = MPRemoteCommandCenter.shared()
        let buttons = [
            (center.playCommand, "Play"), (center.pauseCommand, "Pause"), (center.togglePlayPauseCommand, "PlayPause"),
            (center.nextTrackCommand, "Next"), (center.previousTrackCommand, "Previous"), (center.stopCommand, "Stop"),
        ]
        for (command, action) in buttons {
            command.addTarget { _ in
                Task { @MainActor in
                    if let shown = MediaKeys.shared.shown { desk.send("SendMprisAction", .string(shown.device), .string(shown.media.player), .string(action)) }
                }
                return .success
            }
        }
        center.changePlaybackPositionCommand.addTarget { event in
            guard let place = (event as? MPChangePlaybackPositionCommandEvent)?.positionTime else { return .commandFailed }
            Task { @MainActor in
                if let shown = MediaKeys.shared.shown { desk.send("SendMprisSetPosition", .string(shown.device), .string(shown.media.player), .int(Int(place * 1000))) }
            }
            return .success
        }
    }

    func stop() { MPNowPlayingInfoCenter.default().nowPlayingInfo = nil }
}
