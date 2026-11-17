import SwiftUI

/// Icon-only episode actions as separate toolbar buttons (no Menu).
struct EpisodeActionsToolbar: ToolbarContent {
    @EnvironmentObject private var model: AppModel
    @Environment(\.usesSystemTabs) private var usesSystemTabs
    var browseEpisodes: (() -> Void)?
    /// When true, append Settings (Duo chrome without a Settings tab).
    /// Ignored when `usesSystemTabs` is true — the cover Settings tab owns that entry.
    var includesSettings = false
    /// Landscape / book Duo: status dot as the first item in this glass button group.
    var includesStatusDot = false
    /// Portrait Duo: glass Connected pill as the first item in this group.
    var includesStatusPill = false
    /// Duo inner display (flat / book / laptop): Light mode toggle.
    var lightMode: Binding<Bool>?
    var endpoint: String = RemoteClient.defaultEndpoint

    var body: some ToolbarContent {
        // Same ToolbarItemGroup + .primaryAction for every button so the system
        // glass-styles the status dot with list / QR / hammer / gear.
        // Reload is pull-to-refresh on the lists (Duo); iPad keeps header reload.
        ToolbarItemGroup(placement: .primaryAction) {
            if includesStatusDot {
                ConnectionStatusDotButton(state: model.connectionState, endpoint: endpoint)
            }
            if includesStatusPill {
                ConnectionStatusPillButton(state: model.connectionState, endpoint: endpoint)
            }
            // Light mode is disabled for now: on hardware the camera-capture
            // scene accessory never became available, so the light never drew
            // on the second display (2026-11-16). The code paths stay in place
            // (TentCaptureSession, CameraCaptureAccessory, TentCastView); only
            // the entry point is hidden. Uncomment to re-enable.
            // if let lightMode {
            //     Button {
            //         lightMode.wrappedValue.toggle()
            //     } label: {
            //         Label(
            //             lightMode.wrappedValue ? "Light mode on" : "Light mode",
            //             systemImage: lightMode.wrappedValue ? "lightbulb.max.fill" : "lightbulb.max"
            //         )
            //     }
            // }
            if let browseEpisodes {
                Button {
                    browseEpisodes()
                } label: {
                    Label("Choose episode", systemImage: "list.bullet")
                }
            }
            Button {
                model.showsPairing = true
            } label: {
                Label("Pair device", systemImage: "qrcode")
            }
            Button {
                model.showsJobs = true
            } label: {
                Label("Jobs", systemImage: "hammer")
            }
            .disabled(model.episode == nil)
            if includesSettings && !usesSystemTabs {
                Button {
                    model.showsSettings = true
                } label: {
                    Label("Settings", systemImage: "gear")
                }
            }
        }
    }
}

/// Play/pause and skip-forward 15 for the Duo system vertical bar (near tabs).
/// Folded portrait: play/pause only (no +15).
struct DuoPlaybackToolbar: ToolbarContent {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.postureContext) private var postureContext

    private var isFoldedPortrait: Bool {
        postureContext.posture == .folded
    }

    var body: some ToolbarContent {
        if DeviceKind.isDuo, model.episode != nil, player.currentTurnID != nil {
            ToolbarItemGroup(placement: .bottomBar) {
                Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") {
                    player.toggle()
                }
                if !isFoldedPortrait {
                    Button("Skip forward 15 seconds", systemImage: "15.arrow.trianglehead.clockwise") {
                        player.skip(seconds: 15)
                    }
                }
            }
        }
    }
}

/// Full transport for Duo expanded player in the system vertical bar.
struct DuoFullPlaybackToolbar: ToolbarContent {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer

    private var currentIndex: Int? {
        model.turns.firstIndex { $0.id == player.currentTurnID }
    }

    var body: some ToolbarContent {
        if DeviceKind.isDuo, model.episode != nil, player.currentTurnID != nil {
            ToolbarItemGroup(placement: .bottomBar) {
                Button("Previous turn", systemImage: "backward.end.fill") { player.previous() }
                    .disabled(currentIndex == nil || currentIndex == 0)
                Button("Skip back 15 seconds", systemImage: "15.arrow.trianglehead.counterclockwise") {
                    player.skip(seconds: -15)
                }
                Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") {
                    player.toggle()
                }
                Button("Skip forward 15 seconds", systemImage: "15.arrow.trianglehead.clockwise") {
                    player.skip(seconds: 15)
                }
                Button("Next turn", systemImage: "forward.end.fill") { player.next() }
                    .disabled(currentIndex == nil || currentIndex == model.turns.count - 1)
            }
        }
    }
}

/// Icon-only actions for the iPad header capsule (no Menu).
struct EpisodeHeaderActions: View {
    @EnvironmentObject private var model: AppModel
    var browseEpisodes: (() -> Void)?

    var body: some View {
        HStack(spacing: Design.Spacing.small) {
            if let browseEpisodes {
                headerButton("Choose episode", systemImage: "list.bullet", action: browseEpisodes)
            }
            headerButton("Pair device", systemImage: "qrcode") { model.showsPairing = true }
            headerButton("Reload episode", systemImage: "arrow.clockwise") {
                Task { await model.reloadCurrentEpisode() }
            }
            .disabled(model.episode == nil)
            headerButton("Jobs", systemImage: "hammer") { model.showsJobs = true }
                .disabled(model.episode == nil)
            headerButton("Settings", systemImage: "gear") { model.showsSettings = true }
        }
    }

    private func headerButton(_ title: String, systemImage: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: systemImage)
        }
        .labelStyle(.iconOnly)
        .frame(width: 44, height: 44)
        .accessibilityLabel(title)
    }
}

extension EnvironmentValues {
    @Entry var usesSystemTabs = false
}
