import Accelerate
import AVFoundation
import Foundation
import SwiftUI

/// Downloads turn WAV once, reduces samples to peak bars, caches per turn id.
enum TurnWaveform {
    private static let cache = Cache()
    private static let maxCachedPeaks = 512
    static let spectrogramBins = 64

    struct AudioBuffer: Sendable {
        var samples: [Float]
        var sampleRate: Double
    }

    /// High-resolution peaks for `turnID`, or nil until the download/decode finishes.
    @MainActor
    static func peaks(turnID: String, url: URL?) -> [Float]? {
        cache.peaks[turnID]
    }

    /// Mono PCM samples for spectrogram / FFT, once the WAV is cached.
    @MainActor
    static func audio(turnID: String) -> AudioBuffer? {
        cache.audio[turnID]
    }

    /// Kick off (or reuse) a download+decode for this turn. Safe to call repeatedly.
    @MainActor
    static func load(turnID: String, url: URL?) async {
        guard !turnID.isEmpty, let url else { return }
        if cache.peaks[turnID] != nil, cache.audio[turnID] != nil { return }
        if let existing = cache.tasks[turnID] {
            await existing.value
            return
        }
        let task = Task { @MainActor in
            do {
                let fileURL = try await download(url: url, turnID: turnID)
                let decoded = try await Task.detached(priority: .utility) {
                    let decoded = try Self.decode(fileURL: fileURL, peakCount: maxCachedPeaks)
                    // FFT strip off the main thread, cached per turn.
                    let strip = Self.precomputeSpectrogramStrip(audio: decoded.audio)
                    return (decoded, strip)
                }.value
                cache.peaks[turnID] = decoded.0.peaks
                cache.audio[turnID] = decoded.0.audio
                cache.spectrogramStrips[turnID] = decoded.1
            } catch {
                // Leave cache empty; views keep the flat placeholder.
            }
            cache.tasks[turnID] = nil
        }
        cache.tasks[turnID] = task
        await task.value
    }

    /// Magnitude spectrum (~64 bins) for the window at `time` seconds. Values 0…1.
    /// Prefers the per-turn strip computed off the main thread during `load`.
    @MainActor
    static func spectrogramColumn(turnID: String, audio: AudioBuffer, at time: Double) -> [Float] {
        if let strip = cache.spectrogramStrips[turnID], !strip.isEmpty {
            let index = max(0, min(strip.count - 1, Int((time * spectrogramColumnRate).rounded(.down))))
            return strip[index]
        }
        return computeSpectrogramColumn(audio: audio, at: time)
    }

    /// Magnitude spectrum (~64 bins) for the window at `time` seconds. Values 0…1.
    nonisolated static func spectrogramColumn(audio: AudioBuffer, at time: Double) -> [Float] {
        computeSpectrogramColumn(audio: audio, at: time)
    }

    private static let spectrogramColumnRate: Double = 12

    /// Precompute ~12 columns/sec off the main thread when a turn WAV is decoded.
    nonisolated private static func precomputeSpectrogramStrip(audio: AudioBuffer) -> [[Float]] {
        guard audio.sampleRate > 0, !audio.samples.isEmpty else { return [] }
        let duration = Double(audio.samples.count) / audio.sampleRate
        let count = max(1, Int(ceil(duration * spectrogramColumnRate)) + 1)
        var strip: [[Float]] = []
        strip.reserveCapacity(count)
        for index in 0..<count {
            strip.append(computeSpectrogramColumn(audio: audio, at: Double(index) / spectrogramColumnRate))
        }
        return strip
    }

    nonisolated private static func computeSpectrogramColumn(audio: AudioBuffer, at time: Double) -> [Float] {
        let binCount = spectrogramBins
        let fftSize = binCount * 2
        guard audio.sampleRate > 0, !audio.samples.isEmpty else {
            return Array(repeating: 0, count: binCount)
        }
        let start = max(0, Int(time * audio.sampleRate))
        var window = [Float](repeating: 0, count: fftSize)
        for i in 0..<fftSize {
            let index = start + i
            if index < audio.samples.count {
                let hann = 0.5 - 0.5 * cos(2 * Float.pi * Float(i) / Float(fftSize - 1))
                window[i] = audio.samples[index] * hann
            }
        }
        var realp = [Float](repeating: 0, count: binCount)
        var imagp = [Float](repeating: 0, count: binCount)
        let log2n = vDSP_Length(log2(Float(fftSize)))
        guard let setup = vDSP_create_fftsetup(log2n, FFTRadix(kFFTRadix2)) else {
            return Array(repeating: 0, count: binCount)
        }
        defer { vDSP_destroy_fftsetup(setup) }
        realp.withUnsafeMutableBufferPointer { realBuf in
            imagp.withUnsafeMutableBufferPointer { imagBuf in
                var split = DSPSplitComplex(realp: realBuf.baseAddress!, imagp: imagBuf.baseAddress!)
                window.withUnsafeBufferPointer { input in
                    input.baseAddress!.withMemoryRebound(to: DSPComplex.self, capacity: binCount) { complex in
                        vDSP_ctoz(complex, 2, &split, 1, vDSP_Length(binCount))
                    }
                }
                vDSP_fft_zrip(setup, &split, 1, log2n, FFTDirection(kFFTDirection_Forward))
                vDSP_zvmags(&split, 1, realBuf.baseAddress!, 1, vDSP_Length(binCount))
            }
        }
        var maxMag: Float = 0
        vDSP_maxv(realp, 1, &maxMag, vDSP_Length(binCount))
        if maxMag > 0 {
            var scale = 1 / maxMag
            vDSP_vsmul(realp, 1, &scale, &realp, 1, vDSP_Length(binCount))
        }
        return realp
    }

    /// Downsample cached peaks to `count` bars (max absolute sample per bucket).
    static func downsample(_ peaks: [Float], to count: Int) -> [Float] {
        guard count > 0 else { return [] }
        guard !peaks.isEmpty else { return Array(repeating: 0, count: count) }
        if peaks.count == count { return peaks }
        var result = [Float](repeating: 0, count: count)
        let step = Double(peaks.count) / Double(count)
        for index in 0..<count {
            let start = Int(Double(index) * step)
            let end = min(peaks.count, Int(Double(index + 1) * step))
            var peak: Float = 0
            for sample in peaks[start..<max(start + 1, end)] {
                peak = max(peak, sample)
            }
            result[index] = peak
        }
        return result
    }

    private static func download(url: URL, turnID: String) async throws -> URL {
        let directory = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first!
            .appendingPathComponent("TurnWaveforms", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let safeID = turnID.map { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" ? $0 : "-" }
        let destination = directory.appendingPathComponent("\(String(safeID)).wav")
        if FileManager.default.fileExists(atPath: destination.path) {
            return destination
        }
        let (temp, response) = try await URLSession.shared.download(from: url)
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            throw URLError(.badServerResponse)
        }
        if FileManager.default.fileExists(atPath: destination.path) {
            try FileManager.default.removeItem(at: destination)
        }
        try FileManager.default.moveItem(at: temp, to: destination)
        return destination
    }

    private struct Decoded: Sendable {
        var peaks: [Float]
        var audio: AudioBuffer
    }

    nonisolated private static func decode(fileURL: URL, peakCount: Int) throws -> Decoded {
        let file = try AVAudioFile(forReading: fileURL)
        let format = file.processingFormat
        let frameCount = AVAudioFrameCount(file.length)
        guard frameCount > 0, peakCount > 0,
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frameCount) else {
            return Decoded(
                peaks: Array(repeating: 0.15, count: peakCount),
                audio: AudioBuffer(samples: [], sampleRate: format.sampleRate)
            )
        }
        try file.read(into: buffer)
        let channels = Int(format.channelCount)
        guard channels > 0, let channelsData = buffer.floatChannelData else {
            return Decoded(
                peaks: Array(repeating: 0.15, count: peakCount),
                audio: AudioBuffer(samples: [], sampleRate: format.sampleRate)
            )
        }
        let frames = Int(buffer.frameLength)
        var mono = [Float](repeating: 0, count: frames)
        for frame in 0..<frames {
            var sum: Float = 0
            for channel in 0..<channels {
                sum += channelsData[channel][frame]
            }
            mono[frame] = sum / Float(channels)
        }
        var peaks = [Float](repeating: 0, count: peakCount)
        let bucketSize = max(1, frames / peakCount)
        for index in 0..<peakCount {
            let start = index * bucketSize
            let end = min(frames, start + bucketSize)
            var peak: Float = 0
            for frame in start..<max(start + 1, end) {
                peak = max(peak, abs(mono[frame]))
            }
            peaks[index] = peak
        }
        let maxPeak = peaks.max() ?? 0
        if maxPeak > 0 {
            for index in peaks.indices {
                peaks[index] /= maxPeak
            }
        }
        return Decoded(
            peaks: peaks,
            audio: AudioBuffer(samples: mono, sampleRate: format.sampleRate)
        )
    }

    @MainActor
    private final class Cache {
        var peaks: [String: [Float]] = [:]
        var audio: [String: AudioBuffer] = [:]
        /// FFT columns at `spectrogramColumnRate` Hz, built off the main thread during load.
        var spectrogramStrips: [String: [[Float]]] = [:]
        var tasks: [String: Task<Void, Never>] = [:]
    }
}

/// Scrubbable real-waveform bars: played portion in accent, remainder dimmed.
struct WaveformScrubber: View {
    var peaks: [Float]?
    var progress: Double
    var duration: Double
    var canSeek: Bool
    var onSeek: (Double) -> Void
    /// When set, a tap calls this instead of seeking; a drag still scrubs.
    var onTap: (() -> Void)? = nil

    var body: some View {
        GeometryReader { geometry in
            let count = max(1, Int(geometry.size.width / 4))
            let bars = peaks.map { TurnWaveform.downsample($0, to: count) }
                ?? Array(repeating: Float(0.12), count: count)
            Canvas { context, size in
                let width = size.width / Double(count)
                let bounded = progress.isFinite ? min(max(progress, 0), 1) : 0
                for index in 0..<count {
                    let height = max(3, CGFloat(bars[index]) * size.height)
                    let rect = CGRect(
                        x: Double(index) * width,
                        y: (size.height - height) / 2,
                        width: max(1, width * 0.55),
                        height: height
                    )
                    let color = Double(index) < bounded * Double(count) ? Design.accent : Design.secondary.opacity(0.45)
                    context.fill(Path(roundedRect: rect, cornerRadius: width / 4), with: .color(color))
                }
            }
            .contentShape(Rectangle())
            .gesture(scrubGesture(width: geometry.size.width))
            .simultaneousGesture(
                TapGesture().onEnded { onTap?() },
                including: onTap == nil ? .none : .all
            )
            .accessibilityLabel("Playback position")
            .accessibilityValue("\(Int((progress.isFinite ? min(max(progress, 0), 1) : 0) * 100)) percent")
            .accessibilityAdjustableAction { direction in
                guard canSeek, duration > 0 else { return }
                let step = duration * 0.05
                let current = progress * duration
                switch direction {
                case .increment: onSeek(min(duration, current + step))
                case .decrement: onSeek(max(0, current - step))
                @unknown default: break
                }
            }
        }
    }

    private func scrubGesture(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: onTap == nil ? 0 : 6)
            .onChanged { value in
                guard canSeek, duration > 0, width > 0 else { return }
                let fraction = min(max(value.location.x / width, 0), 1)
                onSeek(fraction * duration)
            }
    }
}
