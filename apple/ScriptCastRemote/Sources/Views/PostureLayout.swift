import SwiftUI

/// Supplies live posture and hinge-safe pane bounds to the view hierarchy.
struct PostureLayout<Content: View>: View {
    @State private var hingeStatus = PostureContext.HingeStatus.unavailable
    @State private var hingeAngle: Double = 180
    /// Hysteresis for tent (enter ≥ 0.4, leave < 0.25).
    @State private var wasTent = false
    /// Debounced closed landscape↔portrait gate (0.6 s hold + gravity margin).
    @State private var closedOrientation = ClosedOrientationGate()
    @State private var closedOrientationTask: Task<Void, Never>?
    @StateObject private var motion = MotionPosture()
    #if DEBUG
    @AppStorage("debugPosture") private var debugPosture = "automatic"
    @AppStorage("showPostureSensors") private var showPostureSensors = false
    #endif
    @ViewBuilder var content: (PostureContext) -> Content

    var body: some View {
        if #available(iOS 27.1, *) {
            observedContent
                .onHingeChange(isEnabled: true) { _, context in
                    guard let hinge = context.hinge else {
                        hingeStatus = .unavailable
                        motion.setActive(false)
                        return
                    }
                    hingeAngle = hinge.angle.degrees
                    if hinge.status == .closed {
                        hingeStatus = .closed
                        // Closed needs gravity: landscape → tent, portrait → folded.
                        motion.setActive(true)
                    } else if hinge.status == .fullyOpen {
                        hingeStatus = .open
                        motion.setActive(false)
                    } else {
                        hingeStatus = .partial
                        motion.setActive(true)
                    }
                }
        } else {
            observedContent
        }
    }

    private var observedContent: some View {
        GeometryReader { geometry in
            let context = context(for: geometry)
            content(context)
                .environment(\.postureContext, context)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .onChange(of: context.detectedPosture) { _, detected in
                    wasTent = detected == .tent
                }
                .onChange(of: geometry.size) { _, size in
                    syncClosedWindowLandscape(size)
                }
                .onAppear { syncClosedWindowLandscape(geometry.size) }
                .onChange(of: motion.gravity) { _, gravity in
                    guard hingeStatus == .closed else { return }
                    // Window landscape already committed tent; gravity only while portrait.
                    guard !PostureContext.isWindowLandscape(geometry.size) else { return }
                    applyClosedOrientation(gravity: gravity, now: Date())
                }
                .onChange(of: hingeStatus) { _, status in
                    // Motion must stay on while closed (and while partial).
                    motion.setActive(status == .partial || status == .closed)
                    if status == .closed {
                        syncClosedWindowLandscape(geometry.size)
                        if !PostureContext.isWindowLandscape(geometry.size) {
                            applyClosedOrientation(gravity: motion.gravity, now: Date())
                        }
                    }
                }
                #if DEBUG
                .overlay(alignment: .topLeading) {
                    if showPostureSensors {
                        PostureSensorHUD(
                            status: hingeStatus,
                            angle: hingeAngle,
                            division: context.hingeFrame,
                            gravity: motion.gravity,
                            posture: context.posture
                        )
                        .padding(8)
                    }
                }
                #endif
        }
    }

    /// Closed + landscape window → tent immediately; keep gravity gate aligned.
    private func syncClosedWindowLandscape(_ size: CGSize) {
        guard hingeStatus == .closed, PostureContext.isWindowLandscape(size) else { return }
        closedOrientationTask?.cancel()
        closedOrientationTask = nil
        if !closedOrientation.committedLandscape || closedOrientation.pending != nil {
            var gate = closedOrientation
            gate.committedLandscape = true
            gate.pending = nil
            gate.pendingSince = nil
            closedOrientation = gate
        }
    }

    private func applyClosedOrientation(gravity: SIMD3<Double>?, now: Date) {
        let preferred = PostureContext.landscapePreference(
            gravity: gravity,
            currentlyLandscape: closedOrientation.committedLandscape
        )
        if preferred == closedOrientation.committedLandscape {
            closedOrientationTask?.cancel()
            closedOrientationTask = nil
            if closedOrientation.pending != nil {
                var gate = closedOrientation
                gate.pending = nil
                gate.pendingSince = nil
                closedOrientation = gate
            }
            return
        }
        if closedOrientation.pending == preferred, closedOrientationTask != nil {
            return
        }
        var gate = closedOrientation
        gate.pending = preferred
        gate.pendingSince = now
        closedOrientation = gate
        let hold = gate.hold
        closedOrientationTask?.cancel()
        closedOrientationTask = Task { @MainActor in
            try? await Task.sleep(for: .seconds(hold))
            guard !Task.isCancelled else { return }
            let still = PostureContext.landscapePreference(
                gravity: motion.gravity,
                currentlyLandscape: closedOrientation.committedLandscape
            )
            guard still == preferred else { return }
            var next = closedOrientation
            next.committedLandscape = preferred
            next.pending = nil
            next.pendingSince = nil
            closedOrientation = next
        }
    }

    private func context(for geometry: GeometryProxy) -> PostureContext {
        var division: CGRect?
        if #available(iOS 27.1, *) {
            // DeviceHingeContext has angle/status, not a frame. Reserved-region
            // bounds are in this GeometryReader's coordinate space and include
            // the system's hinge margins, rather than an assumed center line.
            if let region = geometry.reservedRegions(kind: .division, layoutDirectionBehavior: .fixed).first {
                let frame = region.frame
                let margins = region.margins
                division = CGRect(x: frame.minX - margins.leading, y: frame.minY - margins.top,
                                  width: frame.width + margins.leading + margins.trailing,
                                  height: frame.height + margins.top + margins.bottom)
            }
        }
        var forced: PostureContext.Posture?
        #if DEBUG
        forced = PostureContext.Posture(rawValue: debugPosture)
        // Synthetic geometry exists only for the explicit debug override.
        // A real active hinge always takes precedence, including in debug mode.
        if division == nil, forced == .book || forced == .laptop {
            if forced == .book {
                division = CGRect(x: geometry.size.width / 2 - 12, y: 0, width: 24, height: geometry.size.height)
            } else {
                division = CGRect(x: 0, y: geometry.size.height / 2 - 12, width: geometry.size.width, height: 24)
            }
        }
        #endif
        let detected = PostureContext.classify(
            status: hingeStatus,
            angle: hingeAngle,
            division: division,
            gravity: motion.gravity,
            wasTent: wasTent,
            windowSize: geometry.size,
            closedIsLandscape: closedOrientation.committedLandscape
        )
        return PostureContext(
            posture: forced ?? detected,
            hingeFrame: division,
            size: geometry.size,
            angle: hingeAngle,
            gravity: motion.gravity,
            detectedPosture: detected
        )
    }
}

/// Debounces closed landscape ↔ portrait switches (default 0.6 s hold).
struct ClosedOrientationGate: Equatable {
    var committedLandscape = false
    var pending: Bool?
    var pendingSince: Date?
    var hold: TimeInterval = 0.6

    /// Returns the committed landscape flag after considering `preferred`.
    @discardableResult
    mutating func consider(preferred: Bool, now: Date) -> Bool {
        if preferred == committedLandscape {
            pending = nil
            pendingSince = nil
            return committedLandscape
        }
        if pending != preferred {
            pending = preferred
            pendingSince = now
            return committedLandscape
        }
        if let since = pendingSince, now.timeIntervalSince(since) >= hold {
            committedLandscape = preferred
            pending = nil
            pendingSince = nil
        }
        return committedLandscape
    }
}

struct PostureContext: Equatable {
    enum Posture: String, CaseIterable, Identifiable {
        case flat, book, laptop, tent, folded
        var id: String { rawValue }
        var title: String { rawValue.capitalized }
    }

    enum HingeStatus { case unavailable, closed, partial, open }

    var posture: Posture = .flat
    var hingeFrame: CGRect?
    var size: CGSize = .zero
    var angle: Double = 180
    var gravity: SIMD3<Double>?
    /// Automatic classification before DEBUG override; drives tent hysteresis.
    var detectedPosture: Posture = .flat

    /// Pure classifier from Duo hardware: division present ⇒ inner display
    /// (book/laptop, never tent); division nil + partial ⇒ cover tent.
    /// Closed + landscape **window** → tent immediately; gravity debounce only
    /// while the window is still portrait.
    static func classify(
        status: HingeStatus,
        angle: Double = 180,
        division: CGRect?,
        gravity: SIMD3<Double>? = nil,
        wasTent: Bool = false,
        windowSize: CGSize = .zero,
        closedIsLandscape: Bool = false
    ) -> Posture {
        let windowLandscape = isWindowLandscape(windowSize)
        switch status {
        case .unavailable, .open: return .flat
        case .closed:
            // System-rotated cover landscape: window shape wins now.
            if windowLandscape { return .tent }
            // Portrait window with no gravity reading yet: trust the window.
            // (A stale landscape commit from a zero-height first layout must not
            // keep the cover in tent.)
            guard gravity != nil else { return .folded }
            return closedIsLandscape ? .tent : .folded
        case .partial:
            // No division: tent only on the cover screen held landscape. While the
            // device is folding, the inner screen can briefly report partial with no
            // division; that must not show the tent viewer there.
            guard let division else {
                // Unknown size (first layout pass): keep the old cover-tent answer.
                guard windowSize.height > 0 else { return .tent }
                let coverSized = min(windowSize.width, windowSize.height) < 500
                return windowLandscape && coverSized ? .tent : .flat
            }
            // Division present ⇒ inner display: never tent, whatever gravity.
            if division.height > division.width { return .book }
            return .laptop
        }
    }

    /// Scene / window is landscape when width exceeds height.
    static func isWindowLandscape(_ size: CGSize) -> Bool {
        // Ignore the zero-height first layout pass.
        size.height > 0 && size.width > size.height
    }

    /// Closed landscape with margin: enter when |g.x| > |g.y| + 0.25,
    /// leave when |g.y| > |g.x| + 0.25. Nil gravity keeps `currentlyLandscape`.
    static func landscapePreference(
        gravity: SIMD3<Double>?,
        currentlyLandscape: Bool
    ) -> Bool {
        guard let g = gravity else { return currentlyLandscape }
        let ax = abs(g.x)
        let ay = abs(g.y)
        if ax > ay + 0.25 { return true }
        if ay > ax + 0.25 { return false }
        return currentlyLandscape
    }

    /// Closed landscape: margin-aware; nil gravity keeps prior landscape flag false only as default.
    static func isLandscapeOrientation(_ gravity: SIMD3<Double>?, wasLandscape: Bool = false) -> Bool {
        landscapePreference(gravity: gravity, currentlyLandscape: wasLandscape)
    }

    var panes: (first: CGRect, second: CGRect) {
        Self.panes(in: CGRect(origin: .zero, size: size), avoiding: hingeFrame)
    }

    static func panes(in bounds: CGRect, avoiding hinge: CGRect?) -> (first: CGRect, second: CGRect) {
        guard let hinge else { return (bounds, .zero) }
        let gap = hinge.intersection(bounds)
        guard !gap.isNull else { return (bounds, .zero) }
        if hinge.height > hinge.width {
            return (
                CGRect(x: bounds.minX, y: bounds.minY, width: max(0, gap.minX - bounds.minX), height: bounds.height),
                CGRect(x: gap.maxX, y: bounds.minY, width: max(0, bounds.maxX - gap.maxX), height: bounds.height)
            )
        }
        return (
            CGRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: max(0, gap.minY - bounds.minY)),
            CGRect(x: bounds.minX, y: gap.maxY, width: bounds.width, height: max(0, bounds.maxY - gap.maxY))
        )
    }
}

extension EnvironmentValues {
    @Entry var postureContext = PostureContext()
}

/// Positions whole containers on either side of the actual reserved hinge.
struct PosturePanes<First: View, Second: View>: View {
    var context: PostureContext
    /// Extra leading inset for the first pane (book pose ~12 pt).
    var firstLeadingInset: CGFloat = 0
    /// Extra trailing inset for the second pane (landscape ~8 pt from system bar).
    var secondTrailingInset: CGFloat = 0
    /// When false the first pane may draw past its trailing edge (book: the selected
    /// turn row bridges the hinge into the detail pane).
    var clipsFirst = true
    @ViewBuilder var first: () -> First
    @ViewBuilder var second: () -> Second

    var body: some View {
        let panes = context.panes
        ZStack(alignment: .topLeading) {
            pane(panes.second, leadingInset: 0, trailingInset: secondTrailingInset, clips: true, content: second)
            // Drawn over the second pane so a bridging row lands on top of it.
            pane(panes.first, leadingInset: firstLeadingInset, trailingInset: 0, clips: clipsFirst, content: first)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Design.canvas)
    }

    private func pane<V: View>(
        _ rect: CGRect,
        leadingInset: CGFloat,
        trailingInset: CGFloat,
        clips: Bool,
        @ViewBuilder content: () -> V
    ) -> some View {
        let adjusted = CGRect(
            x: rect.minX + leadingInset,
            y: rect.minY,
            width: max(0, rect.width - leadingInset - trailingInset),
            height: rect.height
        )
        return content()
            .frame(width: adjusted.width, height: adjusted.height)
            .modifier(OptionalClip(enabled: clips))
            .position(x: adjusted.midX, y: adjusted.midY)
    }
}

#if DEBUG
private struct PostureSensorHUD: View {
    var status: PostureContext.HingeStatus
    var angle: Double
    var division: CGRect?
    var gravity: SIMD3<Double>?
    var posture: PostureContext.Posture
    @Environment(\.tentSurfaceDiagnostics) private var tentSurface

    var body: some View {
        let g = gravity.map { String(format: "%.2f %.2f %.2f", $0.x, $0.y, $0.z) } ?? "—"
        let div = division.map {
            String(format: "%.0f,%.0f %.0f×%.0f", $0.minX, $0.minY, $0.width, $0.height)
        } ?? "nil"
        let devices = tentSurface.deviceLines.isEmpty
            ? "devices —"
            : tentSurface.deviceLines.joined(separator: "\n")
        Text(
            """
            status \(statusLabel)  angle \(String(format: "%.1f", angle))
            division \(div)
            gravity \(g)
            posture \(posture.rawValue)
            camera \(tentSurface.cameraAuth)
            capture \(tentSurface.captureState)
            tent cam \(tentSurface.tentCamName)
            \(devices)
            accessory avail \(tentSurface.accessoryAvailable ? "yes" : "no") en \(tentSurface.accessoryEnabled ? "yes" : "no")
            """
        )
        .font(.system(size: 10, design: .monospaced))
        .foregroundStyle(.white)
        .padding(6)
        .background(Color.black.opacity(0.72), in: RoundedRectangle(cornerRadius: 6))
        .allowsHitTesting(false)
    }

    private var statusLabel: String {
        switch status {
        case .unavailable: "unavailable"
        case .closed: "closed"
        case .partial: "partial"
        case .open: "open"
        }
    }
}
#endif

private struct OptionalClip: ViewModifier {
    var enabled: Bool
    @ViewBuilder
    func body(content: Content) -> some View {
        if enabled { content.clipped() } else { content }
    }
}
