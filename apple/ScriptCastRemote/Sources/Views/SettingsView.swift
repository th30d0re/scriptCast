import SwiftUI

struct SettingsView: View {
    @Binding var endpoint: String
    var isTab = false
    @Environment(\.dismiss) private var dismiss

    @State private var showsPairing = false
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
                    Button {
                        showsPairing = true
                    } label: {
                        Label("Pair Device (QR Code / URL)", systemImage: "qrcode")
                    }
                    Text("Transfer connection to your iPad or iPhone Duo.")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(Design.secondary)
                }
            }
            .navigationTitle("Settings")
            .sheet(isPresented: $showsPairing) {
                PairingView(endpoint: $endpoint)
            }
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
