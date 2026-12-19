import SwiftUI

struct VerificationBadge: View {
    let verification: TurnVerification

    var body: some View {
        Label(verification.label, systemImage: icon)
            .font(.scriptCast(.caption, weight: .semibold))
            .foregroundStyle(color)
            .labelStyle(.iconOnly)
            .padding(7)
            .background(color.opacity(0.12), in: Capsule())
            .accessibilityLabel("Verification: \(verification.label)")
    }

    private var icon: String {
        switch verification {
        case .passed: "checkmark.circle.fill"
        case .failed: "xmark.circle.fill"
        case .notVerified: "questionmark.circle.fill"
        case .missingAudio: "speaker.slash.circle.fill"
        }
    }

    private var color: Color {
        switch verification {
        case .passed: .green
        case .failed: .red
        case .notVerified: .secondary
        case .missingAudio: .orange
        }
    }
}
