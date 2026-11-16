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
                .toolbar {
                    ToolbarItem(placement: .primaryAction) {
                        Button { model.showsJobs = true } label: {
                            Label("Jobs", systemImage: "hammer")
                        }
                    }
                }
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
        .sheet(isPresented: $model.showsJobs) {
            JobsPanel()
        }
    }
}

private struct JobsPanel: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section("New job") {
                    Picker("Preset", selection: $model.selectedPreset) {
                        ForEach(JobPreset.allCases) { preset in
                            Text(preset.rawValue).tag(preset)
                        }
                    }
                    .pickerStyle(.menu)
                    Button("Plan job") {
                        Task { await model.planSelectedJob() }
                    }
                    .disabled(model.isJobActionInFlight)
                }

                if let plan = model.jobPlan {
                    ConfirmJob(plan: plan)
                }

                if let job = model.activeJob {
                    JobSheet(job: job)
                }

                Section {
                    Button {
                        Task { await model.loadCheckpoints() }
                    } label: {
                        Label("Checkpoints", systemImage: "clock.arrow.circlepath")
                    }
                }

                if !model.checkpoints.isEmpty {
                    Section("Checkpoints") {
                        ForEach(model.checkpoints) { checkpoint in
                            VStack(alignment: .leading, spacing: 8) {
                                Text(checkpoint.checkpointID)
                                    .font(.scriptCast(.headline, weight: .semibold))
                                Text("\(checkpoint.preset) · \(checkpoint.files.count) files · \(checkpoint.bytes.byteCountLabel)")
                                    .font(.scriptCast(.caption))
                                    .foregroundStyle(.secondary)
                                Button("Restore") {
                                    Task { await model.planRestore(checkpoint) }
                                }
                                .disabled(model.isJobActionInFlight)
                            }
                            .padding(.vertical, 4)
                        }
                    }
                }

                if let plan = model.restorePlan, let checkpoint = model.restoreCheckpoint {
                    Section("Confirm restore") {
                        LabeledContent("Plan", value: plan.planID)
                        LabeledContent("Checkpoint", value: checkpoint.checkpointID)
                        LabeledContent("Created", value: checkpoint.createdAt)
                        if !checkpoint.files.isEmpty {
                            VStack(alignment: .leading, spacing: 5) {
                                Text("Files")
                                    .font(.scriptCast(.caption, weight: .semibold))
                                ForEach(checkpoint.files, id: \.self) { file in
                                    Text(file)
                                }
                            }
                        }
                        Button("Confirm restore", role: .destructive) {
                            Task { await model.confirmRestore() }
                        }
                        .disabled(model.isJobActionInFlight)
                    }
                }
            }
            .navigationTitle("Jobs")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task { await model.refreshJobs() }
        }
    }
}

private struct ConfirmJob: View {
    @EnvironmentObject private var model: AppModel
    let plan: JobPlanBody

    var body: some View {
        Section("Confirm job") {
            Text(plan.commandLine)
                .font(.system(.body, design: .monospaced))
                .textSelection(.enabled)
            LabeledContent("Checkpoint", value: "\(plan.checkpointFiles) files · \(plan.checkpointBytes.byteCountLabel)")
            if plan.synthesizes {
                Label("This job synthesizes audio.", systemImage: "waveform")
            }
            if !plan.overwrites.isEmpty {
                VStack(alignment: .leading, spacing: 5) {
                    Text("Overwrites")
                        .font(.scriptCast(.caption, weight: .semibold))
                    ForEach(plan.overwrites, id: \.self) { file in
                        Text(file)
                    }
                }
            }
            Button("Confirm") {
                Task { await model.confirmJob() }
            }
            .disabled(model.isJobActionInFlight)
        }
    }
}

private struct JobSheet: View {
    @EnvironmentObject private var model: AppModel
    let job: JobSummary

    var body: some View {
        Section("Current job") {
            LabeledContent("Preset", value: job.preset)
            LabeledContent("State", value: job.state)
            if let progress = model.jobProgress {
                LabeledContent("Progress") {
                    Text(progress.event.turn.map { "\(progress.event.type) · turn \($0)" } ?? progress.event.type)
                }
            }
            if !model.jobLines.isEmpty {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 4) {
                        ForEach(model.jobLines) { line in
                            Text(line.text)
                                .foregroundStyle(line.stream == "stderr" ? .red : .primary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                .font(.system(.caption, design: .monospaced))
                .frame(maxHeight: 220)
                .textSelection(.enabled)
            }
            if job.state == "running" {
                Button("Cancel", role: .destructive) {
                    Task { await model.cancelJob() }
                }
            } else if let exit = model.jobExit {
                Text(exit.canceled ? "Canceled" : "Exited with code \(exit.code.map(String.init) ?? "unknown")")
                    .foregroundStyle(.secondary)
            }
        }
    }
}

private extension Int {
    var byteCountLabel: String {
        ByteCountFormatter.string(fromByteCount: Int64(self), countStyle: .file)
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
                        if model.editingTurn?.index == turn.index {
                            TextEditor(text: $model.editDraft)
                                .font(.scriptCast(.body))
                                .frame(minHeight: 180)
                                .overlay {
                                    RoundedRectangle(cornerRadius: 8)
                                        .stroke(.secondary.opacity(0.35))
                                }
                            HStack {
                                Button("Save") {
                                    Task { await model.saveEditedTurn() }
                                }
                                .buttonStyle(.borderedProminent)
                                .disabled(model.isTurnEditInFlight || model.editDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                                Button("Cancel") { model.cancelEditing() }
                                    .disabled(model.isTurnEditInFlight)
                            }
                        } else {
                            Text(model.editedTurnBodies[turn.index] ?? turn.text)
                                .font(.scriptCast(.body))
                                .textSelection(.enabled)
                            Button("Edit") {
                                Task { await model.beginEditing(turn) }
                            }
                            .disabled(model.isTurnEditInFlight)
                        }
                        if !model.editedTurnIndices.isEmpty {
                            Button("Re-render edited turns") {
                                Task { await model.planEditedTurns() }
                            }
                            .disabled(model.isJobActionInFlight || model.editingTurn != nil)
                        }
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
    @EnvironmentObject private var model: AppModel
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
                    Text(model.editedTurnBodies[turn.index] ?? turn.text)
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
        .accessibilityLabel("Speaker \(turn.speaker). \(model.editedTurnBodies[turn.index] ?? turn.text). Verification: \(turn.verification.label). Duration \(turn.durationMS.durationLabel).")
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
