import AVFoundation
import SwiftUI
import UIKit

/// Standalone QR scanner for Pairing → Scan QR. Independent of Light-mode / tent capture.
struct PairingQRScanner: UIViewRepresentable {
    /// When false, the capture session stops (Scan tab hidden / Settings left).
    var isActive: Bool = true
    var onCode: (String) -> Void

    func makeUIView(context: Context) -> PreviewView {
        let view = PreviewView()
        context.coordinator.attach(to: view, onCode: onCode)
        context.coordinator.setActive(isActive)
        return view
    }

    func updateUIView(_ uiView: PreviewView, context: Context) {
        context.coordinator.onCode = onCode
        context.coordinator.setActive(isActive)
    }

    static func dismantleUIView(_ uiView: PreviewView, coordinator: Coordinator) {
        coordinator.setActive(false)
        coordinator.stop()
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator: NSObject, AVCaptureMetadataOutputObjectsDelegate {
        var onCode: ((String) -> Void)?
        private let session = AVCaptureSession()
        private var configured = false
        private var lastValue: String?
        private var lastFire = Date.distantPast

        func attach(to view: PreviewView, onCode: @escaping (String) -> Void) {
            self.onCode = onCode
            view.previewLayer.session = session
            view.previewLayer.videoGravity = .resizeAspectFill
            configureSessionIfNeeded()
        }

        func setActive(_ active: Bool) {
            configureSessionIfNeeded()
            DispatchQueue.global(qos: .userInitiated).async { [session] in
                if active {
                    if !session.isRunning { session.startRunning() }
                } else if session.isRunning {
                    session.stopRunning()
                }
            }
        }

        func stop() {
            setActive(false)
        }

        private func configureSessionIfNeeded() {
            guard !configured else { return }
            configured = true
            session.beginConfiguration()
            session.sessionPreset = .high
            defer { session.commitConfiguration() }

            guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
                    ?? AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device),
                  session.canAddInput(input) else { return }
            session.addInput(input)

            let output = AVCaptureMetadataOutput()
            guard session.canAddOutput(output) else { return }
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            if output.availableMetadataObjectTypes.contains(.qr) {
                output.metadataObjectTypes = [.qr]
            }
        }

        func metadataOutput(
            _ output: AVCaptureMetadataOutput,
            didOutput metadataObjects: [AVMetadataObject],
            from connection: AVCaptureConnection
        ) {
            guard let object = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
                  object.type == .qr,
                  let value = object.stringValue,
                  !value.isEmpty else { return }
            // Debounce duplicate frames from the same code.
            let now = Date()
            if value == lastValue, now.timeIntervalSince(lastFire) < 1.5 { return }
            lastValue = value
            lastFire = now
            onCode?(value)
        }
    }

    final class PreviewView: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        var previewLayer: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }
    }
}
