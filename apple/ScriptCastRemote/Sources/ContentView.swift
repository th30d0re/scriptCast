import SwiftUI

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
    @AppStorage("remoteEndpoint") private var endpoint = RemoteClient.defaultEndpoint
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @State private var showsEpisodeBrowser = false
    @State private var selectedTab = NavigationTab.episodes
    /// Light mode: spectrogram on the inner display; outer selfie feeds the accessory viewer.
    @State private var lightMode = false
    @State private var lightAccessoryEnabled = false
    @State private var cameraAccessoryAvailable = false
    @State private var showsLightPreview = true
    @StateObject private var tentCapture = TentCaptureSession()
    private enum NavigationTab: Hashable { case episodes, settings }

    private var tentDiagnostics: TentSurfaceDiagnostics {
        TentSurfaceDiagnostics(
            cameraAuth: tentCapture.authorizationLabel,
            captureState: tentCapture.captureState,
            tentCamName: tentCapture.tentCamName,
            deviceLines: tentCapture.deviceLines,
            accessoryAvailable: cameraAccessoryAvailable,
            accessoryEnabled: lightAccessoryEnabled
        )
    }

    private var duoLightModeBinding: Binding<Bool>? {
        DeviceKind.isDuo ? $lightMode : nil
    }

    var body: some View {
        PostureLayout { context in
            Group {
                if DeviceKind.isCompactPhone {
                    // Regular iPhone: its own single-stack layout (no posture logic).
                    CompactPhoneRoot(endpoint: endpoint)
                } else if lightMode && DeviceKind.isDuo {
                    lightModeView
                } else if context.posture == .tent {
                    tentViewer(context: context)
                } else if horizontalSizeClass == .regular && context.posture != .folded {
                    episodeLayout(context: context)
                } else {
                    TabView(selection: $selectedTab) {
                        Tab("Episodes", systemImage: "list.bullet", value: NavigationTab.episodes) {
                            PostureLayout { local in
                                episodeLayout(context: local)
                            }
                        }
                        Tab("Settings", systemImage: "gearshape", value: NavigationTab.settings) {
                            SettingsView(endpoint: $endpoint, isTab: true)
                        }
                    }
                    .environment(\.usesSystemTabs, true)
                    // Duo folded (and compact): fill behind the vertical system bar / status.
                    .background(Design.canvas.ignoresSafeArea())
                }
            }
            .onChange(of: lightMode) { _, on in
                if on {
                    showsLightPreview = true
                    lightAccessoryEnabled = false
                    tentCapture.start(preference: .outerSelfie)
                } else {
                    lightAccessoryEnabled = false
                    cameraAccessoryAvailable = false
                    tentCapture.stop()
                }
            }
        }
        .environment(\.tentSurfaceDiagnostics, tentDiagnostics)
        .environmentObject(model.player)
        .tint(Design.accent)
        .foregroundStyle(Design.ink)
        .background(Design.canvas)
        .font(.scriptCast(.body))
        .sheet(isPresented: $model.showsJobs) { JobsPanel() }
        // Picking an episode in the browser closes it.
        .onChange(of: model.episode?.episodeID) { _, _ in showsEpisodeBrowser = false }
        .sheet(isPresented: $showsEpisodeBrowser) {
            NavigationStack {
                episodes()
                    .toolbar {
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Done") { showsEpisodeBrowser = false }
                        }
                    }
            }
        }
        .sheet(isPresented: $model.showsSettings) {
            SettingsView(endpoint: $endpoint)
        }
        .sheet(isPresented: $model.showsPairing) {
            PairingView(endpoint: $endpoint)
        }
        .onOpenURL { url in
            guard let address = PairingPayload.websocketEndpoint(from: url.absoluteString) else { return }
            endpoint = address
            model.showsPairing = false
            Task { await model.connect(endpoint: address) }
        }
    }

    private func episodeLayout(context: PostureContext) -> some View {
        // Duo bottom waveform player: folded, flat landscape, book — yes;
        // flat portrait and laptop — no (centre band replaces it).
        // Duo player floats like iPad (8 pt gap, concentric corners). Flat landscape
        // + book: overlay on the detail pane only. Folded: full-width floating overlay.
        Group {
            if context.hingeFrame != nil {
                hingedLayout(context)
                    .environment(\.duoBottomPlayerClearance, duoPlayerClearance(context))
                    .safeAreaInset(edge: .bottom) {
                        if !DeviceKind.isDuo {
                            miniPlayer
                        }
                    }
            } else if DeviceKind.isDuo, context.posture != .folded,
                      !PostureContext.isWindowLandscape(context.size) {
                // Duo unfolded portrait: the regular-iPhone layout (reading + turn rail).
                CompactPhoneRoot(endpoint: endpoint)
            } else if DeviceKind.isDuo {
                // Duo landscape without hinge division: unfolded flat chrome only.
                // Closed cover landscape is classified as tent and never reaches here.
                // Folded: flush safeAreaInset. Landscape split: detail floating overlay.
                let folded = context.posture == .folded
                flatLayout(size: context.size, folded: folded)
                    .environment(\.duoBottomPlayerClearance, duoPlayerClearance(context))
                    .environment(
                        \.scrollBottomClearance,
                        showsDuoBottomPlayer(context) && !duoDetailAnchoredPlayer(context)
                            ? (folded ? MiniPlayer.duoFlushScrollClearance : MiniPlayer.duoBottomClearance)
                            : 0
                    )
                    .safeAreaInset(edge: .bottom, spacing: 0) {
                        if folded, showsDuoBottomPlayer(context) {
                            duoFlushPlayer
                        }
                    }
            } else {
                // iPad split uses a floating glass overlay inside ipadOrPhoneFlatLayout.
                // Compact phone keeps a reserved safeAreaInset. iPad path untouched.
                flatLayout(size: context.size, folded: context.posture == .folded)
                    .safeAreaInset(edge: .bottom) {
                        if horizontalSizeClass != .regular {
                            miniPlayer
                        }
                    }
            }
        }
        .overlay(alignment: .topLeading) {
            if let message = model.errorMessage {
                let pane = context.hingeFrame == nil ? CGRect(origin: .zero, size: context.size) : context.panes.first
                ErrorBanner(message: message) { model.errorMessage = nil }
                    .padding(Design.Spacing.regular)
                    .frame(width: pane.width)
                    .offset(x: pane.minX, y: pane.minY)
            }
        }
    }

    /// Duo postures that show the bottom waveform mini player.
    private func showsDuoBottomPlayer(_ context: PostureContext) -> Bool {
        switch context.posture {
        case .folded, .book:
            return true
        case .flat:
            return PostureContext.isWindowLandscape(context.size)
        case .laptop, .tent:
            return false
        }
    }

    /// Flat landscape + book: player lives under the detail pane only (not the turn list).
    private func duoDetailAnchoredPlayer(_ context: PostureContext) -> Bool {
        guard DeviceKind.isDuo, showsDuoBottomPlayer(context) else { return false }
        switch context.posture {
        case .book:
            return true
        case .flat:
            return PostureContext.isWindowLandscape(context.size)
        default:
            return false
        }
    }

    /// Corner-filter raise — unused while folded filter is in the top bar; keep 0 for floating player.
    private func duoPlayerClearance(_ context: PostureContext) -> CGFloat {
        _ = context
        return 0
    }

    /// Duo landscape / book: floating with 8 pt gap + full concentric corners.
    @ViewBuilder
    private var duoFloatingPlayer: some View {
        if model.episode != nil && model.player.currentTurnID != nil {
            MiniPlayer(style: .duoFloating)
                .padding(.horizontal, MiniPlayer.iPadFloatingEdgeInset)
                .padding(.bottom, MiniPlayer.iPadFloatingEdgeInset)
                .frame(maxWidth: .infinity)
        }
    }

    /// Duo folded: inset glass only (Settings-matched horizontal margin); no bar chrome behind it.
    @ViewBuilder
    private var duoFlushPlayer: some View {
        if model.episode != nil && model.player.currentTurnID != nil {
            MiniPlayer(style: .duoFlush)
                .frame(maxWidth: .infinity)
                // Keep the safeAreaInset from painting a second solid strip behind the glass.
                .background(Color.clear)
        }
    }

    @ViewBuilder
    private func flatLayout(size: CGSize, folded: Bool) -> some View {
        if DeviceKind.isDuo {
            // Duo must never enter ipadOrPhoneFlatLayout's width/landscape splits.
            if !folded && horizontalSizeClass == .regular && size.width >= 600 {
                duoFlatLayout(size: size)
            } else {
                NavigationStack {
                    // DuoPlaybackToolbar lives on EpisodeList / TurnTable only — not here
                    // (avoids duplicate play/+15 in the folded system bar).
                    episodes(pushesTurns: true)
                        .navigationDestination(isPresented: $model.showsTurns) { TurnTable() }
                }
                // Folded closed portrait: canvas past status + system bar safe areas.
                .background {
                    if folded {
                        Design.canvas.ignoresSafeArea()
                    }
                }
            }
        } else {
            ipadOrPhoneFlatLayout(size: size, folded: folded)
        }
    }

    /// iPad / non-Duo phone flat layout. Not reachable on Duo.
    private func ipadOrPhoneFlatLayout(size: CGSize, folded: Bool) -> some View {
        let useSplit = (!folded && horizontalSizeClass == .regular && size.width >= 600)
            || (size.width >= 500 && size.width > size.height)
        return VStack(spacing: 0) {
            if useSplit {
                AppHeaderBar(
                    endpoint: endpoint,
                    browseEpisodes: { showsEpisodeBrowser = true }
                )
                Group {
                  if model.episode == nil {
                    NavigationStack {
                        EpisodeList(endpoint: endpoint, showsToolbar: false)
                            .toolbarBackground(Design.canvas, for: .navigationBar)
                            .background(Design.canvas.ignoresSafeArea())
                    }
                  } else {
                    // Same as Duo unfolded landscape: turn list joined to the detail.
                    NavigationStack {
                        HStack(spacing: Design.Spacing.regular) {
                            TurnTable(
                                pushesSelection: false,
                                showsToolbar: false,
                                embedsInOuterNavigation: true
                            )
                            .frame(width: min(400, max(300, size.width * 0.32)))
                            .background(Design.canvas)
                            .environment(\.turnListConnectorReach, Design.Spacing.regular)
                            .zIndex(1)

                            SelectedTurn(showsToolbar: false)
                                .frame(maxWidth: .infinity)
                                .cardColumn()
                        }
                        .toolbar(.hidden, for: .navigationBar)
                        .background(Design.canvas.ignoresSafeArea())
                    }
                  }
                }
                .environment(\.scrollBottomClearance, MiniPlayer.iPadFloatingScrollClearance)
                .ignoresSafeArea(edges: .bottom)
                .padding(.horizontal, Design.Spacing.regular)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .overlay(alignment: .bottom) {
                    MiniPlayer(style: .iPadFloating)
                        .padding(.horizontal, MiniPlayer.iPadFloatingEdgeInset)
                        .padding(.bottom, MiniPlayer.iPadFloatingEdgeInset)
                }
            } else {
                NavigationStack {
                    episodes(pushesTurns: true)
                        .navigationDestination(isPresented: $model.showsTurns) { TurnTable() }
                        .toolbar { DuoPlaybackToolbar() }
                }
            }
        }
    }

    /// Duo unfolded landscape: status dot in system bar; panes hug full height.
    private func duoFlatLayout(size: CGSize) -> some View {
        NavigationStack {
            HStack(spacing: Design.Spacing.regular) {
                Group {
                    if model.episode == nil {
                        EpisodeList(endpoint: endpoint, showsToolbar: false)
                    } else {
                        TurnTable(
                            pushesSelection: false,
                            showsToolbar: false,
                            browseEpisodes: { showsEpisodeBrowser = true },
                            embedsInOuterNavigation: true
                        )
                    }
                }
                .frame(width: 300)
                // Canvas, unclipped: the selected row bridges the gap into the detail.
                .background(Design.canvas)
                .environment(\.turnListConnectorReach, Design.Spacing.regular)
                .ignoresSafeArea(edges: .bottom)
                .zIndex(1)

                SelectedTurn(showsToolbar: false)
                    .environment(\.scrollBottomClearance, MiniPlayer.duoBottomClearance)
                    .overlay(alignment: .bottom) {
                        // Flat landscape: floating under detail pane only.
                        duoFloatingPlayer
                    }
                    .frame(minWidth: 0, maxWidth: .infinity)
                    .cardColumn()
                    .ignoresSafeArea(edges: .bottom)
            }
            .padding(.leading, Design.Spacing.regular)
            .padding(.trailing, 8)
            .ignoresSafeArea(edges: .bottom)
            // One canvas behind both columns and the bars, like the iPad.
            .background(Design.canvas.ignoresSafeArea())
            .toolbar {
                EpisodeActionsToolbar(
                    browseEpisodes: { showsEpisodeBrowser = true },
                    includesSettings: true,
                    includesStatusDot: true,
                    lightMode: duoLightModeBinding,
                    endpoint: endpoint
                )
                DuoPlaybackToolbar()
            }
        }
    }

    /// Duo flat portrait: reading / centre band / plain turns. Connected pill in top bar.
    private func duoPortraitLaptopLayout() -> some View {
        NavigationStack {
            VStack(spacing: 0) {
                if model.episode == nil {
                    episodes()
                } else {
                    CompactReadingView()
                        .frame(maxHeight: .infinity)
                    LaptopDeck()
                    TurnTable(
                        pushesSelection: false,
                        showsToolbar: false,
                        embedsInOuterNavigation: true
                    )
                    .frame(maxHeight: .infinity)
                }
            }
            .toolbar {
                EpisodeActionsToolbar(
                    browseEpisodes: { showsEpisodeBrowser = true },
                    includesSettings: true,
                    includesStatusPill: true,
                    lightMode: duoLightModeBinding,
                    endpoint: endpoint
                )
                // Centre-band transport only — no floating play/+15 pill.
            }
        }
    }

    private func hingedLayout(_ context: PostureContext) -> some View {
        NavigationStack {
            PostureLayout { local in
                let vertical = local.hingeFrame.map { $0.height > $0.width } ?? false
                PosturePanes(
                    context: local,
                    firstLeadingInset: DeviceKind.isDuo && vertical ? 12 : 0,
                    secondTrailingInset: DeviceKind.isDuo && vertical ? 8 : 0,
                    clipsFirst: !(DeviceKind.isDuo && vertical)
                ) {
                    if vertical {
                        if model.episode == nil { episodes() }
                        else {
                            TurnTable(
                                pushesSelection: false,
                                showsToolbar: false,
                                embedsInOuterNavigation: DeviceKind.isDuo
                            )
                            .environment(
                                \.turnListConnectorReach,
                                DeviceKind.isDuo
                                    ? max(0, local.panes.second.minX - local.panes.first.maxX)
                                    : nil
                            )
                        }
                    } else {
                        CompactReadingView()
                    }
                } second: {
                    if vertical {
                        // Book: floating player stays in the right half, never crosses the hinge.
                        SelectedTurn(showsToolbar: false)
                            .environment(
                                \.scrollBottomClearance,
                                DeviceKind.isDuo ? MiniPlayer.duoBottomClearance : 0
                            )
                            .overlay(alignment: .bottom) {
                                if DeviceKind.isDuo {
                                    duoFloatingPlayer
                                }
                            }
                    } else {
                        VStack(spacing: 0) {
                            LaptopDeck()
                            TurnTable(
                                pushesSelection: false,
                                showsToolbar: false,
                                embedsInOuterNavigation: DeviceKind.isDuo
                            )
                            .frame(maxHeight: .infinity)
                        }
                    }
                }
            }
            .ignoresSafeArea(edges: DeviceKind.isDuo ? .bottom : [])
            .toolbar {
                EpisodeActionsToolbar(
                    browseEpisodes: { showsEpisodeBrowser = true },
                    includesSettings: DeviceKind.isDuo,
                    includesStatusDot: DeviceKind.isDuo,
                    lightMode: duoLightModeBinding,
                    endpoint: endpoint
                )
                DuoPlaybackToolbar()
            }
            .navigationTitle(DeviceKind.isDuo ? "" : "scriptCast Remote")
            .navigationBarTitleDisplayMode(.inline)
        }
    }

    /// Inner display = full-brightness spectrogram light; accessory = reading viewer on outer.
    @ViewBuilder
    private var lightModeView: some View {
        TentCastView(
            showsDismissChrome: false,
            onBackgroundTap: { lightMode = false }
        )
        .overlay(alignment: .bottomLeading) {
            if showsLightPreview, tentCapture.isAuthorized {
                TentCameraPreview(session: tentCapture.session)
                    .frame(width: 120, height: 90)
                    .padding(Design.Spacing.regular)
                    .accessibilityLabel("Camera preview")
                    .onTapGesture { showsLightPreview = false }
            }
        }
        .modifier(LightModeAccessoryModifier(
            isEnabled: $lightAccessoryEnabled,
            isAvailable: $cameraAccessoryAvailable,
            lightMode: $lightMode,
            model: model
        ))
    }

    @ViewBuilder
    private func tentViewer(context _: PostureContext) -> some View {
        // Automatic tent: reading viewer on the cover. Light mode owns the camera path.
        NavigationStack {
            CompactReadingView(isViewer: true)
                .id(model.player.currentTurnID)
                // No title: the tent viewer is just the reading text on the glow.
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    // No list.bullet — tent stays on the current turn; Settings only.
                    ToolbarItem(placement: .primaryAction) {
                        Button("Settings", systemImage: "gear") { model.showsSettings = true }
                    }
                    // Full transport: previous, −15, play/pause, +15, next.
                    DuoFullPlaybackToolbar()
                }
        }
        // The tent viewer is always dark (navy glow): title and bar controls too.
        .environment(\.colorScheme, .dark)
    }

    @ViewBuilder
    private var miniPlayer: some View {
        if model.episode != nil && model.player.currentTurnID != nil {
            MiniPlayer()
                .frame(maxWidth: .infinity)
        }
    }

    private func episodes(pushesTurns: Bool = false) -> some View {
        EpisodeList(endpoint: endpoint, pushesTurns: pushesTurns)
    }
}

/// Light mode: camera-capture accessory draws the reading viewer on the outer display.
private struct LightModeAccessoryModifier: ViewModifier {
    @Binding var isEnabled: Bool
    @Binding var isAvailable: Bool
    @Binding var lightMode: Bool
    var model: AppModel

    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 27.1, *) {
            content.sceneAccessory {
                CameraCaptureAccessory(isEnabled: $isEnabled) {
                    CompactReadingView(isViewer: true)
                        .environmentObject(model)
                        .environmentObject(model.player)
                }
                .onAvailabilityChange { available in
                    isAvailable = available
                    // Enable as soon as available while Light mode is on.
                    if lightMode, available {
                        isEnabled = true
                    }
                }
            }
        } else {
            content
        }
    }
}

private struct AppHeaderBar: View {
    @EnvironmentObject private var model: AppModel
    let endpoint: String
    /// iPad: opens the episode list (in the trailing actions).
    var browseEpisodes: (() -> Void)?
    @State private var showsConnection = false

    private var macName: String {
        ConnectionStatusStyle.macName(from: endpoint)
    }

    var body: some View {
        HStack(alignment: .center) {
            VStack(alignment: .leading, spacing: Design.Spacing.small) {
                Text("scriptCast Remote")
                    .font(.scriptCast(.headline, weight: .bold))
                Text(model.tailnetLogin.map { "\($0) · Signed in with Tailscale" } ?? "Signed in with Tailscale")
                    .font(.scriptCast(.caption2))
                    .foregroundStyle(Design.secondary)
            }
            .lineLimit(1)
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
            .layoutPriority(-1)
            headerCapsule
            trailingActions
        }
        .padding(.horizontal, Design.Spacing.regular)
        .padding(.vertical, 8)
        .background(Design.canvas)
    }

    /// Tapping the Connected capsule shows the Mac name, pairing QR and reload.
    @ViewBuilder
    private var headerCapsule: some View {
        let button = Button { showsConnection = true } label: { headerActions }
            .buttonStyle(.plain)
            .accessibilityHint("Shows device pairing and reload")
            .popover(isPresented: $showsConnection) {
                VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                    Text(macName)
                        .font(.scriptCast(.headline, weight: .semibold))
                        .lineLimit(1)
                        .minimumScaleFactor(0.5)
                    Button {
                        showsConnection = false
                        model.showsPairing = true
                    } label: {
                        Label("QR Code", systemImage: "qrcode")
                    }
                    .buttonStyle(.bordered)
                    Button {
                        showsConnection = false
                        Task { await model.reloadCurrentEpisode() }
                    } label: {
                        Label("Reload episode", systemImage: "arrow.clockwise")
                    }
                    .buttonStyle(.bordered)
                    .disabled(model.episode == nil)
                }
                .padding(Design.Spacing.regular)
                .frame(minWidth: 260, alignment: .leading)
            }
        if #available(iOS 26.0, *) {
            button.glassEffect(.regular.interactive(), in: Capsule())
        } else {
            button.background(Design.glass, in: Capsule())
        }
    }

    private var headerActions: some View {
        HStack(spacing: Design.Spacing.small) {
            ConnectionStatusPill(state: model.connectionState)
            Text(macName)
                .font(.scriptCast(.caption, weight: .semibold))
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: 220)
                .padding(.horizontal, Design.Spacing.extraLarge)
        }
        .padding(4)
        .fixedSize(horizontal: true, vertical: false)
    }

    private var trailingActions: some View {
        EpisodeHeaderActions(browseEpisodes: browseEpisodes)
    }
}

private extension View {
    func cardColumn() -> some View {
        background(Design.surface, in: RoundedRectangle(cornerRadius: Design.Radius.card))
            .clipShape(RoundedRectangle(cornerRadius: Design.Radius.card))
    }
}

private struct ErrorBanner: View {
    let message: String
    let dismiss: () -> Void

    var body: some View {
        HStack {
            Image(systemName: "exclamationmark.triangle.fill")
            Text(message)
                .font(.scriptCast(.callout))
            Spacer()
            Button("Dismiss", action: dismiss)
        }
        .padding()
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Design.Radius.card))
        .shadow(radius: 5)
        .accessibilityElement(children: .combine)
    }
}

