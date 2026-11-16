import SwiftUI

/// Measured turn-audio peaks (flat placeholder until `TurnWaveform` finishes loading).
struct WaveformBars: View {
    var progress: Double
    var playbackTime: Double = 0
    var isPlaying: Bool = false
    var turnID: String = ""
    var audioURL: URL? = nil

    @State private var peaks: [Float]?

    var body: some View {
        GeometryReader { geometry in
            let count = max(1, Int(geometry.size.width / 4))
            let bars = peaks.map { TurnWaveform.downsample($0, to: count) }
                ?? Array(repeating: Float(0.12), count: count)
            HStack(spacing: 2) {
                ForEach(0..<count, id: \.self) { index in
                    Capsule()
                        .fill(Double(index) < boundedProgress * Double(count) ? Design.accent : Design.line)
                        .frame(height: max(3, geometry.size.height * CGFloat(max(bars[index], 0.08))))
                        .frame(maxWidth: .infinity)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .task(id: turnID) {
            peaks = TurnWaveform.peaks(turnID: turnID, url: audioURL)
            await TurnWaveform.load(turnID: turnID, url: audioURL)
            peaks = TurnWaveform.peaks(turnID: turnID, url: audioURL)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Turn playback progress")
        .accessibilityValue("\(Int(boundedProgress * 100)) percent")
    }

    private var boundedProgress: Double {
        progress.isFinite ? min(max(progress, 0), 1) : 0
    }
}
