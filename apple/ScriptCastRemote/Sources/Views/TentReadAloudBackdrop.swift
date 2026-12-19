import SwiftUI

/// Duplex-style blurred FFT glow for the tent cover viewer.
/// Values copied from Duplex `SpectrogramView` / `ReadAloudBackdrop`:
/// blur radius 18, black overlay 0.38, cell opacity `0.18 + 0.7 * value`,
/// noise floor `> 0.12`, peak threshold `> 0.85`, `fillsWidth`-style columns.
struct TentReadAloudBackdrop: View {
    var turnID: String
    var playbackTime: Double
    var isPlaying: Bool
    var audioURL: URL?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var sampleDate = Date()
    @State private var audio: TurnWaveform.AudioBuffer?

    var body: some View {
        ZStack {
            Design.canvas
            TimelineView(.animation(
                minimumInterval: 1.0 / 20,
                paused: !isPlaying || reduceMotion || scenePhase != .active
            )) { timeline in
                let interpolation = isPlaying && !reduceMotion
                    ? min(max(timeline.date.timeIntervalSince(sampleDate), 0), 0.1)
                    : 0
                let time = reduceMotion ? 0 : playbackTime + interpolation
                spectrogramCanvas(time: time)
                    .blur(radius: 18)
            }
            // Duplex ReadAloudBackdrop overlay.
            Color.black.opacity(0.38)
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onChange(of: playbackTime) { _, _ in sampleDate = .now }
        .onChange(of: turnID) { _, _ in sampleDate = .now }
        .task(id: turnID) {
            await TurnWaveform.load(turnID: turnID, url: audioURL)
            audio = TurnWaveform.audio(turnID: turnID)
        }
    }

    private func spectrogramCanvas(time: Double) -> some View {
        Canvas { context, size in
            let bins = TurnWaveform.spectrogramBins
            let columns = 48
            // fillsWidth: cell spans the view width over the column count.
            let cell = size.width / CGFloat(max(1, columns))
            let rowHeight = size.height / CGFloat(bins)
            let scroll = time * 12
            let startColumn = floor(scroll)
            let fraction = scroll - startColumn

            for column in 0..<columns {
                let columnTime = max(0, (startColumn + Double(column)) / 12)
                let spectrum: [Float]
                if let audio {
                    spectrum = TurnWaveform.spectrogramColumn(
                        turnID: turnID,
                        audio: audio,
                        at: columnTime
                    )
                } else {
                    spectrum = Self.ambientColumn(column: Int(startColumn) + column, bins: bins)
                }
                let x = (CGFloat(column) - CGFloat(fraction)) * cell
                guard x > -cell, x < size.width + cell else { continue }
                for frequency in 0..<min(bins, spectrum.count) {
                    let value = CGFloat(spectrum[frequency])
                    guard value > 0.12 else { continue }
                    let y = size.height - CGFloat(frequency + 1) * rowHeight
                    // Palette: Design accent / spectrogramPeak (not Duplex magenta).
                    let color: Color = value > 0.85 ? Design.spectrogramPeak : Design.accent
                    context.fill(
                        Path(CGRect(x: x, y: y, width: max(1, cell - 1), height: max(1, rowHeight - 1))),
                        with: .color(color.opacity(0.18 + 0.7 * value))
                    )
                }
            }
        }
    }

    /// Soft ambient floor when WAV/FFT is not ready yet (Duplex `noiseFloorIfEmpty`).
    private static func ambientColumn(column: Int, bins: Int) -> [Float] {
        (0..<bins).map { row in
            let decay = max(0.0, 1.0 - Float(row) / Float(bins))
            let noise = Float((column * 17 + row * 31) % 100) / 450.0
            return noise * decay
        }
    }
}
