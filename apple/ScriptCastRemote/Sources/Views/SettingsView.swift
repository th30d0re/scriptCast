import SwiftUI

struct SettingsView: View {
    @Binding var endpoint: String
    var isTab = false
    @Environment(\.dismiss) private var dismiss

    #if DEBUG
    @AppStorage("debugPosture") private var debugPosture = "automatic"
    @AppStorage("showPostureSensors") private var showPostureSensors = false
    #endif

    var body: some View {
        NavigationStack {
            Form {
                #if DEBUG
                Section("Layout preview") {
                    Picker("Posture", selection: $debugPosture) {
                        Text("Automatic").tag("automatic")
                        ForEach(PostureContext.Posture.allCases) { posture in
                            Text(posture.title).tag(posture.rawValue)
                        }
                    }
                    .pickerStyle(.menu)
                    Toggle("Show posture sensors", isOn: $showPostureSensors)
                    Text("Book and Laptop simulate a hinge when none is present. Tent shows the cover reading viewer. The sensor HUD shows hinge status, angle, division, gravity and classified posture.")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(Design.secondary)
                }
                #endif
                Section("Server") {
                    TextField("WebSocket endpoint", text: $endpoint)
                        .font(.scriptCast(.body))
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                    Text("Scan the QR under Pair on the Mac, or paste wss://your-mac.tailnet.ts.net/v1/ws")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(Design.secondary)
                }

                Section("Device Pairing") {
                    PairingPanel(endpoint: $endpoint, embedsInForm: true)
                        .listRowInsets(EdgeInsets(top: 10, leading: 16, bottom: 10, trailing: 16))
                    Text("Transfer connection to your iPad or iPhone Duo.")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(Design.secondary)
                }

                Section {
                } footer: {
                    AboutFooter()
                }
            }
            .navigationTitle("Settings")
            .toolbar {
                if !isTab {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { dismiss() }
                    }
                }
            }
        }
    }
}

private struct AboutFooter: View {
    @State private var showsAuthor = false

    private var versionLine: String {
        let info = Bundle.main.infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "Version \(version) (\(build))"
    }

    var body: some View {
        VStack(spacing: 4) {
            Text(versionLine)
            Text("Designed and developed by \(showsAuthor ? "Emmanuel Theodore" : "Eocon Technologies") 🧑🏾‍💻")
                .contentTransition(.opacity)
                .onTapGesture(count: 2) {
                    withAnimation(.easeInOut(duration: 0.2)) { showsAuthor.toggle() }
                }
        }
        .font(.scriptCast(.footnote))
        .foregroundStyle(Design.secondary)
        .frame(maxWidth: .infinity)
        .multilineTextAlignment(.center)
        .padding(.top, 8)
    }
}
