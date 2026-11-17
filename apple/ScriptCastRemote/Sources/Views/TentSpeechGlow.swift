import SwiftUI

/// Tent cover background: a deep-navy base with a heavily blurred glow that follows the
/// loudness of the speech at the playhead.
///
/// Deterministic: everything is a function of the turn's measured peak envelope, the
/// playback time and the turn id (for blob paths). The envelope is normalised per turn
/// and lifted with a gamma curve, so quiet recordings still move the whole screen.
struct TentSpeechGlow: View {
    var turnID: String
    var playbackTime: Double
    var duration: Double
    var isPlaying: Bool
    var audioURL: URL?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var envelope: [Float] = []
    @State private var sampleDate = Date()

    // Fixed palette: the tent viewer is always dark, whatever the app appearance.
    private static let baseTop = Color(red: 0.027, green: 0.043, blue: 0.086)      // #070B16
    private static let baseBottom = Color(red: 0.055, green: 0.110, blue: 0.231)   // #0E1C3B
    private static let glowColors: [Color] = [
        Color(red: 0.502, green: 0.659, blue: 1.000), // accent (dark) #80A8FF
        Color(red: 0.247, green: 0.816, blue: 1.000), // cyan #3FD0FF
        Color(red: 0.357, green: 0.486, blue: 1.000), // blue #5B7CFF
        Color(red: 0.608, green: 0.482, blue: 1.000), // violet #9B7BFF
    ]

    var body: some View {
        ZStack {
            LinearGradient(colors: [Self.baseTop, Self.baseBottom], startPoint: .top, endPoint: .bottom)
            TimelineView(.animation(
                minimumInterval: 1.0 / 30,
                paused: !isPlaying || reduceMotion || scenePhase != .active
            )) { timeline in
                // Interpolate between player time updates so motion stays smooth at 30 fps.
                let drift = isPlaying && !reduceMotion
                    ? min(max(timeline.date.timeIntervalSince(sampleDate), 0), 0.15)
                    : 0
                // Render the glow at quarter resolution and scale up: the result is
                // the same soft wash, at a fraction of the blur cost (smooth cover slides).
                GeometryReader { box in
                    glow(time: playbackTime + drift)
                        .frame(width: box.size.width / 4, height: box.size.height / 4)
                        .blur(radius: 10.5)
                        .scaleEffect(4, anchor: .topLeading)
                }
            }
            // Keep the text panel readable over the brightest glow.
            Color.black.opacity(0.22)
        }
        .drawingGroup()
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onChange(of: playbackTime) { _, _ in sampleDate = .now }
        .task(id: turnID) {
            envelope = []
            await TurnWaveform.load(turnID: turnID, url: audioURL)
            envelope = Self.normalised(TurnWaveform.peaks(turnID: turnID, url: audioURL) ?? [])
        }
    }

    private func glow(time: Double) -> some View {
        let envelope = envelope
        let duration = duration
        let seed = Self.seed(turnID)
        return Canvas { context, size in
            let now = Self.level(envelope, at: time, duration: duration)

            // 1. Breathing blobs: size and brightness follow the current loudness.
            let minSide = min(size.width, size.height)
            for (index, color) in Self.glowColors.enumerated() {
                let phase = seed + Double(index) * 1.7
                let speed = 0.11 + Double(index) * 0.035
                let cx = size.width * (0.5 + 0.34 * sin(time * speed + phase))
                let cy = size.height * (0.5 + 0.30 * cos(time * speed * 1.3 + phase * 0.8))
                let radius = minSide * (0.28 + 0.42 * now) * (1 + 0.12 * Double(index % 2))
                let rect = CGRect(x: cx - radius, y: cy - radius, width: radius * 2, height: radius * 2)
                context.fill(Path(ellipseIn: rect), with: .color(color.opacity(0.22 + 0.55 * now)))
            }

            // 2. Full-height envelope band: past on the left, the playhead in the
            //    middle, upcoming speech on the right. Mirrored around the centre line.
            let columns = 22
            let cell = size.width / CGFloat(columns)
            for column in 0..<columns {
                let offset = Double(column - columns / 2) * 0.09
                let value = Self.level(envelope, at: time + offset, duration: duration)
                let height = size.height * (0.18 + 0.78 * value)
                let rect = CGRect(
                    x: CGFloat(column) * cell + cell * 0.1,
                    y: (size.height - height) / 2,
                    width: cell * 0.8,
                    height: height
                )
                let color = Self.glowColors[column % Self.glowColors.count]
                context.fill(
                    Path(roundedRect: rect, cornerRadius: cell * 0.4),
                    with: .color(color.opacity(0.18 + 0.62 * value))
                )
            }
        }
    }

    /// Loudness 0…1 at `time`: the max over a ±60 ms window of the normalised envelope.
    private static func level(_ envelope: [Float], at time: Double, duration: Double) -> Double {
        guard !envelope.isEmpty, duration > 0 else { return 0.15 }
        let clamped = min(max(time, 0), duration)
        let position = clamped / duration * Double(envelope.count - 1)
        let window = max(1, Int(0.06 / duration * Double(envelope.count)))
        let center = Int(position.rounded())
        let lower = max(0, center - window)
        let upper = min(envelope.count - 1, center + window)
        guard lower <= upper else { return 0.15 }
        return Double(envelope[lower...upper].max() ?? 0)
    }

    /// Divide by the turn's own maximum and lift with a 0.6 gamma, so speech at any
    /// recording level spans the full range.
    private static func normalised(_ peaks: [Float]) -> [Float] {
        guard let maximum = peaks.max(), maximum > 0 else { return peaks }
        return peaks.map { powf(max($0, 0) / maximum, 0.6) }
    }

    /// Stable per-turn phase so each turn's blobs follow their own (repeatable) paths.
    private static func seed(_ turnID: String) -> Double {
        var hash: UInt64 = 1469598103934665603
        for byte in turnID.utf8 {
            hash = (hash ^ UInt64(byte)) &* 1099511628211
        }
        return Double(hash % 6283) / 1000
    }
}
