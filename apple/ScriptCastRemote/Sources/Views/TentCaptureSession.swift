@preconcurrency import AVFoundation
import Combine
import Foundation
import SwiftUI
import UIKit

enum TentCameraPreference: Equatable {
    /// Outer selfie (cover) — Light mode: light on inner, accessory on outer.
    case outerSelfie
    /// Inner / under-display — legacy tent path.
    case innerUnderDisplay
}

/// Real camera session so `CameraCaptureAccessory` can become available.
/// Light mode prefers the outer selfie; live preview + HUD device list.
@MainActor
final class TentCaptureSession: ObservableObject {
    /// HUD label: running | stopped | interrupted(reason) | error(code)
    @Published private(set) var captureState = "stopped"
    @Published private(set) var isRunning = false
    @Published private(set) var authorizationStatus: AVAuthorizationStatus =
        AVCaptureDevice.authorizationStatus(for: .video)
    /// Chosen device localized name for HUD `tent cam <name>`.
    @Published private(set) var tentCamName = "—"
    /// One line per discovered video device for the sensor HUD.
    @Published private(set) var deviceLines: [String] = []

    private let engine = CaptureEngine()

    var authorizationLabel: String {
        switch authorizationStatus {
        case .authorized: "authorized"
        case .denied: "denied"
        case .restricted: "restricted"
        case .notDetermined: "notDetermined"
        @unknown default: "unknown"
        }
    }

    var isAuthorized: Bool { authorizationStatus == .authorized }

    /// Session for attaching an `AVCaptureVideoPreviewLayer` while tent is active.
    var session: AVCaptureSession { engine.session }

    func start(preference: TentCameraPreference = .outerSelfie) {
        Task { @MainActor in
            refreshAuthorization()
            if authorizationStatus == .notDetermined {
                let granted = await AVCaptureDevice.requestAccess(for: .video)
                refreshAuthorization()
                guard granted else {
                    captureState = "stopped"
                    isRunning = false
                    return
                }
            } else if authorizationStatus != .authorized {
                captureState = "stopped"
                isRunning = false
                return
            }
            engine.start(preference: preference) { [weak self] event in
                Task { @MainActor in
                    self?.apply(event)
                }
            }
        }
    }

    func stop() {
        engine.stop { [weak self] in
            Task { @MainActor in
                self?.isRunning = false
                self?.captureState = "stopped"
            }
        }
    }

    func refreshAuthorization() {
        authorizationStatus = AVCaptureDevice.authorizationStatus(for: .video)
    }

    private func apply(_ event: CaptureEngine.Event) {
        switch event {
        case .configured(let lines, let camName):
            deviceLines = lines
            tentCamName = camName
        case .running(let running):
            isRunning = running
            if running { captureState = "running" }
            else if captureState == "running" { captureState = "stopped" }
        case .interrupted(let reason):
            isRunning = false
            captureState = "interrupted(\(reason))"
        case .error(let code):
            isRunning = false
            captureState = "error(\(code))"
        case .stopped:
            isRunning = false
            captureState = "stopped"
        }
    }
}

/// Live preview thumbnail bound to the tent capture session.
struct TentCameraPreview: UIViewRepresentable {
    let session: AVCaptureSession

    func makeUIView(context: Context) -> PreviewView {
        let view = PreviewView()
        view.previewLayer.session = session
        view.previewLayer.videoGravity = .resizeAspectFill
        view.layer.cornerRadius = 10
        view.clipsToBounds = true
        return view
    }

    func updateUIView(_ uiView: PreviewView, context: Context) {
        if uiView.previewLayer.session !== session {
            uiView.previewLayer.session = session
        }
    }

    final class PreviewView: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        var previewLayer: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }
    }
}

/// Session work stays off the main actor; callbacks are `@Sendable`.
private final class CaptureEngine: NSObject, @unchecked Sendable, AVCaptureVideoDataOutputSampleBufferDelegate {
    enum Event {
        case configured(deviceLines: [String], tentCamName: String)
        case running(Bool)
        case interrupted(String)
        case error(Int)
        case stopped
    }

    nonisolated(unsafe) let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "app.scriptcast.remote.tent-capture")
    private var runningObservation: NSKeyValueObservation?
    private var onEvent: (@Sendable (Event) -> Void)?
    private var configuredPreference: TentCameraPreference?
    private var lastDeviceLines: [String] = []
    private var lastTentCamName = "—"

    func start(
        preference: TentCameraPreference,
        onEvent: @escaping @Sendable (Event) -> Void
    ) {
        self.onEvent = onEvent
        queue.async {
            self.configureIfNeeded(preference: preference)
            onEvent(.configured(deviceLines: self.lastDeviceLines, tentCamName: self.lastTentCamName))
            self.installObservers()
            guard !self.session.isRunning else {
                onEvent(.running(true))
                return
            }
            self.session.startRunning()
            onEvent(.running(self.session.isRunning))
        }
    }

    func stop(completion: @escaping @Sendable () -> Void) {
        queue.async {
            self.removeObservers()
            if self.session.isRunning {
                self.session.stopRunning()
            }
            self.onEvent?(.stopped)
            self.onEvent = nil
            completion()
        }
    }

    private func configureIfNeeded(preference: TentCameraPreference) {
        if configuredPreference == preference, !session.inputs.isEmpty { return }
        if session.isRunning { session.stopRunning() }
        session.beginConfiguration()
        for input in session.inputs { session.removeInput(input) }
        for output in session.outputs { session.removeOutput(output) }
        session.sessionPreset = .low

        let discovered = Self.discoverVideoDevices()
        lastDeviceLines = discovered.map(Self.hudLine(for:))
        let chosen = Self.pickCamera(from: discovered, preference: preference)
        lastTentCamName = chosen?.localizedName ?? "—"
        configuredPreference = preference

        if let chosen,
           let input = try? AVCaptureDeviceInput(device: chosen),
           session.canAddInput(input) {
            session.addInput(input)
        }

        let output = AVCaptureVideoDataOutput()
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue)
        if session.canAddOutput(output) {
            session.addOutput(output)
        }

        session.commitConfiguration()
    }

    /// All video device types known to this SDK (including Duo inner/outer ultra-wide).
    private static var allVideoDeviceTypes: [AVCaptureDevice.DeviceType] {
        var types: [AVCaptureDevice.DeviceType] = [
            .builtInWideAngleCamera,
            .builtInUltraWideCamera,
            .builtInTelephotoCamera,
            .builtInDualCamera,
            .builtInDualWideCamera,
            .builtInTripleCamera,
            .builtInTrueDepthCamera,
            .builtInLiDARDepthCamera,
            .continuityCamera,
            .external,
        ]
        if #available(iOS 27.1, *) {
            types.append(contentsOf: [
                .builtInInnerUltraWideCamera,
                .builtInOuterUltraWideCamera,
            ])
        }
        return types
    }

    /// Enumerate every video device across front / back / unspecified.
    private static func discoverVideoDevices() -> [AVCaptureDevice] {
        var byID: [String: AVCaptureDevice] = [:]
        for position in [AVCaptureDevice.Position.front, .back, .unspecified] {
            let session = AVCaptureDevice.DiscoverySession(
                deviceTypes: allVideoDeviceTypes,
                mediaType: .video,
                position: position
            )
            for device in session.devices {
                byID[device.uniqueID] = device
            }
        }
        return Array(byID.values).sorted { $0.localizedName < $1.localizedName }
    }

    private static func pickCamera(
        from devices: [AVCaptureDevice],
        preference: TentCameraPreference
    ) -> AVCaptureDevice? {
        switch preference {
        case .outerSelfie:
            return pickOuterSelfie(from: devices)
        case .innerUnderDisplay:
            return pickInnerUnderDisplay(from: devices)
        }
    }

    /// Light mode: outer selfie ultra-wide, else front that is not the inner camera.
    private static func pickOuterSelfie(from devices: [AVCaptureDevice]) -> AVCaptureDevice? {
        if #available(iOS 27.1, *) {
            if let outer = devices.first(where: { $0.deviceType == .builtInOuterUltraWideCamera }) {
                return outer
            }
            if let outer = AVCaptureDevice.default(
                .builtInOuterUltraWideCamera, for: .video, position: .unspecified
            ) ?? AVCaptureDevice.default(
                .builtInOuterUltraWideCamera, for: .video, position: .front
            ) {
                return outer
            }
        }
        let front = devices.filter { $0.position == .front }
        if let named = front.first(where: { indicatesOuterOrCover($0) }) {
            return named
        }
        let nonInner = front.filter { !indicatesInnerOrUnderDisplay($0) }
        return nonInner.first
            ?? AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .front)
            ?? front.first
            ?? devices.first
    }

    /// Prefer folding/inner under-display camera; then non-cover front; then default front.
    private static func pickInnerUnderDisplay(from devices: [AVCaptureDevice]) -> AVCaptureDevice? {
        if #available(iOS 27.1, *) {
            if let inner = devices.first(where: { $0.deviceType == .builtInInnerUltraWideCamera }) {
                return inner
            }
            if let inner = AVCaptureDevice.default(
                .builtInInnerUltraWideCamera, for: .video, position: .unspecified
            ) ?? AVCaptureDevice.default(
                .builtInInnerUltraWideCamera, for: .video, position: .front
            ) {
                return inner
            }
        }

        let front = devices.filter { $0.position == .front }
        if let named = front.first(where: { indicatesInnerOrUnderDisplay($0) }) {
            return named
        }
        if front.count >= 2 {
            let nonOuter = front.filter { !indicatesOuterOrCover($0) }
            if let pick = nonOuter.first { return pick }
        }
        return AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .front)
            ?? front.first
            ?? devices.first
    }

    private static func indicatesInnerOrUnderDisplay(_ device: AVCaptureDevice) -> Bool {
        if #available(iOS 27.1, *), device.deviceType == .builtInInnerUltraWideCamera {
            return true
        }
        let blob = "\(device.localizedName) \(device.deviceType.rawValue)".lowercased()
        return blob.contains("inner") || blob.contains("under") || blob.contains("under-display")
            || blob.contains("underdisplay") || blob.contains("fold")
    }

    private static func indicatesOuterOrCover(_ device: AVCaptureDevice) -> Bool {
        if #available(iOS 27.1, *), device.deviceType == .builtInOuterUltraWideCamera {
            return true
        }
        let blob = "\(device.localizedName) \(device.deviceType.rawValue)".lowercased()
        return blob.contains("outer") || blob.contains("cover")
    }

    private static func hudLine(for device: AVCaptureDevice) -> String {
        let pos: String = {
            switch device.position {
            case .front: return "front"
            case .back: return "back"
            case .unspecified: return "unspecified"
            @unknown default: return "unknown"
            }
        }()
        let shortID = String(device.uniqueID.suffix(8))
        let type = device.deviceType.rawValue
            .replacingOccurrences(of: "AVCaptureDeviceType", with: "")
        return "\(device.localizedName) | \(type) | \(pos) | …\(shortID)"
    }

    private func installObservers() {
        removeObservers()
        runningObservation = session.observe(\.isRunning, options: [.new]) { [weak self] _, change in
            let running = change.newValue ?? false
            self?.onEvent?(.running(running))
        }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(sessionInterrupted(_:)),
            name: .AVCaptureSessionWasInterrupted,
            object: session
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(sessionRuntimeError(_:)),
            name: .AVCaptureSessionRuntimeError,
            object: session
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(sessionInterruptionEnded(_:)),
            name: .AVCaptureSessionInterruptionEnded,
            object: session
        )
    }

    private func removeObservers() {
        runningObservation?.invalidate()
        runningObservation = nil
        NotificationCenter.default.removeObserver(self, name: .AVCaptureSessionWasInterrupted, object: session)
        NotificationCenter.default.removeObserver(self, name: .AVCaptureSessionRuntimeError, object: session)
        NotificationCenter.default.removeObserver(self, name: .AVCaptureSessionInterruptionEnded, object: session)
    }

    @objc private func sessionInterrupted(_ note: Notification) {
        let reason: String
        if let value = note.userInfo?[AVCaptureSessionInterruptionReasonKey] as? Int,
           let typed = AVCaptureSession.InterruptionReason(rawValue: value) {
            switch typed {
            case .videoDeviceNotAvailableInBackground: reason = "background"
            case .audioDeviceInUseByAnotherClient: reason = "audioInUse"
            case .videoDeviceInUseByAnotherClient: reason = "videoInUse"
            case .videoDeviceNotAvailableWithMultipleForegroundApps: reason = "multiApp"
            case .videoDeviceNotAvailableDueToSystemPressure: reason = "systemPressure"
            @unknown default: reason = "\(value)"
            }
        } else {
            reason = "unknown"
        }
        onEvent?(.interrupted(reason))
    }

    @objc private func sessionRuntimeError(_ note: Notification) {
        let code = (note.userInfo?[AVCaptureSessionErrorKey] as? NSError)?.code ?? -1
        onEvent?(.error(code))
    }

    @objc private func sessionInterruptionEnded(_ note: Notification) {
        onEvent?(.running(session.isRunning))
    }

    func captureOutput(
        _ output: AVCaptureOutput,
        didOutput sampleBuffer: CMSampleBuffer,
        from connection: AVCaptureConnection
    ) {}
}
