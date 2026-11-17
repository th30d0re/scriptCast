import SwiftUI
import UIKit

/// Full-brightness spectrogram for tent / cover display preview.
struct TentCastView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var scenePhase
    var showsDismissChrome = true
    /// When set (Light mode), a tap exits light instead of dismissing a sheet.
    var onBackgroundTap: (() -> Void)?
    @State private var audioURL: URL?

    var body: some View {
        PostureLayout { context in
            Group {
                if context.hingeFrame != nil {
                    PosturePanes(context: context) {
                        light
                    } second: {
                        light
                    }
                } else {
                    light
                }
            }
            .background(BrightnessControl(isActive: scenePhase == .active))
            .contentShape(Rectangle())
            .onTapGesture { handleTap() }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Tent spectrogram light")
            .accessibilityHint(
                onBackgroundTap != nil || showsDismissChrome
                    ? "Double tap to turn off the light"
                    : ""
            )
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { handleTap() }
            .accessibilityAction(.escape) { handleTap() }
        }
        // Scope dark styling to this view — avoid window-wide preferredColorScheme flash.
        .environment(\.colorScheme, .dark)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        .task(id: player.currentTurnID) {
            guard let turn = model.turns.first(where: { $0.id == player.currentTurnID }),
                  let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else {
                audioURL = nil
                return
            }
            audioURL = await model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
        }
    }

    private var light: some View {
        SpectrogramBackdrop(
            turnID: player.currentTurnID ?? "tent-display",
            playbackTime: player.currentTime,
            isPlaying: player.isPlaying,
            style: .tentBright,
            audioURL: audioURL
        )
        .ignoresSafeArea()
        .id(player.currentTurnID)
    }

    private func handleTap() {
        if let onBackgroundTap {
            onBackgroundTap()
        } else if showsDismissChrome {
            dismiss()
        }
    }
}

private struct BrightnessControl: UIViewRepresentable {
    var isActive: Bool

    func makeUIView(context: Context) -> BrightnessView { BrightnessView() }
    func updateUIView(_ view: BrightnessView, context: Context) { view.isActive = isActive; view.apply() }
    static func dismantleUIView(_ view: BrightnessView, coordinator: ()) { view.restore() }

    final class BrightnessView: UIView {
        var isActive = false
        private weak var adjustedScreen: UIScreen?
        private var previousBrightness: CGFloat?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            apply()
        }

        func apply() {
            let screen = window?.windowScene?.screen
            if adjustedScreen !== screen { restore() }
            guard isActive, let screen else { restore(); return }
            if previousBrightness == nil {
                adjustedScreen = screen
                previousBrightness = screen.brightness
            }
            screen.brightness = 1
        }

        func restore() {
            if let previousBrightness { adjustedScreen?.brightness = previousBrightness }
            previousBrightness = nil
            adjustedScreen = nil
        }
    }
}
