import SwiftUI

struct SpectrogramBackdrop: View {
    var turnID: String
    var playbackTime: Double
    var isPlaying: Bool
    var style: Style = .backdrop
    var audioURL: URL? = nil
    /// When true (expanded player), show a plain dark gradient first and fade the
    /// spectrogram in after the zoom transition (~0.25 s).
    var deferSpectrogramReveal = false

    enum Style { case backdrop, tentBright }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var sampleDate = Date()
    @State private var audio: TurnWaveform.AudioBuffer?
    @State private var showSpectrogram = false
    @State private var spectrogramTurnID = ""

    private var seed: Double {
        let hash = turnID.utf8.reduce(UInt64(14_695_981_039_346_656_037)) {
            ($0 ^ UInt64($1)) &* 1_099_511_628_211
        }
        return Double(hash % 10_000) / 100
    }

    private var plainDarkGradient: some View {
        LinearGradient(
            colors: [
                Color(red: 0.02, green: 0.05, blue: 0.12),
                Color(red: 0.01, green: 0.02, blue: 0.06),
                Color.black
            ],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
    }

    var body: some View {
        ZStack {
            if style == .backdrop {
                plainDarkGradient
            } else {
                Color.black
            }

            if showSpectrogram || !deferSpectrogramReveal {
                spectrogramLayer
                    .transition(.opacity)
            }
        }
        .background(style == .tentBright ? Color.black : Color(red: 0.015, green: 0.035, blue: 0.09))
        .overlay { if style == .backdrop { Design.playerShade } }
        .onChange(of: playbackTime) { _, _ in sampleDate = .now }
        .onChange(of: turnID) { _, _ in
            sampleDate = .now
            if deferSpectrogramReveal {
                showSpectrogram = false
            }
        }
        .task(id: turnID) {
            if style == .tentBright {
                // Decode + FFT strip off the main actor (TurnWaveform.load uses Task.detached).
                await TurnWaveform.load(turnID: turnID, url: audioURL)
                audio = TurnWaveform.audio(turnID: turnID)
                spectrogramTurnID = turnID
            }
            if deferSpectrogramReveal {
                try? await Task.sleep(for: .milliseconds(250))
                guard !Task.isCancelled else { return }
                withAnimation(reduceMotion ? nil : .easeIn(duration: 0.25)) {
                    showSpectrogram = true
                }
            } else {
                showSpectrogram = true
            }
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }

    @ViewBuilder
    private var spectrogramLayer: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20, paused: !isPlaying || reduceMotion || scenePhase != .active)) { timeline in
            let interpolation = isPlaying && !reduceMotion ? min(max(timeline.date.timeIntervalSince(sampleDate), 0), 0.1) : 0
            let time = reduceMotion ? 0 : playbackTime + interpolation
            if style == .tentBright, let audio {
                measuredGrid(time: time, audio: audio)
            } else {
                // Seeded visualization fallback for the blurred player backdrop.
                cellGrid(time: time, turnSeed: seed)
                    .blur(radius: style == .tentBright ? 0 : 18)
                    .overlay {
                        if style == .backdrop {
                            cellGrid(time: time, turnSeed: seed)
                                .opacity(0.18)
                        }
                    }
            }
        }
    }

    /// Unblurred high-contrast spectrogram from the turn WAV (tent surface light).
    private func measuredGrid(time: Double, audio: TurnWaveform.AudioBuffer) -> some View {
        Canvas { context, size in
            let cellStep = 7.0
            let columns = Int(ceil(size.width / cellStep)) + 1
            let bins = TurnWaveform.spectrogramBins
            let scroll = time * 12
            let startColumn = floor(scroll)
            let fraction = scroll - startColumn
            for column in 0...columns {
                let columnTime = max(0, (startColumn + Double(column)) / 12)
                // Prefer per-turn FFT strip (built off the main thread during load).
                let spectrum = TurnWaveform.spectrogramColumn(
                    turnID: spectrogramTurnID,
                    audio: audio,
                    at: columnTime
                )
                for frequency in 0..<min(bins, Int(ceil(size.height / cellStep))) {
                    let value = Double(spectrum[min(frequency, spectrum.count - 1)])
                    guard value > 0.08 else { continue }
                    let rect = CGRect(
                        x: (Double(column) - fraction) * cellStep,
                        y: size.height - Double(frequency + 1) * cellStep,
                        width: 6,
                        height: 6
                    )
                    let color: Color = value > 0.85 ? .white : Design.accent
                    context.fill(Path(rect), with: .color(color.opacity(0.55 + 0.45 * value)))
                }
            }
        }
    }

    private func cellGrid(time: Double, turnSeed: Double) -> some View {
        Canvas { context, size in
            let cellStep = 7.0
            let columns = Int(ceil(size.width / cellStep)) + 1
            let frequencies = Int(ceil(size.height / cellStep))
            let offset = time * 8
            let startColumn = floor(offset)
            let fraction = offset - startColumn
            for column in 0...columns {
                for frequency in 0..<frequencies {
                    let t = startColumn + Double(column)
                    let f = Double(frequency)
                    let noise = abs(sin(t * 12.9898 + f * 78.233 + turnSeed) * 43_758.5453).truncatingRemainder(dividingBy: 1)
                    let band = 0.5 + 0.5 * sin(t * 0.18 + f * 0.45 + turnSeed)
                    let value = noise * band
                    guard value > 0.12 else { continue }
                    let rect = CGRect(
                        x: (Double(column) - fraction) * cellStep,
                        y: size.height - Double(frequency + 1) * cellStep,
                        width: 6,
                        height: 6
                    )
                    let color = value > 0.85 ? Design.spectrogramPeak : Design.accent
                    let opacity = style == .tentBright ? 1 : 0.18 + 0.7 * value
                    context.fill(Path(rect), with: .color(color.opacity(opacity)))
                }
            }
        }
    }
}
