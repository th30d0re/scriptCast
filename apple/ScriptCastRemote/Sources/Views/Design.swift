import SwiftUI
import UIKit

/// Device gating. iPad keeps its own layouts; the iPhone Duo (foldable) has its posture
/// layouts; other iPhones get the compact phone layout (`CompactPhoneRoot`).
enum DeviceKind {
    /// Model identifiers of foldable phones that use the Duo layouts.
    private static let foldableModels: Set<String> = ["iPhone19,4"]

    /// Hardware model identifier ("iPhone19,4"). In the Simulator this is the simulated model.
    static let modelIdentifier: String = {
        if let simulated = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] {
            return simulated
        }
        var info = utsname()
        uname(&info)
        return withUnsafeBytes(of: &info.machine) { buffer in
            String(decoding: buffer.prefix { $0 != 0 }, as: UTF8.self)
        }
    }()

    /// iPhone Duo: Duo posture layouts. DEBUG posture overrides still force it on any phone.
    @MainActor static var isDuo: Bool {
        guard UIDevice.current.userInterfaceIdiom == .phone else { return false }
        #if DEBUG
        let posture = UserDefaults.standard.string(forKey: "debugPosture") ?? "automatic"
        if posture != "automatic", !posture.isEmpty { return true }
        #endif
        return foldableModels.contains(modelIdentifier)
    }

    /// Regular (non-foldable) iPhone: compact phone layout.
    @MainActor static var isCompactPhone: Bool {
        UIDevice.current.userInterfaceIdiom == .phone && !isDuo
    }
}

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

// Shared appearance tokens. All custom UI colors are resolved here.
enum Design {
    static let canvas = color(light: 0xF1F4FA, dark: 0x0B1018)
    static let surface = color(light: 0xFFFFFF, dark: 0x181F2B)
    static let ink = color(light: 0x18253B, dark: 0xF0F3FA)
    static let secondary = color(light: 0x596D89, dark: 0xA5B4CA)
    static let line = color(light: 0xD8E0ED, dark: 0x2C3A50)
    static let accent = color(light: 0x195EF0, dark: 0x80A8FF)
    static let tint = color(light: 0xE7EEFF, dark: 0x1E3356)
    static let glass = color(light: 0xF5F8FF, dark: 0x253349)

    // Effect colors derived from the shared palette; the backdrop shade is always black.
    static var spectrogramPeak: Color { accent.mix(with: ink, by: 0.65) }
    static let playerShade = Color.black.opacity(0.38)

    enum Radius {
        static let card: CGFloat = 20
        static let capsule: CGFloat = .infinity
    }

    enum Spacing {
        static let small: CGFloat = 8
        static let medium: CGFloat = 12
        static let regular: CGFloat = 16
        static let large: CGFloat = 20
        static let extraLarge: CGFloat = 24
        /// Duo folded portrait: match Settings `Form` insetGrouped leading/trailing margin.
        static let duoFoldedInset: CGFloat = 20
        /// Settings' inset-grouped rows run to the trailing safe edge (the system bar); match that.
        static let duoFoldedTrailingInset: CGFloat = 0
    }

    private static func color(light: UInt32, dark: UInt32) -> Color {
        Color(uiColor: UIColor { traits in
            let value = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(
                red: CGFloat((value >> 16) & 0xFF) / 255,
                green: CGFloat((value >> 8) & 0xFF) / 255,
                blue: CGFloat(value & 0xFF) / 255,
                alpha: 1
            )
        })
    }
}

struct SpeakerChip: View {
    var speaker: String

    var body: some View {
        Text(speaker)
            .font(.scriptCast(.caption, weight: .semibold))
            .padding(.horizontal, Design.Spacing.medium)
            .padding(.vertical, Design.Spacing.small)
            .background(Design.tint, in: Capsule())
            .foregroundStyle(Design.accent)
    }
}

enum ConnectionStatusStyle {
    static func dotColor(for state: RemoteClient.ConnectionState) -> Color {
        switch state {
        case .connected: Color.green
        case .connecting: Color.orange
        case .failed, .disconnected: Color.red
        }
    }

    /// Compact pill label for Duo chrome.
    static func shortLabel(for state: RemoteClient.ConnectionState) -> String {
        switch state {
        case .connected: "Connected"
        case .connecting: "Reconnecting"
        case .failed, .disconnected: "Offline"
        }
    }

    static func popoverText(state: RemoteClient.ConnectionState, macName: String) -> String {
        switch state {
        case .connected: "Connected · \(macName)"
        case .connecting: "Reconnecting · \(macName)"
        case .failed(let msg):
            msg.contains("tailnet") ? "Not your tailnet · \(macName)" : "Mac unreachable · \(macName)"
        case .disconnected: "Offline · \(macName)"
        }
    }

    static func macName(from endpoint: String) -> String {
        URLComponents(string: endpoint)?.host?.split(separator: ".").first.map(String.init) ?? "Mac"
    }
}

struct ConnectionStatusPill: View {
    var state: RemoteClient.ConnectionState

    // Plain content: it sits inside the iPad header's glass capsule, so its own
    // glassEffect drew a second glass layer.
    var body: some View {
        HStack(spacing: Design.Spacing.small) {
            Circle()
                .fill(ConnectionStatusStyle.dotColor(for: state))
                .frame(width: 8, height: 8)
            Text(ConnectionStatusStyle.shortLabel(for: state))
                .font(.scriptCast(.caption, weight: .medium))
        }
        .foregroundStyle(Design.ink)
        .padding(.horizontal, Design.Spacing.medium)
        .padding(.vertical, Design.Spacing.small)
    }
}

/// Connected control for Duo portrait toolbar: plain content inside the system glass group
/// (no nested glassEffect / fill — that caused double glass).
struct ConnectionStatusPillButton: View {
    var state: RemoteClient.ConnectionState
    var endpoint: String
    @State private var showsPopover = false

    var body: some View {
        Button {
            showsPopover = true
        } label: {
            HStack(spacing: Design.Spacing.small) {
                Image(systemName: "circle.fill")
                    .foregroundStyle(ConnectionStatusStyle.dotColor(for: state))
                    .imageScale(.small)
                Text(ConnectionStatusStyle.shortLabel(for: state))
                    .font(.scriptCast(.caption, weight: .medium))
            }
        }
        .popover(isPresented: $showsPopover) {
            Text(ConnectionStatusStyle.popoverText(
                state: state,
                macName: ConnectionStatusStyle.macName(from: endpoint)
            ))
            .font(.scriptCast(.callout, weight: .semibold))
            .padding(Design.Spacing.regular)
            .presentationCompactAdaptation(.popover)
        }
        .accessibilityLabel(ConnectionStatusStyle.shortLabel(for: state))
        .accessibilityHint("Shows Mac connection details")
    }
}

/// Status control for Duo landscape/book: plain toolbar Button matching neighbours.
/// Same `ToolbarItemGroup` + `.primaryAction` as list / QR / reload / hammer / gear.
struct ConnectionStatusDotButton: View {
    @EnvironmentObject private var model: AppModel
    var state: RemoteClient.ConnectionState
    var endpoint: String
    @State private var showsPopover = false

    var body: some View {
        Button {
            showsPopover = true
        } label: {
            Image(systemName: "circle.fill")
                .foregroundStyle(ConnectionStatusStyle.dotColor(for: state))
        }
        .accessibilityLabel(ConnectionStatusStyle.shortLabel(for: state))
        .accessibilityHint("Shows the Mac name and device pairing")
        .popover(isPresented: $showsPopover) {
            VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                Text(ConnectionStatusStyle.popoverText(
                    state: state,
                    macName: ConnectionStatusStyle.macName(from: endpoint)
                ))
                .font(.scriptCast(.callout, weight: .semibold))
                Button {
                    showsPopover = false
                    model.showsPairing = true
                } label: {
                    Label("QR Code", systemImage: "qrcode")
                }
                .buttonStyle(.bordered)
            }
            .padding(Design.Spacing.regular)
            .presentationCompactAdaptation(.popover)
        }
    }
}

/// Live tent Surface-light diagnostics for the sensor HUD.
struct TentSurfaceDiagnostics: Equatable {
    var cameraAuth = "—"
    /// running | stopped | interrupted(reason) | error(code)
    var captureState = "stopped"
    /// Chosen tent camera localized name for `tent cam <name>`.
    var tentCamName = "—"
    /// One HUD line per discovered video device.
    var deviceLines: [String] = []
    var accessoryAvailable = false
    var accessoryEnabled = false
}

extension EnvironmentValues {
    @Entry var tentSurfaceDiagnostics = TentSurfaceDiagnostics()
    /// iPad floating mini player: extra scroll-content bottom margin so rows clear the glass.
    @Entry var scrollBottomClearance: CGFloat = 0
    /// Duo: raise turn-list filter above a bottom player when needed (0 while filter is in the top bar).
    @Entry var duoBottomPlayerClearance: CGFloat = 0
}

