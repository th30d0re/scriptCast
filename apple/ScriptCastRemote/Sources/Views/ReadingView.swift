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
