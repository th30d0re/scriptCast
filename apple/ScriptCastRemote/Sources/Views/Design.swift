import SwiftUI

extension Font {
    static func scriptCast(_ style: TextStyle, weight: Weight = .regular) -> Font {
        let size: CGFloat = switch style {
        case .largeTitle: 34
        case .title: 28
        case .title2: 22
        case .title3: 20
        case .headline: 17
        case .body: 17
        case .callout: 16
        case .subheadline: 15
        case .footnote: 13
        case .caption: 12
        case .caption2: 11
        @unknown default: 17
        }
        let heading = [.largeTitle, .title, .title2, .title3, .headline].contains(style)
        let face = heading || weight != .regular
            ? "OpenDyslexicThree-Bold" : "OpenDyslexicThree-Regular"
        return .custom(face, size: size, relativeTo: style)
    }
}

extension Int {
    var durationLabel: String {
        let totalSeconds = Double(self) / 1_000
        if totalSeconds < 60 { return String(format: "%.1f s", totalSeconds) }
        let minutes = Int(totalSeconds) / 60
        let seconds = Int(totalSeconds) % 60
        return "\(minutes):\(String(format: "%02d", seconds))"
    }
}
