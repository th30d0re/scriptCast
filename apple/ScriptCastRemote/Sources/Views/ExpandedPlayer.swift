import SwiftUI

struct ExpandedPlayer: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ScaledMetric(relativeTo: .largeTitle) private var regularType: CGFloat = 40
    @ScaledMetric(relativeTo: .largeTitle) private var compactType: CGFloat = 32
    @State private var scrubTime = 0.0
    @State private var isScrubbing = false
    @State private var peaks: [Float]?

    private var currentTurnAudioURL: URL? {
        guard let id = player.currentTurnID,
              let turn = model.turns.first(where: { $0.id == id }) else { return nil }
        return audioURL(for: turn)
    }
    /// Defer ViewThatFits until the zoom transition has settled.
    @State private var allowFitSizing = false
    /// Interactive drag-down-to-close offset (the cover itself has no swipe dismiss).
    @State private var dragOffset: CGFloat = 0

    private var currentIndex: Int? {
        model.turns.firstIndex { $0.id == player.currentTurnID }
    }

    var body: some View {
        NavigationStack {
            GeometryReader { geometry in
                if let index = currentIndex {
                    let turn = model.turns[index]
                    let landscape = geometry.size.width > geometry.size.height
                    let duo = DeviceKind.isDuo
                    VStack(spacing: 0) {
                        Button { dismiss() } label: {
                            Capsule().fill(.white.opacity(0.55))
                                .frame(width: 40, height: 5)
                                .frame(maxWidth: .infinity, minHeight: duo && landscape ? 24 : 40)
                                .contentShape(Rectangle())
                        }
                        .accessibilityLabel("Collapse player")
                        .buttonStyle(.plain)
                        // Drag the grabber down to close; the whole player follows the finger.
                        .highPriorityGesture(
                            DragGesture(minimumDistance: 4)
                                .onChanged { value in dragOffset = max(0, value.translation.height) }
                                .onEnded { value in
                                    if value.translation.height > 120 || value.predictedEndTranslation.height > 320 {
                                        dismiss()
                                    } else {
                                        withAnimation(.snappy) { dragOffset = 0 }
                                    }
                                }
                        )

                        // One page scroll on every platform: full text, continuous follow.
                        ipadOrLandscapeReading(turn: turn, index: index, geometry: geometry, landscape: landscape)

                        if duo && !landscape {
                            duoFoldedWaveform
                        } else if duo && landscape {
                            duoLandscapeTransport
                        } else {
                            transportArea(landscape: landscape)
                        }
                    }
                    .padding(.horizontal, duo && landscape ? 16 : 0)
                    .task(id: turn.id) {
                        // Peaks from cache (or decode off-main via TurnWaveform.load).
                        let url = audioURL(for: turn)
                        peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
                        await TurnWaveform.load(turnID: turn.id, url: url)
                        peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
                    }
                } else {
                    ContentUnavailableView("Choose a turn", systemImage: "waveform")
                }
            }
            .background {
                // Same speech-driven glow as the tent viewer, on every platform.
                TentSpeechGlow(
                    turnID: player.currentTurnID ?? "",
                    playbackTime: player.currentTime,
                    duration: player.duration,
                    isPlaying: player.isPlaying,
                    audioURL: currentTurnAudioURL
                )
                .ignoresSafeArea()
            }
            .toolbar {
                if DeviceKind.isDuo {
                    DuoFullPlaybackToolbar()
                }
            }
            .toolbar(.hidden, for: .navigationBar)
        }
        .offset(y: dragOffset)
        // Scope dark styling to this cover only — never preferredColorScheme (window flash).
        .environment(\.colorScheme, .dark)
        .foregroundStyle(Design.ink)
        .tint(Design.accent)
        .accessibilityAction(.escape) { dismiss() }
        .task {
            // Let the zoom settle before ViewThatFits measures multiple font sizes.
            try? await Task.sleep(for: .milliseconds(280))
            guard !Task.isCancelled else { return }
            allowFitSizing = true
        }
    }

    /// ViewThatFits steps through `sizes` so the whole current turn fits without clipping.
    /// During the open zoom, render a single mid size; fit after `allowFitSizing`.
    /// Last resort: scrollable block at the minimum size (never clip a line in half).
    @ViewBuilder
    private func fittedCurrentTurn(text: String, audioStale: Bool, sizes: [CGFloat]) -> some View {
        let sizes = sizes.isEmpty ? [20.0] : sizes
        let interim = sizes[sizes.count / 2]
        if allowFitSizing {
            ViewThatFits(in: .vertical) {
                ForEach(Array(sizes.enumerated()), id: \.offset) { _, size in
                    ReadingView(
                        text: text,
                        progress: displayedProgress,
                        nextSpeaker: nil,
                        readingFont: .custom("OpenDyslexicThree-Bold", fixedSize: size),
                        audioStale: audioStale
                    )
                    .fixedSize(horizontal: false, vertical: true)
                }
                ScrollView {
                    ReadingView(
                        text: text,
                        progress: displayedProgress,
                        nextSpeaker: nil,
                        readingFont: .custom("OpenDyslexicThree-Bold", fixedSize: sizes.last ?? 20),
                        audioStale: audioStale
                    )
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
        } else {
            ReadingView(
                text: text,
                progress: displayedProgress,
                nextSpeaker: nil,
                readingFont: .custom("OpenDyslexicThree-Bold", fixedSize: interim),
                audioStale: audioStale
            )
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// iPad expanded: fit 44→28; if still too tall, the block scrolls at 28.
    private func ipadExpandedReading(
        turn: Turn,
        index: Int,
        geometry: GeometryProxy,
        landscape: Bool
    ) -> some View {
        let available = max(160, geometry.size.height - (landscape ? 200 : 280))
        let turnText = model.displayText(for: turn).isEmpty ? "Loading turn text…" : model.displayText(for: turn)
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: Design.Spacing.extraLarge) {
                    if index > 0 { contextTurn(model.turns[index - 1], previous: true) }

                    VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                        turnLabel(turn)
                        if model.isAudioStale(for: turn) {
                            Text("Audio is from an older script")
                                .font(.scriptCast(.caption, weight: .semibold))
                                .foregroundStyle(Design.accent)
                        }
                        fittedCurrentTurn(
                            text: turnText,
                            audioStale: model.isAudioStale(for: turn),
                            sizes: [44, 40, 36, 32, 28]
                        )
                        .frame(maxWidth: .infinity, maxHeight: available * 0.7, alignment: .topLeading)
                    }
                    .id(turn.id)

                    ForEach(Array(model.turns.dropFirst(index + 1).prefix(2))) { nextTurn in
                        contextTurn(nextTurn, previous: false)
                    }
                }
                .frame(maxWidth: 900, alignment: .leading)
                .padding(.horizontal, Design.Spacing.extraLarge)
                .padding(.bottom, Design.Spacing.extraLarge)
                .frame(maxWidth: .infinity)
            }
            .onChange(of: player.currentTurnID) { _, newID in
                guard let newID else { return }
                withAnimation(reduceMotion ? nil : .easeInOut) {
                    proxy.scrollTo(newID, anchor: UnitPoint(x: 0, y: 0.2))
                }
            }
            .task(id: turn.id) {
                isScrubbing = false
                let nearby = model.turns[max(0, index - 1)..<min(model.turns.count, index + 3)]
                for nearbyTurn in nearby {
                    guard !Task.isCancelled else { return }
                    await model.loadTurnTextIfNeeded(for: nearbyTurn)
                }
                proxy.scrollTo(turn.id, anchor: UnitPoint(x: 0, y: 0.2))
            }
        }
    }

    /// Duo (every pose): the whole episode as one page, continuously following the playhead.
    private func ipadOrLandscapeReading(
        turn: Turn,
        index: Int,
        geometry: GeometryProxy,
        landscape: Bool
    ) -> some View {
        DuoReadingScroll(
            currentTurnID: turn.id,
            progress: displayedProgress,
            fontSize: geometry.size.width < 600 ? 28 : (geometry.size.width < 900 ? compactType : regularType),
            horizontalPadding: DeviceKind.isDuo && landscape ? 0 : (geometry.size.width < 600 ? Design.Spacing.regular : Design.Spacing.extraLarge)
        )
        .task(id: turn.id) {
            isScrubbing = false
            let nearby = model.turns[max(0, index - 1)..<min(model.turns.count, index + 3)]
            for nearbyTurn in nearby {
                guard !Task.isCancelled else { return }
                await model.loadTurnTextIfNeeded(for: nearbyTurn)
            }
        }
    }

    private static let playheadID = "expandedPlayhead"

    /// Coarse playhead position (1/40ths of the turn) so scrolling happens about once per
    /// line rather than every frame.
    private var playheadStep: String {
        "\(player.currentTurnID ?? "")-\(Int(displayedProgress * 40))"
    }

    /// Invisible marker at the playhead's height in the current turn's text. Reading is
    /// close to linear in the text, so progress × height lands on the highlighted line.
    private var playheadAnchor: some View {
        GeometryReader { box in
            VStack(spacing: 0) {
                Color.clear.frame(height: max(0, box.size.height * min(max(displayedProgress, 0), 1)))
                Color.clear.frame(height: 1).id(Self.playheadID)
                Spacer(minLength: 0)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// Waveform at the very bottom through the safe area (Duo folded portrait).
    private var duoFoldedWaveform: some View {
        WaveformScrubber(
            peaks: peaks,
            progress: displayedProgress,
            duration: player.duration,
            canSeek: player.canSeek,
            onSeek: { seconds in
                scrubTime = seconds
                isScrubbing = true
                player.seek(to: seconds)
                isScrubbing = false
            }
        )
        .frame(height: 56)
        .padding(.horizontal, Design.Spacing.regular)
        .padding(.top, Design.Spacing.small)
        .disabled(!player.canSeek)
        .ignoresSafeArea(edges: .bottom)
    }

    /// Duo landscape: waveform + times; transport lives in the system bar.
    private var duoLandscapeTransport: some View {
        waveformBlock
            .padding(.top, Design.Spacing.small)
            .padding(.bottom, Design.Spacing.extraLarge)
            .frame(maxWidth: 720)
            .frame(maxWidth: .infinity)
    }

    private var displayedProgress: Double {
        isScrubbing && player.duration > 0 ? scrubTime / player.duration : player.progress
    }

    private func audioURL(for turn: Turn) -> URL? {
        guard let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else { return nil }
        return model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
    }

    private func turnLabel(_ turn: Turn) -> some View {
        HStack(spacing: Design.Spacing.small) {
            SpeakerChip(speaker: turn.speaker)
            Text(String(format: "%03d", turn.index))
                .font(.scriptCast(.caption, weight: .semibold))
                .foregroundStyle(Design.secondary)
        }
    }

    private func contextTurn(_ turn: Turn, previous: Bool, fullText: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: Design.Spacing.small) {
            turnLabel(turn)
            Text(model.displayText(for: turn).isEmpty ? "Loading turn text…" : model.displayText(for: turn))
                .font(.scriptCast(.title3, weight: .semibold))
                .lineLimit(fullText ? nil : 2)
                .fixedSize(horizontal: false, vertical: fullText)
        }
        .foregroundStyle(Design.secondary)
        .opacity(previous ? 0.48 : 0.62)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(previous ? "Previous turn" : "Upcoming turn"), \(turn.speaker). \(model.displayText(for: turn))")
    }

    /// Real-waveform scrubber; landscape puts transport on the right (iPad path).
    private func transportArea(landscape: Bool) -> some View {
        Group {
            if landscape {
                HStack(alignment: .center, spacing: Design.Spacing.large) {
                    waveformBlock
                        .frame(maxWidth: .infinity)
                    transportButtons
                }
            } else {
                VStack(spacing: Design.Spacing.small) {
                    waveformBlock
                    transportButtons
                }
            }
        }
        .padding(.horizontal, Design.Spacing.extraLarge)
        .padding(.bottom, Design.Spacing.large)
        .frame(maxWidth: 720)
        .frame(maxWidth: .infinity)
    }

    private var waveformBlock: some View {
        VStack(spacing: Design.Spacing.small) {
            WaveformScrubber(
                peaks: peaks,
                progress: displayedProgress,
                duration: player.duration,
                canSeek: player.canSeek,
                onSeek: { seconds in
                    scrubTime = seconds
                    isScrubbing = true
                    player.seek(to: seconds)
                    isScrubbing = false
                }
            )
            .frame(height: 64)
            .disabled(!player.canSeek)

            HStack {
                Text(timeLabel(isScrubbing ? scrubTime : player.currentTime))
                Spacer()
                Text("−" + timeLabel(max(0, player.duration - (isScrubbing ? scrubTime : player.currentTime))))
            }
            .font(.scriptCast(.caption))
            .foregroundStyle(Design.secondary)
            .monospacedDigit()
            .accessibilityHidden(true)
        }
    }

    private var transportButtons: some View {
        HStack(spacing: Design.Spacing.large) {
            transportButton("Previous turn", "backward.end.fill", disabled: currentIndex == nil || currentIndex == 0) {
                player.previous()
            }
            transportButton("Skip back 15 seconds", "15.arrow.trianglehead.counterclockwise") {
                player.skip(seconds: -15)
            }
            Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") {
                player.toggle()
            }
            .labelStyle(.iconOnly)
            .font(.title2)
            .foregroundStyle(Design.accent)
            .frame(width: 64, height: 64)
            .background(.white, in: Circle())
            .buttonStyle(.plain)
            .keyboardShortcut(.space, modifiers: [])
            transportButton("Skip forward 15 seconds", "15.arrow.trianglehead.clockwise") {
                player.skip(seconds: 15)
            }
            transportButton("Next turn", "forward.end.fill", disabled: currentIndex == nil || currentIndex == model.turns.count - 1) {
                player.next()
            }
        }
        .frame(maxWidth: .infinity)
    }

    private func transportButton(
        _ title: String,
        _ image: String,
        disabled: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(title, systemImage: image, action: action)
            .labelStyle(.iconOnly)
            .font(.title3)
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Circle())
            .buttonStyle(.plain)
            .disabled(disabled)
    }

    private func timeLabel(_ seconds: Double) -> String {
        let value = seconds.isFinite ? Int(max(0, seconds)) : 0
        return "\(value / 60):\(String(format: "%02d", value % 60))"
    }
}


/// The Duo reading page: every turn at one font size, scrolled continuously so the line
/// being read glides toward a fixed reading line.
///
/// Each display frame the page moves a fraction of the remaining distance between the
/// playhead marker and the reading line (exponential smoothing, ~0.6 s time constant), with
/// a speed cap. The playhead itself only updates a few times a second and jumps a line at a
/// time; the smoothing turns those steps into one continuous, gently varying glide. A
/// finger on the page pauses following; it resumes once the page comes to rest.
private struct DuoReadingScroll: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var currentTurnID: String
    var progress: Double
    var fontSize: CGFloat
    var horizontalPadding: CGFloat

    @State private var markerY: CGFloat?

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Design.Spacing.extraLarge) {
                ForEach(model.turns) { row in
                    readingRow(row, isCurrent: row.id == currentTurnID)
                        .id(row.id)
                }
            }
            .frame(maxWidth: 900, alignment: .leading)
            .padding(.horizontal, horizontalPadding)
            .padding(.vertical, Design.Spacing.extraLarge)
            .frame(maxWidth: .infinity)
        }
        .followsPlayhead(markerY: $markerY, isActive: player.isPlaying)
        .defaultScrollAnchor(.top)
    }

    @ViewBuilder
    private func readingRow(_ row: Turn, isCurrent: Bool) -> some View {
        let shown = model.displayText(for: row)
        let text = shown.isEmpty ? "Loading turn text…" : shown
        let font = Font.custom("OpenDyslexicThree-Bold", fixedSize: fontSize)
        VStack(alignment: .leading, spacing: Design.Spacing.medium) {
            HStack(spacing: Design.Spacing.small) {
                SpeakerChip(speaker: row.speaker)
                Text(String(format: "%03d", row.index))
                    .font(.scriptCast(.caption, weight: .semibold))
                    .foregroundStyle(Design.secondary)
            }
            if isCurrent {
                if model.isAudioStale(for: row) {
                    Text("Audio is from an older script")
                        .font(.scriptCast(.caption, weight: .semibold))
                        .foregroundStyle(Design.accent)
                }
                ReadingView(
                    text: text,
                    progress: progress,
                    nextSpeaker: nil,
                    readingFont: font,
                    audioStale: model.isAudioStale(for: row)
                )
                .fixedSize(horizontal: false, vertical: true)
                .playheadMarker(progress: progress, markerY: $markerY)
            } else {
                Text(text)
                    .font(font)
                    .lineSpacing(Design.Spacing.small)
                    .foregroundStyle(Design.secondary)
                    .opacity(0.55)
                    .fixedSize(horizontal: false, vertical: true)
                    .contentShape(Rectangle())
                    .onTapGesture { player.select(row, autoplay: true) }
            }
        }
        .task { await model.loadTurnTextIfNeeded(for: row) }
    }
}
