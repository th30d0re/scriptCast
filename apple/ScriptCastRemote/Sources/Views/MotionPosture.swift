import CoreMotion
import Foundation

/// Device-motion gravity for distinguishing tent from laptop while the hinge is partial.
/// No permission required. Updates ~10 Hz only while started.
@MainActor
final class MotionPosture: ObservableObject {
    @Published private(set) var gravity: SIMD3<Double>?

    private let manager = CMMotionManager()
    private var running = false

    func setActive(_ active: Bool) {
        if active {
            start()
        } else {
            stop()
        }
    }

    private func start() {
        guard !running else { return }
        guard manager.isDeviceMotionAvailable else { return }
        running = true
        manager.deviceMotionUpdateInterval = 0.1
        manager.startDeviceMotionUpdates(to: .main) { [weak self] motion, _ in
            guard let self, let g = motion?.gravity else { return }
            Task { @MainActor in
                self.gravity = SIMD3(g.x, g.y, g.z)
            }
        }
    }

    private func stop() {
        guard running else { return }
        running = false
        manager.stopDeviceMotionUpdates()
        // Keep last gravity so closed-posture classification does not fall back
        // to folded while motion is briefly inactive or not yet restarted.
    }
}
