import SwiftUI

struct SpectrogramBackdrop: View {
    var turnID: String
    var playbackTime: Double
    var isPlaying: Bool
    var style: Style = .backdrop
    var audioURL: URL? = nil

    enum Style { case backdrop, tentBright }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var sampleDate = Date()
    @State private var audio: TurnWaveform.AudioBuffer?

    private var seed: Double {
        let hash = turnID.utf8.reduce(UInt64(14_695_981_039_346_656_037)) {
            ($0 ^ UInt64($1)) &* 1_099_511_628_211
        }
        return Double(hash % 10_000) / 100
    }

    var body: some View {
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
        .background(style == .tentBright ? Color.black : Color(red: 0.015, green: 0.035, blue: 0.09))
        .overlay { if style == .backdrop { Design.playerShade } }
        .onChange(of: playbackTime) { _, _ in sampleDate = .now }
        .onChange(of: turnID) { _, _ in sampleDate = .now }
        .task(id: turnID) {
            guard style == .tentBright else { return }
            await TurnWaveform.load(turnID: turnID, url: audioURL)
            audio = TurnWaveform.audio(turnID: turnID)
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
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
                let spectrum = TurnWaveform.spectrogramColumn(audio: audio, at: columnTime)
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
