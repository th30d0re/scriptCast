import SwiftUI

struct TurnTable: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    var pushesSelection = true

    var body: some View {
        Group {
            if let episode = model.episode {
                List(model.turns) { turn in
                    TurnRow(turn: turn, isSelected: player.currentTurnID == turn.id) {
                        player.select(turn)
                        if pushesSelection { model.showsSelectedTurn = true }
                    }
                }
                .navigationTitle(episode.title)
                .safeAreaInset(edge: .bottom) { PlayerBar() }
                .onKeyPress(.space) {
                    model.player.toggle()
                    return .handled
                }
                .onKeyPress(.upArrow) {
                    model.player.previous()
                    return .handled
                }
                .onKeyPress(.downArrow) {
                    model.player.next()
                    return .handled
                }
            } else {
                ContentUnavailableView(
                    "Choose an episode",
                    systemImage: "list.bullet.rectangle",
                    description: Text("Select an episode to read its turns and play audio.")
                )
            }
        }
        .navigationDestination(isPresented: Binding(
            get: { pushesSelection && model.showsSelectedTurn },
            set: { model.showsSelectedTurn = $0 }
        )) {
            SelectedTurn()
        }
    }
}

struct SelectedTurn: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer

    var body: some View {
        Group {
            if let turn = model.turns.first(where: { $0.id == player.currentTurnID }) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 24) {
                        Text(turn.speaker)
                            .font(.scriptCast(.title2))
                        Text(turn.text)
                            .font(.scriptCast(.body))
                            .textSelection(.enabled)
                        HStack {
                            VerificationBadge(verification: turn.verification)
                            Text(turn.verification.label)
                            Spacer()
                            Text(turn.durationMS.durationLabel)
                        }
                        .font(.scriptCast(.caption))
                        ViewThatFits {
                            HStack { controls }
                            VStack(alignment: .leading) { controls }
                        }
                        Toggle("Auto-advance", isOn: $player.autoAdvance)
                    }
                    .padding()
                }
                .navigationTitle("Selected turn")
                .onKeyPress(.space) { player.toggle(); return .handled }
                .onKeyPress(.upArrow) { player.previous(); return .handled }
                .onKeyPress(.downArrow) { player.next(); return .handled }
            } else {
                ContentUnavailableView("Choose a turn", systemImage: "text.bubble",
                                       description: Text("Select a turn to read it and control playback."))
            }
        }
    }

    @ViewBuilder private var controls: some View {
        Button { player.previous() } label: {
            Label("Previous", systemImage: "backward.end.fill")
        }
        Button { player.playSelected() } label: {
            Label("Play", systemImage: "play.fill")
        }
        .disabled(player.isPlaying)
        Button { player.pause() } label: {
            Label("Pause", systemImage: "pause.fill")
        }
        .disabled(!player.isPlaying)
        Button { player.next() } label: {
            Label("Next", systemImage: "forward.end.fill")
        }
    }
}

private struct TurnRow: View {
    let turn: Turn
    let isSelected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 14) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(turn.speaker)
                        .font(.scriptCast(.subheadline, weight: .semibold))
                        .foregroundStyle(.tint)
                    Text(turn.text)
                        .font(.scriptCast(.body))
                        .foregroundStyle(.primary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                VStack(alignment: .trailing, spacing: 8) {
                    Text(turn.durationMS.durationLabel)
                        .font(.scriptCast(.caption))
                        .foregroundStyle(.secondary)
                    VerificationBadge(verification: turn.verification)
                }
            }
            .padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .listRowBackground(isSelected ? Color.accentColor.opacity(0.10) : Color.clear)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Speaker \(turn.speaker). \(turn.text). Verification: \(turn.verification.label). Duration \(turn.durationMS.durationLabel).")
        .accessibilityHint("Shows this turn and playback controls")
    }
}

private struct PlayerBar: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer

    var body: some View {
        HStack(spacing: 22) {
            Button { model.player.previous() } label: {
                Label("Previous turn", systemImage: "backward.end.fill").labelStyle(.iconOnly)
            }
            Button { model.player.toggle() } label: {
                Label(model.player.isPlaying ? "Pause" : "Play", systemImage: model.player.isPlaying ? "pause.fill" : "play.fill")
                    .labelStyle(.iconOnly)
                    .font(.title2)
            }
            Button { model.player.next() } label: {
                Label("Next turn", systemImage: "forward.end.fill").labelStyle(.iconOnly)
            }
            Spacer()
            if let turn = model.turns.first(where: { $0.id == model.player.currentTurnID }) {
                Text(turn.speaker)
                    .font(.scriptCast(.callout, weight: .semibold))
                    .lineLimit(1)
            }
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
        .background(.regularMaterial)
    }
}
