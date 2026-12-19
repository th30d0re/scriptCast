import SwiftUI

struct ReadingView: View {
    var text: String
    var progress: Double
    var nextSpeaker: String?
    var nextText: String = ""
    var readingFont: Font = .custom("OpenDyslexicThree-Regular", fixedSize: 34)
    var lineSpacing: CGFloat = Design.Spacing.small
    /// When true, show plain text (no moving word highlight).
    var audioStale = false
    /// Duplex-style tent transcript: past words dimmed, current word accent, upcoming bright.
    var dimPastWords = false
    /// Reports the frame of the reading text in the enclosing scroll view.
    var textFrame: Binding<CGRect?>? = nil
    /// Reports the playhead position in the enclosing scroll view.
    var markerY: Binding<CGFloat?>? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: Design.Spacing.extraLarge) {
            Text(audioStale ? AttributedString(turnDisplayText(text)) : highlightedText)
                .font(readingFont)
                .lineSpacing(lineSpacing)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                // Keep the label stable as the visual highlight advances at 10 Hz.
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(turnDisplayText(text))
                .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .scrollView) }) { value in
                    textFrame?.wrappedValue = value
                }
                .overlay {
                    if let markerY {
                        GeometryReader { box in
                            VStack(spacing: 0) {
                                Color.clear.frame(height: box.size.height * min(max(progress, 0), 1))
                                Color.clear.frame(height: 1)
                                    .onGeometryChange(for: CGFloat.self, of: { $0.frame(in: .scrollView).midY }) { value in
                                        markerY.wrappedValue = value
                                    }
                                Spacer(minLength: 0)
                            }
                        }
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                    }
                }

            if let nextSpeaker {
                VStack(alignment: .leading, spacing: Design.Spacing.small) {
                    Text("Up next · \(nextSpeaker)")
                        .font(.scriptCast(.callout, weight: .semibold))
                    if !nextText.isEmpty {
                        Text(nextExcerpt)
                            .font(.scriptCast(.callout))
                            .lineLimit(2)
                    }
                }
                .foregroundStyle(Design.secondary)
                .accessibilityElement(children: .combine)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var nextExcerpt: String {
        let words = turnDisplayText(nextText).split(whereSeparator: \.isWhitespace)
        let excerpt = words.prefix(12).joined(separator: " ")
        return words.count > 12 ? excerpt + "…" : excerpt
    }

    private var highlightedText: AttributedString {
        let text = turnDisplayText(text)
        let words = text.split(whereSeparator: \.isWhitespace)
        let currentIndex = wordIndex(progress: progress, words: words.map(String.init))
        var result = AttributedString()
        var cursor = text.startIndex

        for (index, word) in words.enumerated() {
            // Preserve original whitespace, including paragraph breaks.
            result.append(AttributedString(String(text[cursor..<word.startIndex])))
            var attributedWord = AttributedString(String(word))
            if dimPastWords {
                // Past dimmed, upcoming bright, current word accent (Duplex read-aloud).
                if index < currentIndex {
                    attributedWord.foregroundColor = Design.secondary
                } else if index == currentIndex {
                    attributedWord.foregroundColor = Design.accent
                    attributedWord.underlineStyle = .single
                } else {
                    attributedWord.foregroundColor = Design.ink
                }
            } else {
                attributedWord.foregroundColor = index < currentIndex ? Design.ink : Design.secondary
                if index == currentIndex {
                    attributedWord.foregroundColor = Design.accent
                    attributedWord.underlineStyle = .single
                }
            }
            result.append(attributedWord)
            cursor = word.endIndex
        }
        result.append(AttributedString(String(text[cursor...])))
        return result
    }
}

// MARK: - Playhead following

/// Continuous follow-scroll for reading views. Each display frame the scroll view moves a
/// fraction of the remaining distance between the playhead marker and a fixed reading line
/// (exponential smoothing, with a speed cap), so the steps of the playhead become one smooth
/// glide. A finger on the page pauses following; it resumes once the page comes to rest.
///
/// Use: put `.playheadMarker(progress:markerY:)` on the view that holds the current text and
/// `.followsPlayhead(markerY:)` on the enclosing `ScrollView`.
struct FollowsPlayhead: ViewModifier {
    @Binding var markerY: CGFloat?
    var textFrame: Binding<CGRect?>? = nil
    var bubbleClearance: CGFloat? = nil
    var readingLine: Double = 0.42
    var timeConstant: Double = 0.6
    var maxSpeed: CGFloat = 900
    /// Follow only while this is true (pass `player.isPlaying`), so a paused page stays
    /// wherever the reader left it.
    var isActive: Bool = true
    /// After the reader scrolls by hand, wait this long before following again.
    var resumeDelay: Double = 0
    /// When set, leave the page alone while the read line is on screen, and only scroll
    /// (just enough) once it would pass this far above the bottom edge.
    var keepVisibleBottom: CGFloat? = nil
    /// Changing this (the turn id) returns the page to the top and holds it there briefly,
    /// so a new turn always starts at its beginning.
    var resetKey: AnyHashable? = nil
    @State private var holdUntil = Date.now.addingTimeInterval(0.5)

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var position = ScrollPosition(edge: .top)
    @State private var contentOffset: CGFloat = 0
    @State private var viewportHeight: CGFloat = 0
    @State private var maxOffset: CGFloat = .infinity
    @State private var userScrolling = false
    @State private var hasPlaced = false
    @State private var lastUserScroll = Date.distantPast
    /// Live copy of `isActive`: the follow loop's task captures this modifier once, so a
    /// plain property would stay frozen at its first value.
    @State private var activeNow = true

    /// Returns true when the text fits completely within the visible screen area and does
    /// not collide with or slip under the floating waveform bubble/player.
    nonisolated static func textFitsOnScreen(
        textFrame: CGRect,
        contentOffset: CGFloat,
        viewportHeight: CGFloat,
        clearance: CGFloat
    ) -> Bool {
        guard textFrame.width > 0, textFrame.height > 0, viewportHeight > 0 else { return false }
        let restingTop = textFrame.minY + contentOffset
        let restingBottom = textFrame.maxY + contentOffset
        return restingTop >= -1 && restingBottom <= (viewportHeight - clearance + 1)
    }

    func body(content: Content) -> some View {
        content
            .scrollPosition($position)
            // Content coordinates: scrollTo(y:) measures from the content top, while
            // contentOffset includes the top inset (negative at rest).
            .onScrollGeometryChange(for: CGFloat.self, of: { $0.contentOffset.y + $0.contentInsets.top }) { _, value in
                contentOffset = value
            }
            .onScrollGeometryChange(for: CGFloat.self, of: { $0.containerSize.height }) { _, value in
                viewportHeight = value
            }
            .onScrollGeometryChange(for: CGFloat.self, of: {
                max(0, $0.contentSize.height + $0.contentInsets.top + $0.contentInsets.bottom - $0.containerSize.height)
            }) { _, value in
                maxOffset = value
            }
            .onChange(of: isActive, initial: true) { _, value in activeNow = value }
            .onChange(of: resetKey) { _, _ in
                position.scrollTo(edge: .top)
                holdUntil = .now.addingTimeInterval(0.8)
            }
            .onScrollPhaseChange { _, phase in
                userScrolling = phase == .interacting || phase == .decelerating || phase == .tracking
                if userScrolling { lastUserScroll = .now }
            }
            .task {
                var last = Date()
                while !Task.isCancelled {
                    try? await Task.sleep(for: .milliseconds(16))
                    let now = Date()
                    step(dt: min(now.timeIntervalSince(last), 0.1))
                    last = now
                }
            }
    }

    private func step(dt: Double) {
        guard !userScrolling, let markerY, viewportHeight > 0 else { return }
        // Paused: only the first placement happens, then the page stays put.
        if !activeNow && hasPlaced { return }
        if Date.now.timeIntervalSince(lastUserScroll) < resumeDelay { return }
        if Date.now < holdUntil { return }

        let clearance = bubbleClearance ?? keepVisibleBottom ?? 0
        if let frame = textFrame?.wrappedValue,
           Self.textFitsOnScreen(
               textFrame: frame,
               contentOffset: contentOffset,
               viewportHeight: viewportHeight,
               clearance: clearance
           ) {
            hasPlaced = true
            return
        }

        let error: CGFloat
        if let keepVisibleBottom {
            let lowest = viewportHeight - keepVisibleBottom
            let highest = viewportHeight * 0.15
            if markerY > lowest { error = markerY - lowest }
            else if markerY < highest { error = markerY - highest }
            else { hasPlaced = true; return }
        } else {
            error = markerY - viewportHeight * readingLine
        }
        let target = min(max(0, contentOffset + error), maxOffset)
        let remaining = target - contentOffset
        guard abs(remaining) > 0.5 else { return }
        // First placement (opening the view): jump straight to the reading line.
        if !hasPlaced {
            hasPlaced = true
            position.scrollTo(y: target)
            return
        }
        // Far away (a jump to another turn, or the list was scrolled by hand): jump close,
        // then glide the rest.
        if abs(remaining) > viewportHeight * 1.5 {
            position.scrollTo(y: target - (remaining > 0 ? viewportHeight * 0.25 : -viewportHeight * 0.25))
            return
        }
        if reduceMotion {
            if abs(remaining) > viewportHeight * 0.3 { position.scrollTo(y: target) }
            return
        }
        var move = remaining * CGFloat(1 - exp(-dt / timeConstant))
        let cap = maxSpeed * CGFloat(dt)
        move = max(-cap, min(cap, move))
        position.scrollTo(y: contentOffset + move)
    }
}

/// Invisible marker at `progress` of this view's height (reading is close to linear in the
/// text), reporting its position in the enclosing scroll view.
struct PlayheadMarker: ViewModifier {
    var progress: Double
    @Binding var markerY: CGFloat?
    var textFrame: Binding<CGRect?>? = nil

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .scrollView) }) { value in
                textFrame?.wrappedValue = value
            }
            .overlay {
                GeometryReader { box in
                    VStack(spacing: 0) {
                        Color.clear.frame(height: box.size.height * min(max(progress, 0), 1))
                        Color.clear.frame(height: 1)
                            .onGeometryChange(for: CGFloat.self, of: { $0.frame(in: .scrollView).midY }) { value in
                                markerY = value
                            }
                        Spacer(minLength: 0)
                    }
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
    }
}

extension View {
    func followsPlayhead(
        markerY: Binding<CGFloat?>,
        textFrame: Binding<CGRect?>? = nil,
        bubbleClearance: CGFloat? = nil,
        readingLine: Double = 0.42,
        isActive: Bool = true,
        resumeDelay: Double = 0,
        keepVisibleBottom: CGFloat? = nil,
        resetKey: AnyHashable? = nil
    ) -> some View {
        modifier(FollowsPlayhead(
            markerY: markerY,
            textFrame: textFrame,
            bubbleClearance: bubbleClearance,
            readingLine: readingLine,
            isActive: isActive,
            resumeDelay: resumeDelay,
            keepVisibleBottom: keepVisibleBottom,
            resetKey: resetKey
        ))
    }

    func playheadMarker(
        progress: Double,
        markerY: Binding<CGFloat?>,
        textFrame: Binding<CGRect?>? = nil
    ) -> some View {
        modifier(PlayheadMarker(progress: progress, markerY: markerY, textFrame: textFrame))
    }
}
