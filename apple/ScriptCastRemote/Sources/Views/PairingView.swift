import AVFoundation
import CoreImage.CIFilterBuiltins
import SwiftUI
import UIKit

/// Sheet chrome around the shared pairing panel (toolbar QR / deep links).
struct PairingView: View {
    @Binding var endpoint: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            PairingPanel(endpoint: $endpoint, onFinished: { dismiss() })
                .navigationTitle("Device Pairing")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { dismiss() }
                    }
                }
        }
    }
}

/// Shared Show QR / Scan QR UI used by the pairing sheet and Settings inline.
struct PairingPanel: View {
    @Binding var endpoint: String
    /// Called after a successful scan + connect (sheet dismisses; Settings stays).
    var onFinished: (() -> Void)? = nil
    /// When true, omit full-bleed backgrounds so the panel sits cleanly in a Form.
    var embedsInForm = false

    @EnvironmentObject private var model: AppModel

    enum Mode: String, CaseIterable, Identifiable {
        case show = "Show QR"
        case scan = "Scan QR"
        var id: String { rawValue }
    }

    @State private var mode: Mode = .scan
    @State private var hasCopied = false
    @State private var copyTrigger = 0
    @State private var scanFeedbackTrigger = 0
    @State private var pairedMessage: String?
    @State private var scanError: String?
    /// Gates the camera: Scan tab visible and panel on-screen.
    @State private var panelVisible = false

    private var scannerActive: Bool {
        panelVisible && mode == .scan && pairedMessage == nil
    }

    var body: some View {
        VStack(spacing: 0) {
            Picker("Mode", selection: $mode) {
                Label("Show QR", systemImage: "qrcode").tag(Mode.show)
                Label("Scan QR", systemImage: "qrcode.viewfinder").tag(Mode.scan)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, embedsInForm ? 0 : 16)
            .padding(.top, embedsInForm ? 4 : 12)
            .padding(.bottom, 8)

            if mode == .show {
                showQRView
            } else {
                scanQRView
            }
        }
        .frame(maxWidth: .infinity, alignment: .top)
        .sensoryFeedback(.success, trigger: copyTrigger)
        .sensoryFeedback(.success, trigger: scanFeedbackTrigger)
        .onAppear { panelVisible = true }
        .onDisappear { panelVisible = false }
    }

    @ViewBuilder
    private var showQRView: some View {
        let content = Group {
            if let address = PairingPayload.websocketEndpoint(from: endpoint) {
                showKnownAddress(address)
            } else {
                VStack(spacing: 12) {
                    Image(systemName: "qrcode")
                        .font(.system(size: embedsInForm ? 36 : 44))
                        .foregroundStyle(.secondary)
                    Text("No server address on this device yet")
                        .font(.scriptCast(.headline, weight: .semibold))
                    Text("On the Mac, choose Pair in scriptCast and scan that code. This screen will not offer a code until it has a real address.")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                    Button("Scan the Mac") { mode = .scan }
                        .buttonStyle(.borderedProminent)
                }
                .padding(.vertical, embedsInForm ? 12 : 28)
                .frame(maxWidth: .infinity)
            }
        }

        if embedsInForm {
            content
                .padding(.bottom, 4)
        } else {
            ScrollView {
                content
            }
            .background(Color(uiColor: .systemGroupedBackground))
        }
    }

    private func showKnownAddress(_ address: String) -> some View {
        VStack(spacing: embedsInForm ? 16 : 24) {
            VStack(spacing: 12) {
                QRCodePlatter(string: PairingPayload.qrPayload(for: address), side: embedsInForm ? 160 : 200)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("QR code encoding the server URL")

                Text("Scan from another iPad or iPhone Duo")
                    .font(.scriptCast(.headline, weight: .semibold))
                    .foregroundStyle(.primary)
                    .multilineTextAlignment(.center)

                if !embedsInForm {
                    Text("Open scriptCast Remote, tap Pair, and choose Scan QR. The system Camera app can open the link too.")
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 24)
                }
            }
            .padding(.top, embedsInForm ? 4 : 12)

            VStack(alignment: .leading, spacing: 12) {
                Text("Server URL")
                    .font(.scriptCast(.caption, weight: .semibold))
                    .foregroundStyle(.secondary)

                Text(address)
                    .font(.system(.subheadline, design: .monospaced))
                    .textSelection(.enabled)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))

                HStack(spacing: 12) {
                    Button {
                        copyEndpoint()
                    } label: {
                        Label(hasCopied ? "Copied!" : "Copy URL", systemImage: hasCopied ? "checkmark" : "doc.on.doc")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(hasCopied ? .green : .accentColor)

                    if !embedsInForm {
                        ShareLink(item: PairingPayload.qrPayload(for: address), subject: Text("scriptCast Remote URL")) {
                            Label("Share…", systemImage: "square.and.arrow.up")
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                    }
                }
            }
            .padding(embedsInForm ? 0 : 16)
            .background {
                if !embedsInForm {
                    RoundedRectangle(cornerRadius: 16)
                        .fill(Color(uiColor: .secondarySystemGroupedBackground))
                }
            }
            .padding(.horizontal, embedsInForm ? 0 : 16)

            if !embedsInForm {
                VStack(alignment: .leading, spacing: 10) {
                    Text("How to pair")
                        .font(.scriptCast(.caption, weight: .semibold))
                        .foregroundStyle(.secondary)

                    PairStep(number: "1", text: "Open scriptCast Remote on your iPad or iPhone Duo.")
                    PairStep(number: "2", text: "Tap the QR button or open Settings > Device Pairing.")
                    PairStep(number: "3", text: "Select \"Scan QR\" and point the camera at this screen.")
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16))
                .padding(.horizontal)
                .padding(.bottom, 24)
            }
        }
    }

    @ViewBuilder
    private var scanQRView: some View {
        let content = VStack(spacing: 16) {
            if let pairedMessage {
                VStack(spacing: 14) {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: embedsInForm ? 36 : 48))
                        .foregroundStyle(.green)
                    Text(pairedMessage)
                        .font(.scriptCast(.headline))
                        .multilineTextAlignment(.center)
                }
                .padding(embedsInForm ? 16 : 32)
                .frame(maxWidth: .infinity)
            } else {
                // Camera runs only while Scan is selected and the panel is on-screen
                // (`isActive` + onDisappear → panelVisible). Switching to Show QR stops it.
                PairingQRScanner(isActive: scannerActive) { code in
                    handleScannedCode(code)
                }
                .frame(maxWidth: .infinity)
                .frame(minHeight: embedsInForm ? 220 : 280)
                .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                .padding(.horizontal, embedsInForm ? 0 : 16)
                .padding(.top, embedsInForm ? 0 : 8)
                .accessibilityLabel("Camera preview for scanning a pairing QR code")

                Text("Point the camera at the Mac’s pairing QR code.")
                    .font(.scriptCast(.footnote))
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, embedsInForm ? 0 : 24)

                if let scanError {
                    Text(scanError)
                        .font(.scriptCast(.footnote))
                        .foregroundStyle(.red)
                        .multilineTextAlignment(.center)
                }

                Button {
                    pasteFromClipboard()
                } label: {
                    Label("Paste from Clipboard", systemImage: "doc.on.clipboard")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .padding(.horizontal, embedsInForm ? 0 : 24)
            }
        }

        if embedsInForm {
            content
                .padding(.bottom, 4)
                .task(id: scannerActive) {
                    guard scannerActive else { return }
                    _ = await AVCaptureDevice.requestAccess(for: .video)
                }
        } else {
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Color(uiColor: .systemGroupedBackground))
                .task(id: scannerActive) {
                    guard scannerActive else { return }
                    _ = await AVCaptureDevice.requestAccess(for: .video)
                }
        }
    }

    private func copyEndpoint() {
        UIPasteboard.general.string = PairingPayload.websocketEndpoint(from: endpoint) ?? endpoint
        hasCopied = true
        copyTrigger += 1
        Task {
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            hasCopied = false
        }
    }

    private func pasteFromClipboard() {
        guard let string = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines),
              !string.isEmpty else { return }
        handleScannedCode(string)
    }

    private func handleScannedCode(_ raw: String) {
        guard pairedMessage == nil else { return }
        guard let cleanURL = PairingPayload.websocketEndpoint(from: raw) else {
            scanError = "That code is not a scriptCast server address."
            return
        }
        scanError = nil
        endpoint = cleanURL
        scanFeedbackTrigger += 1
        pairedMessage = "Paired. Connecting…"

        Task {
            await model.connect(endpoint: cleanURL)
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            if let onFinished {
                onFinished()
            } else {
                pairedMessage = nil
            }
        }
    }
}

enum PairingPayload {
    static func qrPayload(for websocketURL: String) -> String {
        var components = URLComponents()
        components.scheme = "scriptcast"
        components.host = "pair"
        components.queryItems = [URLQueryItem(name: "url", value: websocketURL)]
        return components.string ?? websocketURL
    }

    /// A `scriptcast://pair?url=` payload, or a bare `ws`/`wss` URL.
    /// The placeholder stored before the first pair is rejected.
    static func websocketEndpoint(from raw: String) -> String? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let candidate: String
        if let components = URLComponents(string: trimmed),
           components.scheme?.lowercased() == "scriptcast",
           components.host?.lowercased() == "pair" {
            guard let value = components.queryItems?.first(where: { $0.name == "url" })?.value,
                  !value.isEmpty else { return nil }
            candidate = value
        } else {
            candidate = trimmed
        }
        guard candidate != RemoteClient.defaultEndpoint,
              let url = URL(string: candidate),
              let scheme = url.scheme?.lowercased(),
              scheme == "ws" || scheme == "wss",
              let host = url.host,
              !host.isEmpty else { return nil }
        return candidate
    }
}

private struct QRCodePlatter: View {
    let string: String
    var side: CGFloat = 200
    private let context = CIContext()

    var body: some View {
        Group {
            if let image = renderQR(from: string) {
                Image(uiImage: image)
                    .interpolation(.none)
                    .resizable()
                    .scaledToFit()
                    .frame(width: side, height: side)
            } else {
                ContentUnavailableView("Invalid URL", systemImage: "exclamationmark.triangle")
                    .frame(width: side, height: side)
            }
        }
        .padding(16)
        .background(Color.white, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .shadow(color: .black.opacity(0.10), radius: 10, y: 4)
    }

    private func renderQR(from text: String) -> UIImage? {
        guard !text.isEmpty,
              let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let outputCI = filter.outputImage else { return nil }
        let scale = 10.0
        let transformed = outputCI.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        guard let cg = context.createCGImage(transformed, from: transformed.extent) else { return nil }
        return UIImage(cgImage: cg)
    }
}

private struct PairStep: View {
    let number: String
    let text: String

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Text(number)
                .font(.scriptCast(.caption, weight: .bold))
                .foregroundStyle(.white)
                .frame(width: 20, height: 20)
                .background(Circle().fill(Color.accentColor))
            Text(text)
                .font(.scriptCast(.subheadline))
                .foregroundStyle(.primary)
        }
    }
}
