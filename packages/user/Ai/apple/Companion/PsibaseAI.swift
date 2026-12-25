import FoundationModels
import SafariServices
import SwiftUI

@main
struct PsibaseAI: App {
    var body: some Scene {
        Window("Psibase AI", id: "setup") {
            SetupView()
        }
        .windowResizability(.contentSize)
        .windowStyle(.hiddenTitleBar)
        .commands { CommandGroup(replacing: .newItem) {} }
    }
}

private let extensionID = "com.psibase.ai.safari"
private let pine = Color(red: 0.086, green: 0.239, blue: 0.212)
private let lime = Color(red: 0.871, green: 0.957, blue: 0.58)

private enum SafariStatus {
    case unknown, checking, enabled, disabled, missing
    var label: String {
        switch self {
        case .unknown, .checking: "Checking Safari…"
        case .enabled: "Enabled in Safari"
        case .disabled: "Off in Safari"
        case .missing: "Unavailable in Safari"
        }
    }
}

private enum ModelStatus {
    case ready, disabled, downloading, unsupported, unavailable
    static var current: Self {
        switch SystemLanguageModel.default.availability {
        case .available: .ready
        case .unavailable(.appleIntelligenceNotEnabled): .disabled
        case .unavailable(.deviceNotEligible): .unsupported
        case .unavailable(.modelNotReady): .downloading
        case .unavailable: .unavailable
        }
    }
    var label: String {
        switch self {
        case .ready: "Available on this Mac"
        case .disabled: "Turn on in Settings"
        case .downloading: "Model is preparing"
        case .unsupported: "Mac is ineligible"
        case .unavailable: "Model unavailable"
        }
    }
    var detail: String {
        switch self {
        case .ready:
            "The on-device model is ready. It can answer offline without an API key."
        case .disabled:
            "Open System Settings → Apple Intelligence & Siri. Turn on Apple Intelligence and let the model download."
        case .downloading:
            "Leave this Mac online and connected to power while Apple finishes preparing the on-device model."
        case .unsupported:
            "This Mac does not support Apple Intelligence. Choose another provider in AI."
        case .unavailable:
            "Check your language and region in System Settings → Apple Intelligence & Siri, then check again."
        }
    }
}

struct SetupView: View {
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var scheme
    @State private var model = ModelStatus.current
    @State private var safari = SafariStatus.unknown
    @State private var openFailed = false

    private var accent: Color { scheme == .dark ? lime : pine }
    private var isDevelopment: Bool {
        Bundle.main.object(forInfoDictionaryKey: "PsibaseDevelopmentBuild") as? Bool == true
    }

    private func refresh() {
        model = .current
        guard safari != .checking else { return }
        safari = .checking
        SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: extensionID) { state, error in
            guard let state, error == nil else {
                safari = .missing
                return
            }
            safari = state.isEnabled ? .enabled : .disabled
        }
    }

    private func status(_ title: String, _ detail: String, _ ready: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.headline)
            Label(detail, systemImage: ready ? "checkmark.circle.fill" : "circle.dashed")
                .foregroundStyle(ready ? lime : Color.white.opacity(0.8))
                .font(.subheadline)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 25) {
            VStack(alignment: .leading, spacing: 12) {
                Image(nsImage: NSApplication.shared.applicationIconImage)
                    .resizable()
                    .frame(width: 68, height: 68)
                    .padding(.leading, -7)
                    .accessibilityHidden(true)
                Text("Psibase AI")
                    .font(.system(size: 27, weight: .semibold))
                Text("Safari Web Extension")
                    .foregroundStyle(.white.opacity(0.75))
            }
            Divider().overlay(.white.opacity(0.2))
            status("Apple Intelligence", model.label, model == .ready)
            status("Extension", safari.label, safari == .enabled)
            Spacer(minLength: 12)
            Button(action: refresh) {
                Label("Check again", systemImage: "arrow.clockwise")
                    .padding(.vertical, 7)
                    .padding(.horizontal, 13)
                    .background(.white.opacity(0.13), in: Capsule())
            }
            .buttonStyle(.plain)
            .disabled(safari == .checking)
            .keyboardShortcut("r", modifiers: .command)
            if isDevelopment {
                Text("Development build")
                    .font(.caption.weight(.medium))
                    .foregroundStyle(lime)
            }
        }
        .foregroundStyle(.white)
        .padding(.top, 42)
        .padding(.horizontal, 26)
        .padding(.bottom, 28)
        .frame(width: 226, alignment: .leading)
        .background(pine.ignoresSafeArea())
    }

    private func step(_ number: Int, _ title: String, _ detail: String, complete: Bool = false) -> some View {
        HStack(alignment: .top, spacing: 13) {
            Group {
                if complete {
                    Image(systemName: "checkmark")
                } else {
                    Text(String(number))
                }
            }
            .font(.headline)
            .foregroundStyle(complete ? pine : accent)
            .frame(width: 27, height: 27)
            .background(complete ? lime : accent.opacity(0.1), in: Circle())
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                Text(title).font(.system(size: 15, weight: .semibold))
                Text(detail)
                    .lineSpacing(2)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.top, 3)
        }
    }

    var body: some View {
        HStack(spacing: 0) {
            sidebar
            VStack(alignment: .leading, spacing: 20) {
                Text("Connect this Mac to Home")
                    .font(.system(size: 24, weight: .semibold))
                    .accessibilityAddTraits(.isHeader)
                step(1, "Check Apple Intelligence", model.detail, complete: model == .ready)
                VStack(alignment: .leading, spacing: 11) {
                    step(2, "Enable Psibase AI", "In Safari → Settings → Extensions, turn on Psibase AI. Grant site access only to your trusted Home and Supervisor domains.", complete: safari == .enabled)
                    Button("Open Safari Settings") {
                        SFSafariApplication.showPreferencesForExtension(withIdentifier: extensionID) { error in
                            DispatchQueue.main.async { openFailed = error != nil }
                        }
                    }
                    .padding(.leading, 40)
                    .buttonStyle(.borderedProminent)
                    .tint(accent)
                    .controlSize(.large)
                    .alert("Safari settings unavailable", isPresented: $openFailed) {
                        Button("OK") {}
                    } message: {
                        Text("Open Safari → Settings → Extensions. If Psibase AI is missing, check that you have the signed release.")
                    }
                }
                step(3, "Choose the model in Home", "For a web app in the Dock, check its own Settings → Extensions. Open AI, select Apple Intelligence and check availability. Choose which apps can use it.")
                Divider()
                Label("You can close this window. The extension runs each model request on this Mac. Apps receive the replies you authorize.", systemImage: "lock.shield")
                    .font(.callout)
                    .lineSpacing(2)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 32)
            .padding(.vertical, 38)
            .frame(width: 455, alignment: .leading)
        }
        .fixedSize()
        .onAppear(perform: refresh)
        .onChange(of: phase) { _, phase in if phase == .active { refresh() } }
    }
}
