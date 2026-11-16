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
    /// iPad only: hide the Episodes sidebar (`.doubleColumn` vs `.all`).
    @AppStorage("ipadEpisodesHidden") private var ipadEpisodesHidden = false

    private enum NavigationTab: Hashable { case episodes, settings }

    private var ipadColumnVisibility: Binding<NavigationSplitViewVisibility> {
        Binding(
            get: { ipadEpisodesHidden ? .doubleColumn : .all },
            set: { newValue in
                ipadEpisodesHidden = newValue != .all
            }
        )
    }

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
                if lightMode && DeviceKind.isDuo {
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
        Group {
            if context.hingeFrame != nil {
                hingedLayout(context)
                    .safeAreaInset(edge: .bottom) {
                        if !DeviceKind.isDuo { miniPlayer }
                    }
            } else if DeviceKind.isDuo, context.posture != .folded,
                      !PostureContext.isWindowLandscape(context.size) {
                // Duo cover/inner portrait only — never the width-based landscape split.
                duoPortraitLaptopLayout()
            } else if DeviceKind.isDuo {
                // Duo landscape without hinge division: unfolded flat chrome only.
                // Closed cover landscape is classified as tent and never reaches here.
                flatLayout(size: context.size, folded: context.posture == .folded)
                    .safeAreaInset(edge: .bottom) {
                        if context.posture == .folded { miniPlayer }
                    }
            } else {
                flatLayout(size: context.size, folded: context.posture == .folded)
                    .safeAreaInset(edge: .bottom) {
                        miniPlayer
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

    @ViewBuilder
    private func flatLayout(size: CGSize, folded: Bool) -> some View {
        if DeviceKind.isDuo {
            // Duo must never enter ipadOrPhoneFlatLayout's width/landscape splits.
            if !folded && horizontalSizeClass == .regular && size.width >= 600 {
                duoFlatLayout(size: size)
            } else {
                NavigationStack {
                    episodes(pushesTurns: true)
                        .navigationDestination(isPresented: $model.showsTurns) { TurnTable() }
                        .toolbar { DuoPlaybackToolbar() }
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
                    toggleEpisodesSidebar: {
                        withAnimation(.snappy) { ipadEpisodesHidden.toggle() }
                    },
                    episodesSidebarHidden: ipadEpisodesHidden,
                    browseEpisodes: size.width < 1200 ? { showsEpisodeBrowser = true } : nil
                )
                NavigationSplitView(columnVisibility: ipadColumnVisibility) {
                    NavigationStack {
                        EpisodeList(endpoint: endpoint, showsToolbar: false)
                    }
                    // The header's sidebar.left button is the only toggle.
                    .toolbar(removing: .sidebarToggle)
                    .navigationSplitViewColumnWidth(min: 220, ideal: 260, max: 320)
                } content: {
                    NavigationStack {
                        TurnTable(pushesSelection: false, showsToolbar: false)
                    }
                    .navigationSplitViewColumnWidth(min: 280, ideal: 400, max: 520)
                } detail: {
                    NavigationStack {
                        SelectedTurn(showsToolbar: false)
                    }
                }
                .navigationSplitViewStyle(.balanced)
                .padding(.horizontal, Design.Spacing.regular)
                .padding(.bottom, Design.Spacing.regular)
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
                .cardColumn()
                .ignoresSafeArea(edges: .bottom)

                SelectedTurn(showsToolbar: false)
                    .frame(minWidth: 0, maxWidth: .infinity)
                    .cardColumn()
                    .ignoresSafeArea(edges: .bottom)
            }
            .padding(.leading, Design.Spacing.regular)
            .padding(.trailing, 8)
            .ignoresSafeArea(edges: .bottom)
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
                    secondTrailingInset: DeviceKind.isDuo && vertical ? 8 : 0
                ) {
                    if vertical {
                        if model.episode == nil { episodes() }
                        else {
                            TurnTable(
                                pushesSelection: false,
                                showsToolbar: false,
                                embedsInOuterNavigation: DeviceKind.isDuo
                            )
                        }
                    } else {
                        CompactReadingView()
                    }
                } second: {
                    if vertical {
                        SelectedTurn(showsToolbar: false)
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
                .navigationTitle("Now playing")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    postureToolbar
                    DuoPlaybackToolbar()
                }
        }
    }

    @ToolbarContentBuilder
    private var postureToolbar: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button("Episodes", systemImage: "list.bullet") { showsEpisodeBrowser = true }
        }
        ToolbarItem(placement: .primaryAction) {
            Button("Settings", systemImage: "gear") { model.showsSettings = true }
        }
    }

    @ViewBuilder
    private var miniPlayer: some View {
        if model.episode != nil && model.player.currentTurnID != nil { MiniPlayer() }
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
    /// iPad: toggle Episodes sidebar (before the title).
    var toggleEpisodesSidebar: (() -> Void)?
    var episodesSidebarHidden = false
    var browseEpisodes: (() -> Void)?

    private var macName: String {
        ConnectionStatusStyle.macName(from: endpoint)
    }

    var body: some View {
        HStack(alignment: .center) {
            if let toggleEpisodesSidebar {
                Button(action: toggleEpisodesSidebar) {
                    Label(
                        episodesSidebarHidden ? "Show Episodes" : "Hide Episodes",
                        systemImage: "sidebar.left"
                    )
                }
                .labelStyle(.iconOnly)
                .accessibilityLabel(episodesSidebarHidden ? "Show Episodes column" : "Hide Episodes column")
            }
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

    @ViewBuilder
    private var headerCapsule: some View {
        if #available(iOS 26.0, *) {
            headerActions
                .glassEffect(.regular, in: Capsule())
        } else {
            headerActions
                .background(Design.glass, in: Capsule())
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

