import XCTest
@testable import ScriptCastRemote

final class WordHighlightingTests: XCTestCase {
    func testDisplayTextStripsMultilineCommentsAndTrims() {
        XCTAssertEqual(turnDisplayText(" \n<!-- SEG 01 · What it is -->\nHello <!-- hidden\nproduction note -->world.\n<!-- end --> "), "Hello world.")
        XCTAssertEqual(turnDisplayText("<!-- one --><!-- two -->"), "")
        XCTAssertEqual(turnDisplayText("  First paragraph.\n\nSecond paragraph.  "), "First paragraph.\n\nSecond paragraph.")
    }

    func testEndpointsAndMonotonicProgress() {
        let words = ["A", "tool", "does", "one", "thing", "well."]
        XCTAssertEqual(wordIndex(progress: 0, words: words), 0)
        XCTAssertEqual(wordIndex(progress: 1, words: words), words.count - 1)
        var previous = 0
        for step in 0...1_000 {
            let index = wordIndex(progress: Double(step) / 1_000, words: words)
            XCTAssertGreaterThanOrEqual(index, previous)
            XCTAssertTrue(words.indices.contains(index))
            previous = index
        }
    }

    func testWeightsUseCharacterCountPlusOne() {
        // Weights 2 and 4: the second word begins one third of the way through.
        let words = ["a", "bbb"]
        XCTAssertEqual(wordIndex(progress: 0.25, words: words), 0)
        XCTAssertEqual(wordIndex(progress: 1.0 / 3, words: words), 1)
        XCTAssertEqual(wordIndex(progress: 0.5, words: words), 1)
        // Swift character count treats this emoji as one character.
        XCTAssertEqual(wordIndex(progress: 0.25, words: ["👩🏽‍💻", "bbb"]), 0)
    }

    func testEmptySingleWordAndOutOfRangeProgress() {
        XCTAssertEqual(wordIndex(progress: 0.5, words: []), -1)
        for progress in [-1.0, 0, 0.5, 1, 2] {
            XCTAssertEqual(wordIndex(progress: progress, words: ["Only"]), 0)
        }
        XCTAssertEqual(wordIndex(progress: -1, words: ["a", "b"]), 0)
        XCTAssertEqual(wordIndex(progress: 2, words: ["a", "b"]), 1)
        XCTAssertEqual(wordIndex(progress: .nan, words: ["a", "b"]), 0)
        XCTAssertEqual(wordIndex(progress: .infinity, words: ["a", "b"]), 1)
    }
}
