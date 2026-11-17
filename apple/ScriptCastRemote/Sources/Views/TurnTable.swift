import SwiftUI

struct TurnTable: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.usesSystemTabs) private var usesSystemTabs
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.scrollBottomClearance) private var scrollBottomClearance
    @Environment(\.duoBottomPlayerClearance) private var duoBottomPlayerClearance
    @Environment(\.postureContext) private var postureContext
    @EnvironmentObject private var player: TurnPlayer
    var pushesSelection = true
    var showsToolbar = true
    var browseEpisodes: (() -> Void)?
    /// When true (Duo outer NavigationStack), suppress a duplicate large title.
    var embedsInOuterNavigation = false
    @State private var selectedSpeaker: String? = nil
    @State private var turnSearchText = ""
    @State private var searchExpanded = false
    @State private var listMarkerY: CGFloat?
    @Environment(\.turnListConnectorReach) private var connectorReach

    /// Duo folded closed portrait: filter/search live in the top bar (not the floating glass).
    private var isDuoFolded: Bool {
        DeviceKind.isDuo && postureContext.posture == .folded
    }

    private var speakers: [String] {
        Array(Set(model.turns.map(\.speaker))).sorted()
    }

    private var filteredTurns: [Turn] {
        model.turns.filter { turn in
            let matchesSpeaker = selectedSpeaker == nil || turn.speaker == selectedSpeaker
            let matchesSearch = turnSearchText.isEmpty ||
                model.displayText(for: turn).localizedCaseInsensitiveContains(turnSearchText) ||
                turn.speaker.localizedCaseInsensitiveContains(turnSearchText)
            return matchesSpeaker && matchesSearch
        }
    }

    var body: some View {
        Group {
            if let episode = model.episode {
                ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(filteredTurns) { turn in
                        TurnRow(
                            turn: turn,
                            isSelected: player.currentTurnID == turn.id,
                            isEdited: model.editedTurnIndices.contains(turn.index),
                            // Reach past the row's trailing padding to the detail pane.
                            connectorReach: connectorReach.map { $0 + 16 }
                        ) {
                            player.select(turn, autoplay: true)
                            Task { await model.loadTurnTextIfNeeded(for: turn) }
                            if pushesSelection { model.showsSelectedTurn = true }
                        }
                        // The playing row carries the playhead marker the list follows.
                        .modifier(ConditionalPlayheadMarker(
                            active: player.currentTurnID == turn.id,
                            progress: 0.5,
                            markerY: $listMarkerY
                        ))
                        .padding(EdgeInsets(
                            top: 4,
                            leading: isDuoFolded ? Design.Spacing.duoFoldedInset : 16,
                            bottom: 4,
                            trailing: isDuoFolded ? Design.Spacing.duoFoldedTrailingInset : 16
                        ))
                        .zIndex(player.currentTurnID == turn.id ? 1 : 0)
                    }
                }
                }
                // Same as the iPhone rail: the current turn holds the middle and the list
                // glides under it; after a hand scroll it waits 3 s before returning.
                .followsPlayhead(markerY: $listMarkerY, readingLine: 0.5, isActive: true, resumeDelay: 3)
                .modifier(ConnectorClip(reach: connectorReach))
                .background {
                    if isDuoFolded {
                        Design.canvas.ignoresSafeArea()
                    } else {
                        Design.canvas.ignoresSafeArea(edges: .bottom)
                    }
                }
                .contentMargins(.bottom, scrollBottomClearance, for: .scrollContent)
                // Connected list: start the first row below the detail pane's rounded
                // corner, so the tab's top fillet lands on the pane's straight edge.
                .contentMargins(.top, connectorReach == nil ? 0 : 32, for: .scrollContent)
                .safeAreaInset(edge: .top, spacing: 0) {
                    if !DeviceKind.isDuo {
                        floatingFilterBar
                            .padding(.horizontal, Design.Spacing.regular)
                            .padding(.vertical, Design.Spacing.small)
                    }
                }
                // Duo landscape / book: the list runs the full height and the speaker /
                // search glass floats over it (an overlay, not an inset), like the waveform.
                .contentMargins(.bottom, DeviceKind.isDuo && !isDuoFolded ? 72 : 0, for: .scrollContent)
                .overlay(alignment: .bottomLeading) {
                    if DeviceKind.isDuo && !isDuoFolded {
                        duoCornerFilterGlass
                            .padding(.leading, Design.Spacing.regular)
                            .padding(.bottom, Design.Spacing.small + duoBottomPlayerClearance)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .refreshable {
                    await model.reloadCurrentEpisode()
                }
                .navigationTitle(embedsInOuterNavigation ? "" : episode.title)
                .navigationBarTitleDisplayMode(DeviceKind.isDuo ? .inline : .automatic)
            } else {
                ContentUnavailableView(
                    "Choose an episode",
                    systemImage: "list.bullet.rectangle",
                    description: Text("Select an episode to read its turns and play audio.")
                )
            }
        }
        .toolbar {
            if showsToolbar && usesSystemTabs {
                EpisodeActionsToolbar(includesSettings: DeviceKind.isDuo, includesJobs: !isDuoFolded)
                DuoPlaybackToolbar()
            } else if showsToolbar {
                EpisodeActionsToolbar(
                    browseEpisodes: pushesSelection ? nil : browseEpisodes,
                    includesSettings: DeviceKind.isDuo
                )
                DuoPlaybackToolbar()
            }
        }
        .modifier(DuoFoldedSearchableModifier(
            enabled: isDuoFolded,
            text: $turnSearchText
        ))
        .navigationDestination(isPresented: Binding(
            get: { pushesSelection && model.showsSelectedTurn },
            set: { model.showsSelectedTurn = $0 }
        )) {
            SelectedTurn()
        }
        .sheet(isPresented: Binding(get: { !usesSystemTabs && model.showsJobs }, set: { model.showsJobs = $0 })) {
            JobsPanel()
        }
    }

    @ViewBuilder
    private var floatingFilterBar: some View {
        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: Design.Spacing.medium) {
                filterBar.glassEffect(.regular, in: RoundedRectangle(cornerRadius: Design.Radius.card))
            }
        } else {
            filterBar.background(Design.glass, in: RoundedRectangle(cornerRadius: Design.Radius.card))
        }
    }

    /// Duo: one glass group at bottom-right — speaker menu + search expand.
    @ViewBuilder
    private var duoCornerFilterGlass: some View {
        let group = HStack(spacing: Design.Spacing.small) {
            Menu {
                Button("All speakers") { selectedSpeaker = nil }
                ForEach(speakers, id: \.self) { speaker in
                    Button(speaker) { selectedSpeaker = speaker }
                }
            } label: {
                Image(systemName: "person.2")
                    .font(.body)
                    .frame(width: 40, height: 40)
            }
            .accessibilityLabel(selectedSpeaker.map { "Speaker filter, \($0)" } ?? "Speaker filter, All speakers")

            if searchExpanded || !turnSearchText.isEmpty {
                HStack(spacing: Design.Spacing.small) {
                    Image(systemName: "magnifyingglass")
                        .font(.caption)
                        .foregroundStyle(Design.secondary)
                    TextField("Search turns…", text: $turnSearchText)
                        .font(.scriptCast(.caption))
                        .lineLimit(1)
                        .frame(minWidth: 120, maxWidth: 180)
                        .accessibilityLabel("Search turns")
                    Button("Clear turn search", systemImage: "xmark.circle.fill") {
                        turnSearchText = ""
                        searchExpanded = false
                    }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                }
                .padding(.trailing, Design.Spacing.small)
            } else {
                Button {
                    searchExpanded = true
                } label: {
                    Image(systemName: "magnifyingglass")
                        .font(.body)
                        .frame(width: 40, height: 40)
                }
                .accessibilityLabel("Search turns")
                .buttonStyle(.plain)
            }
        }
        .padding(4)

        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: 0) {
                group.glassEffect(.regular, in: Capsule())
            }
        } else {
            group.background(Design.glass, in: Capsule())
        }
    }

    private var filterBar: some View {
        Group {
            if dynamicTypeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                    speakerPicker.fixedSize(horizontal: true, vertical: false)
                    collapsibleTurnSearch(availableWidth: .infinity)
                }
            } else {
                GeometryReader { geometry in
                    let searchBudget = max(0, geometry.size.width - 140)
                    HStack(spacing: Design.Spacing.medium) {
                        speakerPicker
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                        Spacer(minLength: 0)
                        collapsibleTurnSearch(availableWidth: searchBudget)
                    }
                }
                .frame(height: 36)
            }
        }
        .padding(Design.Spacing.small)
        .frame(maxWidth: .infinity)
    }

    private var speakerPicker: some View {
        Picker("Speaker", selection: $selectedSpeaker) {
            Text("All speakers").tag(String?.none)
            ForEach(speakers, id: \.self) { speaker in
                Text(speaker).tag(Optional(speaker))
            }
        }
        .pickerStyle(.menu)
        .font(.scriptCast(.caption, weight: .medium))
        .tint(Design.accent)
        .lineLimit(1)
        .fixedSize()
    }

    @ViewBuilder
    private func collapsibleTurnSearch(availableWidth: CGFloat) -> some View {
        let collapse = availableWidth < 280 && !searchExpanded && turnSearchText.isEmpty
        if collapse {
            Button {
                searchExpanded = true
            } label: {
                Image(systemName: "magnifyingglass")
                    .font(.body)
                    .frame(width: 36, height: 36)
            }
            .accessibilityLabel("Search turns")
            .buttonStyle(.plain)
        } else {
            HStack(spacing: Design.Spacing.small) {
                Image(systemName: "magnifyingglass")
                    .font(.caption)
                    .foregroundStyle(Design.secondary)
                TextField("Search turns…", text: $turnSearchText)
                    .font(.scriptCast(.caption))
                    .lineLimit(1)
                    .accessibilityLabel("Search turns")
                    .onSubmit { searchExpanded = !turnSearchText.isEmpty }
                if !turnSearchText.isEmpty || searchExpanded {
                    Button("Clear turn search", systemImage: "xmark.circle.fill") {
                        turnSearchText = ""
                        searchExpanded = false
                    }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                }
            }
            .frame(maxWidth: .infinity)
            .padding(Design.Spacing.small)
        }
    }
}

struct JobsPanel: View {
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
                            VStack(alignment: .leading, spacing: Design.Spacing.small) {
                                Text(checkpoint.checkpointID)
                                    .font(.scriptCast(.headline, weight: .semibold))
                                Text("\(checkpoint.preset) · \(checkpoint.files.count) files · \(checkpoint.bytes.byteCountLabel)")
                                    .font(.scriptCast(.caption))
                                    .foregroundStyle(Design.secondary)
                                Button("Restore") {
                                    Task { await model.planRestore(checkpoint) }
                                }
                                .disabled(model.isJobActionInFlight)
                            }
                            .padding(.vertical, Design.Spacing.small)
                        }
                    }
                }

                if let plan = model.restorePlan, let checkpoint = model.restoreCheckpoint {
                    Section("Confirm restore") {
                        LabeledContent("Plan", value: plan.planID)
                        LabeledContent("Checkpoint", value: checkpoint.checkpointID)
                        LabeledContent("Created", value: checkpoint.createdAt)
                        if !checkpoint.files.isEmpty {
                            VStack(alignment: .leading, spacing: Design.Spacing.small) {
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
                VStack(alignment: .leading, spacing: Design.Spacing.small) {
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
                    LazyVStack(alignment: .leading, spacing: Design.Spacing.small) {
                        ForEach(model.jobLines) { line in
                            Text(line.text)
                                .foregroundStyle(line.stream == "stderr" ? Design.accent : Design.ink)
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
                    .foregroundStyle(Design.secondary)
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
    @Environment(\.usesSystemTabs) private var usesSystemTabs
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.scrollBottomClearance) private var scrollBottomClearance
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var model: AppModel
    var showsToolbar = true
    @EnvironmentObject private var player: TurnPlayer
    @State private var showsEditor = false
    @State private var detailMarkerY: CGFloat?
    @State private var detailTextFrame: CGRect?

    var body: some View {
        Group {
            if let turn = model.turns.first(where: { $0.id == player.currentTurnID }) {
                GeometryReader { geometry in
                    ScrollView {
                        VStack(alignment: .leading, spacing: Design.Spacing.large) {
                        HStack {
                            if horizontalSizeClass == .compact {
                                Button("‹ Turns") { dismiss() }
                                    .buttonStyle(.plain)
                                Text("/")
                                    .foregroundStyle(Design.secondary)
                                Text(String(format: "%03d", turn.index))
                                    .font(.scriptCast(.headline, weight: .bold))
                            } else {
                                Text("Turn \(String(format: "%03d", turn.index))")
                                    .font(.scriptCast(.title, weight: .bold))
                            }
                            Spacer()
                            Text("of \(model.turns.count)")
                                .font(.scriptCast(.callout))
                                .foregroundStyle(Design.secondary)
                        }

                        HStack {
                            SpeakerChip(speaker: turn.speaker)
                            Spacer()
                            Text(turn.durationMS.durationLabel)
                                .font(.scriptCast(.caption))
                                .foregroundStyle(Design.secondary)
                        }

                        Group {
                            let displayText = model.displayText(for: turn)
                            if displayText.isEmpty && model.loadingTurnIndices.contains(turn.index) {
                                HStack(spacing: Design.Spacing.small) {
                                    ProgressView()
                                    Text("Loading turn text…")
                                        .font(.scriptCast(.callout))
                                        .foregroundStyle(Design.secondary)
                                }
                                .frame(minHeight: 44)
                            } else {
                                if displayText.isEmpty {
                                    Text(
                                        model.isTurnTextBusy(turn.index)
                                            ? "Mac is rendering. Text will load when it's done."
                                            : "No text available for this turn."
                                    )
                                        .font(.scriptCast(.title2))
                                        .foregroundStyle(Design.secondary)
                                } else {
                                    ReadingView(
                                        text: displayText,
                                        progress: player.progress,
                                        nextSpeaker: nextTurn?.speaker,
                                        nextText: nextTurn.map { model.displayText(for: $0) } ?? "",
                                        readingFont: .custom(
                                            "OpenDyslexicThree-Regular",
                                            fixedSize: readingPointSize(paneWidth: geometry.size.width)
                                        ),
                                        lineSpacing: 6,
                                        audioStale: model.isAudioStale(for: turn),
                                        textFrame: $detailTextFrame,
                                        markerY: $detailMarkerY
                                    )
                                }
                            }

                            if model.isAudioStale(for: turn) {
                                AudioStaleWarning {
                                    Task { await model.planStaleTurnRerender(turn) }
                                }
                                .disabled(model.isJobActionInFlight)
                            }

                            editTextButton(for: turn)
                        }

                        if !model.editedTurnIndices.isEmpty {
                            Button("Re-render edited turns") {
                                Task { await model.planEditedTurns() }
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(Design.accent)
                            .foregroundStyle(.white)
                            .clipShape(Capsule())
                            .disabled(model.isJobActionInFlight || model.editingTurn != nil)
                        }

                        Text("Audio plays on this device.")
                            .font(.scriptCast(.caption))
                            .foregroundStyle(Design.secondary)

                        Divider()

                        VStack(alignment: .leading, spacing: Design.Spacing.small) {
                            Text("AUDIO SOURCE")
                                .font(.scriptCast(.caption2, weight: .semibold))
                                .foregroundStyle(Design.secondary)
                            Text("turn_\(String(format: "%03d", turn.index)).wav · mono · 48 kHz")
                                .font(.scriptCast(.caption))
                                .foregroundStyle(Design.secondary)
                        }

                        // Directly after Audio source (~24 pt via VStack spacing);
                        // no bottom-pinning Spacer — scroll clears the floating player.
                        jobsSection
                        }
                        .padding(Design.Spacing.large)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .contentMargins(.bottom, scrollBottomClearance, for: .scrollContent)
                    .followsPlayhead(
                        markerY: $detailMarkerY,
                        textFrame: $detailTextFrame,
                        bubbleClearance: scrollBottomClearance,
                        isActive: player.isPlaying,
                        // Scroll only when the read line would slip under the waveform
                        // bubble; a turn that fits stays put.
                        keepVisibleBottom: scrollBottomClearance + 24,
                        resetKey: turn.id
                    )
                }
                .background {
                    if DeviceKind.isDuo && horizontalSizeClass == .compact {
                        // Duo folded: the detail fills the whole display.
                        Design.surface.ignoresSafeArea()
                    } else {
                        Design.surface
                            .clipShape(RoundedRectangle(cornerRadius: Design.Radius.card))
                            .ignoresSafeArea(edges: .bottom)
                    }
                }
                .padding(.horizontal, horizontalSizeClass == .compact && !DeviceKind.isDuo ? Design.Spacing.medium : 0)
                .navigationTitle("")
                .navigationBarBackButtonHidden(horizontalSizeClass == .compact)
                .task(id: turn.id) {
                    detailTextFrame = nil
                    detailMarkerY = nil
                    await model.loadTurnTextIfNeeded(for: turn)
                }
                .task(id: nextTurn?.id) {
                    if let nextTurn { await model.loadTurnTextIfNeeded(for: nextTurn) }
                }
                .sheet(isPresented: $showsEditor, onDismiss: {
                    if model.editingTurn != nil { model.cancelEditing() }
                }) {
                    TurnEditorSheet()
                }
            } else {
                ContentUnavailableView(
                    "Choose a turn",
                    systemImage: "text.bubble",
                    description: Text("Select a turn to read it and control playback.")
                )
            }
        }
        .toolbar {
            if showsToolbar && usesSystemTabs {
                EpisodeActionsToolbar(includesSettings: DeviceKind.isDuo)
                DuoPlaybackToolbar()
            } else if showsToolbar {
                EpisodeActionsToolbar(includesSettings: DeviceKind.isDuo)
                DuoPlaybackToolbar()
            }
        }
    }

    private var nextTurn: Turn? {
        guard let index = model.turns.firstIndex(where: { $0.id == player.currentTurnID }),
              index + 1 < model.turns.count else { return nil }
        return model.turns[index + 1]
    }

    /// Detail pane: 22 pt when narrower than 500, else 26.
    private func readingPointSize(paneWidth: CGFloat) -> CGFloat {
        paneWidth < 500 ? 22 : 26
    }

    @ViewBuilder
    private func editTextButton(for turn: Turn) -> some View {
        if #available(iOS 26.0, *) {
            editButton(for: turn).buttonStyle(.glass)
        } else {
            editButton(for: turn).buttonStyle(.bordered)
        }
    }

    private func editButton(for turn: Turn) -> some View {
        Button("Edit text") {
            Task {
                await model.beginEditing(turn)
                if model.editingTurn?.index == turn.index { showsEditor = true }
            }
        }
        .font(.scriptCast(.callout, weight: .semibold))
        .controlSize(.large)
        .buttonBorderShape(.capsule)
        .disabled(model.isTurnEditInFlight)
    }

    @ViewBuilder
    private var jobsSection: some View {
        if let active = model.activeJob {
            VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                Text(active.preset.capitalized)
                    .font(.scriptCast(.headline, weight: .bold))
                if let progress = model.jobProgress {
                    Text(progress.event.turn.map { "\(progress.event.type.capitalized) · turn \($0)" } ?? progress.event.type.capitalized)
                        .font(.scriptCast(.caption))
                        .foregroundStyle(Design.secondary)
                    ProgressView()
                }
                if let last = model.jobLines.last?.text {
                    Text(last)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Design.secondary)
                        .lineLimit(1)
                }
                HStack {
                    Button("Cancel", role: .destructive) {
                        Task { await model.cancelJob() }
                    }
                    Spacer()
                    Button("Restore checkpoint") {
                        model.showsJobs = true
                    }
                }
                .font(.scriptCast(.caption))
            }
            .padding()
            .background(Design.surface, in: RoundedRectangle(cornerRadius: Design.Radius.card))
        }
        // Idle: nothing here. Jobs is already in the toolbar.
    }
}

struct AudioStaleWarning: View {
    var onRerender: (() -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: Design.Spacing.small) {
            Label("Audio is from an older script", systemImage: "exclamationmark.triangle.fill")
                .font(.scriptCast(.caption, weight: .semibold))
                .foregroundStyle(Design.accent)
            if let onRerender {
                Button("Re-render this turn", action: onRerender)
                    .font(.scriptCast(.caption, weight: .semibold))
                    .buttonStyle(.bordered)
                    .buttonBorderShape(.capsule)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

struct TurnEditorSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            TextEditor(text: $model.editDraft)
                .font(.scriptCast(.body))
                .padding(Design.Spacing.regular)
                .navigationTitle("Edit text")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") {
                            model.cancelEditing()
                            dismiss()
                        }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Save") {
                            Task {
                                await model.saveEditedTurn()
                                if model.editingTurn == nil { dismiss() }
                            }
                        }
                        .disabled(model.isTurnEditInFlight || model.editDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
        }
        .presentationDetents([.medium, .large])
    }
}

private struct TurnRow: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    let turn: Turn
    let isSelected: Bool
    let isEdited: Bool
    /// Duo landscape / book: the selected row joins the detail pane this far to its right.
    var connectorReach: CGFloat? = nil
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: Design.Spacing.small) {
                HStack(alignment: .center) {
                    SpeakerChip(speaker: turn.speaker)
                    Spacer()
                    if isSelected && player.isPlaying {
                        Text("\(String(format: "%03d", turn.index)) · Playing")
                            .font(.scriptCast(.caption, weight: .semibold))
                            .foregroundStyle(Design.accent)
                    } else if isEdited {
                        Text("\(String(format: "%03d", turn.index)) · Edited")
                            .font(.scriptCast(.caption, weight: .semibold))
                            .foregroundStyle(Design.accent)
                    } else {
                        Text(String(format: "%03d", turn.index))
                            .font(.scriptCast(.caption))
                            .foregroundStyle(Design.secondary)
                    }
                }

                let text = model.displayText(for: turn)
                if !text.isEmpty {
                    Text(text)
                        .font(.scriptCast(.body))
                        .foregroundStyle(Design.ink)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    Text("Turn text is loading and will appear here shortly.\nSecond line of turn preview.")
                        .font(.scriptCast(.body))
                        .lineLimit(2)
                        .redacted(reason: .placeholder)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }

                if model.isAudioStale(for: turn) {
                    Text("Audio is from an older script")
                        .font(.scriptCast(.caption2, weight: .semibold))
                        .foregroundStyle(Design.accent)
                }

                HStack(alignment: .center) {
                    Text(turn.durationMS.durationLabel)
                        .font(.scriptCast(.caption))
                        .foregroundStyle(Design.secondary)
                    Spacer()
                    VerificationBadge(verification: turn.verification)
                }
            }
            .padding(Design.Spacing.regular)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { rowBackground }
            .overlay {
                if connectorReach == nil {
                    RoundedRectangle(cornerRadius: Design.Radius.card)
                        .stroke(isSelected ? Design.accent : Design.line, lineWidth: isSelected ? 1.5 : 0.5)
                } else if !isSelected {
                    RoundedRectangle(cornerRadius: Design.Radius.card)
                        .stroke(Design.line, lineWidth: 0.5)
                }
            }
        }
        .buttonStyle(.plain)
        .task(id: turn.id) {
            await model.loadTurnTextIfNeeded(for: turn)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Speaker \(turn.speaker). \(model.displayText(for: turn)). Verification: \(turn.verification.label). Duration \(turn.durationMS.durationLabel).")
        .accessibilityHint("Selects and plays this turn")
        .accessibilityAddTraits(isSelected ? [.isSelected] : [])
    }
}

extension TurnRow {
    @ViewBuilder
    fileprivate var rowBackground: some View {
        if let reach = connectorReach {
            if isSelected {
                // Same colour as the detail pane, running into it through the gap.
                ConnectedTab(fillet: 14, corner: Design.Radius.card, intoPane: Design.Radius.card)
                    .fill(Design.surface)
                    .padding(.trailing, -(reach + Design.Radius.card))
                    .padding(.vertical, -14)
            } else {
                RoundedRectangle(cornerRadius: Design.Radius.card).fill(Design.canvas)
            }
        } else {
            RoundedRectangle(cornerRadius: Design.Radius.card)
                .fill(isSelected ? Design.tint : Design.surface)
        }
    }
}

/// Selected-row tab that opens on its right edge into the detail pane: rounded on the left,
/// with concave fillets top and bottom where it meets the pane.
struct ConnectedTab: Shape {
    var fillet: CGFloat
    var corner: CGFloat
    /// Same-colour strip that runs this far into the detail pane. Invisible against the
    /// pane, but when the tab reaches the pane's rounded top corner it fills the curve in.
    var intoPane: CGFloat = 0

    func path(in rect: CGRect) -> Path {
        let f = fillet
        let c = corner
        let right = rect.maxX - intoPane
        let top = rect.minY + f
        let bottom = rect.maxY - f
        var path = Path()
        path.move(to: CGPoint(x: right, y: rect.minY))
        path.addQuadCurve(to: CGPoint(x: right - f, y: top), control: CGPoint(x: right, y: top))
        path.addLine(to: CGPoint(x: rect.minX + c, y: top))
        path.addQuadCurve(to: CGPoint(x: rect.minX, y: top + c), control: CGPoint(x: rect.minX, y: top))
        path.addLine(to: CGPoint(x: rect.minX, y: bottom - c))
        path.addQuadCurve(to: CGPoint(x: rect.minX + c, y: bottom), control: CGPoint(x: rect.minX, y: bottom))
        path.addLine(to: CGPoint(x: right - f, y: bottom))
        path.addQuadCurve(to: CGPoint(x: right, y: rect.maxY), control: CGPoint(x: right, y: bottom))
        path.closeSubpath()
        if intoPane > 0 {
            path.addRect(CGRect(x: right, y: top, width: intoPane, height: max(0, bottom - top)))
        }
        return path
    }
}

/// Lets the connected tab draw past the list's right edge while still clipping top and bottom.
private struct ConnectorClip: ViewModifier {
    var reach: CGFloat?

    func body(content: Content) -> some View {
        if let reach {
            content
                .scrollClipDisabled()
                .clipShape(TrailingOverhang(overhang: reach + Design.Radius.card))
        } else {
            content
        }
    }
}

/// The list's own rect, plus the gap to the detail pane. In the gap the clip starts and
/// ends a corner radius in from the top and bottom, where the pane's edge is straight, so a
/// tab scrolled to the edge never shows a square corner beside the pane's rounded one.
private struct TrailingOverhang: Shape {
    var overhang: CGFloat
    var corner: CGFloat = Design.Radius.card
    func path(in rect: CGRect) -> Path {
        var path = Path(rect)
        path.addRect(CGRect(
            x: rect.maxX,
            // Top: flush with the detail pane's top edge. Bottom: stop a corner radius
            // short, where the pane's edge is still straight.
            y: rect.minY,
            width: overhang,
            height: max(0, rect.height - corner)
        ))
        return path
    }
}

extension EnvironmentValues {
    /// Duo landscape / book: gap between the turn list and the detail pane, which the
    /// selected row bridges. Nil elsewhere (plain cards).
    @Entry var turnListConnectorReach: CGFloat? = nil
}

/// Folded Duo: navigation-bar search field next to the episode title.
private struct DuoFoldedSearchableModifier: ViewModifier {
    var enabled: Bool
    @Binding var text: String

    @ViewBuilder
    func body(content: Content) -> some View {
        if enabled {
            content
                .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .automatic), prompt: "Search turns…")
        } else {
            content
        }
    }
}


/// Playhead marker only on the active row.
private struct ConditionalPlayheadMarker: ViewModifier {
    var active: Bool
    var progress: Double
    @Binding var markerY: CGFloat?

    func body(content: Content) -> some View {
        if active {
            content.playheadMarker(progress: progress, markerY: $markerY)
        } else {
            content
        }
    }
}
