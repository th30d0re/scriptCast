import AVFoundation
import Foundation
import MediaPlayer

@MainActor
final class TurnPlayer: ObservableObject {
    @Published private(set) var isPlaying = false
    @Published private(set) var currentTurnID: String?
    @Published var autoAdvance = true

    private let player = AVPlayer()
    private var turns: [Turn] = []
    private var episodeID: String?
    private var urlProvider: ((String, Int) async -> URL?)?
    private var endTask: Task<Void, Never>?
    private var loadedTurnID: String?
    private var playbackTask: Task<Void, Never>?

    init() {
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
    }

    deinit {
        endTask?.cancel()
        playbackTask?.cancel()
    }

    func configure(turns: [Turn], episodeID: String, urlProvider: @escaping (String, Int) async -> URL?) {
        pause()
        player.replaceCurrentItem(with: nil)
        loadedTurnID = nil
        self.turns = turns
        self.episodeID = episodeID
        self.urlProvider = urlProvider
        currentTurnID = turns.first?.id
    }

    func select(_ turn: Turn, autoplay: Bool = false) {
        if currentTurnID != turn.id { pause() }
        currentTurnID = turn.id
        guard autoplay else { return }
        playSelected()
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
