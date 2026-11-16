import AVFoundation
import Foundation
import MediaPlayer

@MainActor
final class TurnPlayer: ObservableObject {
    @Published private(set) var isPlaying = false
    @Published private(set) var currentTurnID: String?
    @Published var autoAdvance = true
    @Published private(set) var currentTime: Double = 0
    @Published private(set) var duration: Double = 0

    var progress: Double {
        guard duration > 0 else { return 0 }
        return min(max(currentTime / duration, 0), 1)
    }

    private let player = AVPlayer()
    private var turns: [Turn] = []
    private var episodeID: String?
    private var urlProvider: ((String, Int) async -> URL?)?
    private var endTask: Task<Void, Never>?
    private var loadedTurnID: String?
    private var playbackTask: Task<Void, Never>?
    private let cleanup: PlayerCleanup

    init() {
        let cleanup = PlayerCleanup(player: player)
        self.cleanup = cleanup
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio)
        endTask = Task { [weak self] in
            for await notification in NotificationCenter.default.notifications(named: .AVPlayerItemDidPlayToEndTime) {
                guard !Task.isCancelled else { return }
                guard let self,
                      let item = notification.object as? AVPlayerItem,
                      item === self.player.currentItem else { continue }
                if self.autoAdvance { self.next() } else { self.pause() }
            }
        }
        let interval = CMTime(seconds: 0.1, preferredTimescale: 600)
        let token = player.addPeriodicTimeObserver(forInterval: interval, queue: .main) { [weak self] time in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.currentTime = time.seconds.isFinite ? time.seconds : 0
                if let itemDuration = self.player.currentItem?.duration.seconds, itemDuration.isFinite {
                    self.duration = itemDuration
                }
            }
        }
        cleanup.token = token
    }

    deinit {
        endTask?.cancel()
        playbackTask?.cancel()
        cleanup.cancel()
    }

    func configure(turns: [Turn], episodeID: String, urlProvider: @escaping (String, Int) async -> URL?) {
        pause()
        player.replaceCurrentItem(with: nil)
        loadedTurnID = nil
        currentTime = 0
        duration = 0
        self.turns = turns
        self.episodeID = episodeID
        self.urlProvider = urlProvider
        currentTurnID = turns.first?.id
        if let first = turns.first {
            duration = Double(first.durationMS) / 1000.0
        }
    }

    func select(_ turn: Turn, autoplay: Bool = false) {
        if currentTurnID != turn.id { pause() }
        currentTurnID = turn.id
        currentTime = 0
        duration = Double(turn.durationMS) / 1000.0
        guard autoplay else { return }
        playSelected()
    }

    func skip(seconds: Double) {
        let current = player.currentTime().seconds
        let base = current.isFinite ? current : currentTime
        let target = max(0, min(base + seconds, duration > 0 ? duration : 3600))
        player.seek(to: CMTime(seconds: target, preferredTimescale: 600))
    }

    var canSeek: Bool {
        loadedTurnID == currentTurnID && player.currentItem != nil && duration > 0
    }

    /// Absolute seeking for the expanded player's scrubber.
    func seek(to seconds: Double) {
        guard canSeek, seconds.isFinite else { return }
        let target = min(max(seconds, 0), duration)
        player.seek(to: CMTime(seconds: target, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
        currentTime = target
    }

    func toggle() {
        isPlaying ? pause() : playSelected()
    }

    func pause() {
        playbackTask?.cancel()
        player.pause()
        isPlaying = false
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    func next() {
        move(by: 1)
    }

    func previous() {
        move(by: -1)
    }

    private func move(by offset: Int) {
        guard !turns.isEmpty else { return }
        let current = turns.firstIndex { $0.id == currentTurnID } ?? 0
        let destination = min(max(current + offset, 0), turns.count - 1)
        guard destination != current else {
            if offset > 0 { pause() }
            return
        }
        let shouldPlay = isPlaying
        currentTurnID = turns[destination].id
        if shouldPlay { playSelected() }
    }

    func playSelected() {
        guard let turn = turns.first(where: { $0.id == currentTurnID }),
              let episodeID,
              let urlProvider else { return }
        try? AVAudioSession.sharedInstance().setActive(true)
        if loadedTurnID == turn.id {
            if player.currentTime() >= player.currentItem?.duration ?? .positiveInfinity {
                player.seek(to: .zero)
            }
            player.play()
            isPlaying = true
            updateNowPlaying(for: turn)
            return
        }
        playbackTask?.cancel()
        playbackTask = Task {
            guard let url = await urlProvider(episodeID, turn.index),
                  !Task.isCancelled,
                  currentTurnID == turn.id else { return }
            player.replaceCurrentItem(with: AVPlayerItem(url: url))
            loadedTurnID = turn.id
            player.play()
            isPlaying = true
            updateNowPlaying(for: turn)
        }
    }

    private func updateNowPlaying(for turn: Turn) {
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: turn.text,
            MPMediaItemPropertyArtist: turn.speaker
        ]
    }
}

private final class PlayerCleanup: @unchecked Sendable {
    let player: AVPlayer
    var token: Any?

    init(player: AVPlayer) {
        self.player = player
    }

    func cancel() {
        if let token {
            player.removeTimeObserver(token)
            self.token = nil
        }
    }
}
