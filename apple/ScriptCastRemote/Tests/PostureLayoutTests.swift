import XCTest
@testable import ScriptCastRemote

final class PostureLayoutTests: XCTestCase {
    func testFlatIgnoresGravity() {
        let g = SIMD3<Double>(0, 0.9, -0.1)
        XCTAssertEqual(
            PostureContext.classify(status: .unavailable, angle: 180, division: nil, gravity: g),
            .flat
        )
        XCTAssertEqual(
            PostureContext.classify(status: .open, angle: 180, division: nil, gravity: g),
            .flat
        )
    }

    func testClosedPortraitIsFolded() {
        let portrait = CGSize(width: 400, height: 800)
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 10, division: nil,
                windowSize: portrait, closedIsLandscape: false
            ),
            .folded
        )
        // Nil gravity must keep the prior (portrait) commitment — not flip to tent.
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 10, division: nil, gravity: nil,
                windowSize: portrait, closedIsLandscape: false
            ),
            .folded
        )
    }

    func testClosedLandscapeAlwaysTent() {
        let portrait = CGSize(width: 400, height: 800)
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 5, division: nil,
                gravity: SIMD3(-0.95, 0.05, -0.1),
                windowSize: portrait, closedIsLandscape: true
            ),
            .tent
        )
        // No gravity reading yet + portrait window: trust the window (folded),
        // so a stale landscape commit cannot pin the cover in tent.
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 5, division: nil, gravity: nil,
                windowSize: portrait, closedIsLandscape: true
            ),
            .folded
        )
        // Zero-height first layout is not landscape.
        XCTAssertFalse(PostureContext.isWindowLandscape(CGSize(width: 400, height: 0)))
    }

    func testClosedLandscapeWindowIsTentEvenBeforeGravity() {
        let landscape = CGSize(width: 800, height: 400)
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 5, division: nil,
                windowSize: landscape, closedIsLandscape: false
            ),
            .tent
        )
    }

    func testClosedPortraitWindowIsFoldedWithoutGravityLandscape() {
        let portrait = CGSize(width: 390, height: 720)
        XCTAssertEqual(
            PostureContext.classify(
                status: .closed, angle: 10, division: nil,
                windowSize: portrait, closedIsLandscape: false
            ),
            .folded
        )
    }

    func testNearDiagonalGravityDoesNotFlipLandscapePreference() {
        // |g.x| ≈ |g.y| within the 0.25 margin → keep current.
        let diagonal = SIMD3<Double>(0.55, 0.50, -0.1)
        XCTAssertTrue(
            PostureContext.landscapePreference(gravity: diagonal, currentlyLandscape: true)
        )
        XCTAssertFalse(
            PostureContext.landscapePreference(gravity: diagonal, currentlyLandscape: false)
        )
        // Clear enter / leave still work.
        XCTAssertTrue(
            PostureContext.landscapePreference(gravity: SIMD3(0.9, 0.1, 0), currentlyLandscape: false)
        )
        XCTAssertFalse(
            PostureContext.landscapePreference(gravity: SIMD3(0.1, 0.9, 0), currentlyLandscape: true)
        )
        // Nil gravity keeps prior.
        XCTAssertTrue(
            PostureContext.landscapePreference(gravity: nil, currentlyLandscape: true)
        )
    }

    func testClosedOrientationDebounceRequiresHold() {
        var gate = ClosedOrientationGate(committedLandscape: false, hold: 0.6)
        let t0 = Date(timeIntervalSince1970: 1_000)
        // Preferred landscape, but under 0.6 s → stay portrait.
        XCTAssertFalse(gate.consider(preferred: true, now: t0))
        XCTAssertFalse(gate.consider(preferred: true, now: t0.addingTimeInterval(0.3)))
        XCTAssertFalse(gate.committedLandscape)
        // Held for 0.6 s → commit landscape.
        XCTAssertTrue(gate.consider(preferred: true, now: t0.addingTimeInterval(0.6)))
        XCTAssertTrue(gate.committedLandscape)
        // Flip back: under hold → stay landscape.
        let t1 = t0.addingTimeInterval(1.0)
        XCTAssertTrue(gate.consider(preferred: false, now: t1))
        XCTAssertTrue(gate.consider(preferred: false, now: t1.addingTimeInterval(0.5)))
        XCTAssertTrue(gate.committedLandscape)
        XCTAssertFalse(gate.consider(preferred: false, now: t1.addingTimeInterval(0.6)))
    }

    func testBookUsesVerticalDivision() {
        let vertical = CGRect(x: 390, y: 0, width: 20, height: 600)
        let g = SIMD3<Double>(0.9, 0, -0.1)
        XCTAssertEqual(
            PostureContext.classify(status: .partial, angle: 100, division: vertical, gravity: g),
            .book
        )
    }

    func testHorizontalDivisionIsAlwaysLaptop() {
        let horizontal = CGRect(x: 0, y: 390, width: 600, height: 20)
        let vectors: [SIMD3<Double>] = [
            SIMD3(0.05, 0.1, -0.95),
            SIMD3(0.05, -0.85, -0.25),
            SIMD3(0.1, 0.55, -0.4),
            SIMD3(-0.99, -0.02, -0.13),
        ]
        for angle in [90.0, 103.0, 110.0, 130.0] {
            for g in vectors {
                XCTAssertEqual(
                    PostureContext.classify(status: .partial, angle: angle, division: horizontal, gravity: g, wasTent: false),
                    .laptop,
                    "angle \(angle) g \(g)"
                )
                XCTAssertEqual(
                    PostureContext.classify(status: .partial, angle: angle, division: horizontal, gravity: g, wasTent: true),
                    .laptop,
                    "angle \(angle) wasTent g \(g)"
                )
            }
        }
    }

    func testTentCoverWithoutDivision() {
        XCTAssertEqual(
            PostureContext.classify(status: .partial, angle: 90, division: nil, gravity: nil),
            .tent
        )
    }

    /// Folding: the inner screen can report partial with no division. Not tent there.
    func testPartialWithoutDivisionOnInnerScreenIsNotTent() {
        XCTAssertEqual(
            PostureContext.classify(
                status: .partial, angle: 120, division: nil, gravity: nil,
                windowSize: CGSize(width: 900, height: 700)
            ),
            .flat
        )
        XCTAssertEqual(
            PostureContext.classify(
                status: .partial, angle: 60, division: nil, gravity: nil,
                windowSize: CGSize(width: 700, height: 466)
            ),
            .tent
        )
    }

    /// HUD shot 4: half-open inner display (horizontal division) must be laptop, not tent.
    func testHUDShot4PartialInnerHorizontalIsLaptop() {
        let division = CGRect(x: 0, y: 436, width: 669, height: 80)
        let gravity = SIMD3<Double>(-0.99, -0.02, -0.13)
        XCTAssertEqual(
            PostureContext.classify(
                status: .partial,
                angle: 103.0,
                division: division,
                gravity: gravity,
                wasTent: false
            ),
            .laptop
        )
        XCTAssertEqual(
            PostureContext.classify(
                status: .partial,
                angle: 103.0,
                division: division,
                gravity: gravity,
                wasTent: true
            ),
            .laptop
        )
    }

    /// HUD shot 5: fully open portrait → flat.
    func testHUDShot5OpenIsFlat() {
        XCTAssertEqual(
            PostureContext.classify(status: .open, angle: 180.0, division: nil, gravity: nil),
            .flat
        )
    }

    /// HUD shot 6: real tent on the cover (division nil) → tent.
    func testHUDShot6CoverTent() {
        let gravity = SIMD3<Double>(0.85, -0.09, 0.52)
        XCTAssertEqual(
            PostureContext.classify(
                status: .partial,
                angle: 61.9,
                division: nil,
                gravity: gravity
            ),
            .tent
        )
    }

    func testBookPanesAvoidOffCenterHinge() {
        let bounds = CGRect(x: 0, y: 0, width: 900, height: 600)
        let hinge = CGRect(x: 330, y: 0, width: 40, height: 600)
        let panes = PostureContext.panes(in: bounds, avoiding: hinge)
        XCTAssertEqual(panes.first, CGRect(x: 0, y: 0, width: 330, height: 600))
        XCTAssertEqual(panes.second, CGRect(x: 370, y: 0, width: 530, height: 600))
        XCTAssertFalse(panes.first.intersects(hinge))
        XCTAssertFalse(panes.second.intersects(hinge))
    }

    func testLaptopPanesAvoidHorizontalHinge() {
        let bounds = CGRect(x: 0, y: 0, width: 600, height: 900)
        let hinge = CGRect(x: 0, y: 410, width: 600, height: 30)
        let panes = PostureContext.panes(in: bounds, avoiding: hinge)
        XCTAssertEqual(panes.first.height, 410)
        XCTAssertEqual(panes.second.minY, 440)
        XCTAssertEqual(panes.second.height, 460)
        XCTAssertFalse(panes.first.intersects(hinge))
        XCTAssertFalse(panes.second.intersects(hinge))
    }

    func testNoHingeAndOutOfBoundsHinge() {
        let bounds = CGRect(x: 0, y: 0, width: 744, height: 1133)
        XCTAssertEqual(PostureContext.panes(in: bounds, avoiding: nil).first, bounds)
        let outside = CGRect(x: 900, y: 0, width: 20, height: 1133)
        XCTAssertEqual(PostureContext.panes(in: bounds, avoiding: outside).first, bounds)
    }
}
