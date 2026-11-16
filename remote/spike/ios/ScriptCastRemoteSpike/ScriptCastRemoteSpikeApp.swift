import SwiftUI
import Network
import AVFoundation

@main
struct ScriptCastRemoteSpikeApp: App {
    var body: some Scene {
        WindowGroup {
            ContentView()
        }
    }
}

@MainActor
final class RemoteModel: ObservableObject {
    @Published var log: [String] = []
    private var connection: NWConnection?

    func connect(_ value: String) {
        guard let url = URL(string: value),
              url.host != nil,
              url.scheme == "wss" || url.scheme == "ws" else {
            log.append("Invalid WebSocket URL")
            return
        }
        connection?.cancel()
        let options = NWProtocolWebSocket.Options()
        options.autoReplyPing = true
        let parameters = NWParameters(
            tls: url.scheme == "wss" ? NWProtocolTLS.Options() : nil,
            tcp: NWProtocolTCP.Options()
        )
        parameters.defaultProtocolStack.applicationProtocols.insert(options, at: 0)
        let connection = NWConnection(to: .url(url), using: parameters)
        self.connection = connection
        connection.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in
                guard let self, self.connection === connection else { return }
                switch state {
                case .ready:
                    self.log.append("Connected")
                    self.sendHello(connection)
                    self.receive(connection)
                case .failed(let error):
                    self.log.append("Connection: \(error)")
                default:
                    break
                }
            }
        }
        log.append("Connecting to \(url)")
        connection.start(queue: .main)
    }

    private func sendHello(_ connection: NWConnection) {
        let metadata = NWProtocolWebSocket.Metadata(opcode: .text)
        let context = NWConnection.ContentContext(identifier: "hello", metadata: [metadata])
        connection.send(
            content: Data("hello".utf8),
            contentContext: context,
            isComplete: true,
            completion: .contentProcessed { [weak self] error in
                Task { @MainActor in
                    if let error {
                        self?.log.append("Send: \(error)")
                    }
                }
            }
        )
    }

    private func receive(_ connection: NWConnection) {
        connection.receiveMessage { [weak self] data, context, _, error in
            let opcode = (context?.protocolMetadata(
                definition: NWProtocolWebSocket.definition
            ) as? NWProtocolWebSocket.Metadata)?.opcode
            Task { @MainActor in
                guard let self, self.connection === connection else { return }
                if let error {
                    self.log.append("Receive: \(error)")
                    return
                }
                if opcode == .close {
                    self.log.append("Closed")
                    connection.cancel()
                    return
                }
                if let data, opcode == .text {
                    self.log.append("Echo: \(String(decoding: data, as: UTF8.self))")
                }
                self.receive(connection)
            }
        }
    }
}

struct ContentView: View {
    @StateObject private var remote = RemoteModel()
    @State private var wsURL = "wss://HOST.ts.net/v1/ws"
    @State private var audioURL = "https://HOST.ts.net/v1/audio/example.wav?t=TOKEN"
    @State private var player: AVPlayer?

    var body: some View {
        NavigationStack {
            Form {
                Section("Remote") {
                    TextField("WebSocket URL", text: $wsURL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Connect") {
                        remote.connect(wsURL)
                    }
                }
                Section("Audio") {
                    TextField("Audio URL", text: $audioURL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Play") {
                        guard let url = URL(string: audioURL) else { return }
                        player?.pause()
                        let newPlayer = AVPlayer(url: url)
                        player = newPlayer
                        newPlayer.play()
                    }
                    Button("Seek to 50%") {
                        guard let item = player?.currentItem else { return }
                        let seconds = item.duration.seconds
                        guard seconds.isFinite, seconds > 0 else { return }
                        player?.seek(to: CMTime(seconds: seconds / 2, preferredTimescale: 600))
                    }
                }
                Section("Log") {
                    ForEach(Array(remote.log.enumerated()), id: \.offset) { _, line in
                        Text(line).font(.caption.monospaced())
                    }
                }
            }
            .navigationTitle("scriptCast Remote")
        }
    }
}
