import Foundation

/// Removes production comments while preserving the script's remaining whitespace.
func turnDisplayText(_ text: String) -> String {
    text.replacingOccurrences(of: "(?s)<!--.*?-->", with: "", options: .regularExpression)
        .trimmingCharacters(in: .whitespacesAndNewlines)
}

extension AppModel {
    func displayText(for turn: Turn) -> String {
        turnDisplayText(text(for: turn))
    }
}

/// Estimates the spoken word from playback progress using character-count weights.
/// Returns -1 for no words. Exact boundaries advance to the following word.
func wordIndex(progress: Double, words: [String]) -> Int {
    guard !words.isEmpty else { return -1 }
    let boundedProgress = progress.isNaN ? 0 : min(max(progress, 0), 1)
    let weights = words.map { Double($0.count) + 1 }
    let target = boundedProgress * weights.reduce(0, +)
    var cumulativeWeight = 0.0
    for (index, weight) in weights.enumerated() {
        cumulativeWeight += weight
        if target < cumulativeWeight { return index }
    }
    return words.count - 1
}
