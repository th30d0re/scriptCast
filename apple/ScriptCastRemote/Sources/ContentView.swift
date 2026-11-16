import SwiftUI

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
    @AppStorage("remoteEndpoint") private var endpoint = RemoteClient.defaultEndpoint
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass

    var body: some View {
        GeometryReader { geometry in
            if horizontalSizeClass == .regular && geometry.size.width >= 1000 {
                NavigationSplitView(columnVisibility: .constant(.all)) {
                    episodes()
                        .navigationSplitViewColumnWidth(min: 200, ideal: 240)
                } content: {
                    TurnTable(pushesSelection: false)
                        .navigationSplitViewColumnWidth(min: 300, ideal: 360)
                } detail: {
                    SelectedTurn()
                }
                .navigationSplitViewStyle(.balanced)
            } else if horizontalSizeClass == .regular && geometry.size.width >= 700 {
                NavigationSplitView(columnVisibility: .constant(.all)) {
                    episodes()
                } detail: {
                    NavigationStack {
                        TurnTable()
                    }
                }
                .navigationSplitViewStyle(.balanced)
            } else {
                NavigationStack {
                    episodes(pushesTurns: true)
                        .navigationDestination(isPresented: $model.showsTurns) {
                            TurnTable()
                        }
                }
            }
        }
        .environmentObject(model.player)
        .font(.scriptCast(.body))
        .overlay(alignment: .top) {
            if let message = model.errorMessage {
                ErrorBanner(message: message) { model.errorMessage = nil }
                    .padding()
            }
        }
        .sheet(isPresented: $model.showsSettings) {
            SettingsView(endpoint: $endpoint)
        }
    }

    private func episodes(pushesTurns: Bool = false) -> some View {
        EpisodeList(endpoint: endpoint, pushesTurns: pushesTurns)
            .toolbar {
                ToolbarItem(placement: .secondaryAction) {
                    Button { model.showsSettings = true } label: {
                        Label("Settings", systemImage: "gear")
                    }
                }
            }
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
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
        .shadow(radius: 5)
        .accessibilityElement(children: .combine)
    }
}
