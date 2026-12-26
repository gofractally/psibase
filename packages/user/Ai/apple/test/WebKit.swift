// Exercise the signed extension resources in a fresh WKWebView. The WebKit
// embedding application supplies a native delegate in place of Safari's XPC.
import AppKit
import WebKit

@MainActor
private final class Fixture: NSObject, WKWebExtensionControllerDelegate, WKWebExtensionWindow,
                             WKWebExtensionTab, WKScriptMessageHandler, WKNavigationDelegate {
    private let controller = WKWebExtensionController(configuration: .nonPersistent())
    private let parent = URL(string: CommandLine.arguments[2])!
    private let supervisor = URL(string: CommandLine.arguments[3])!
    private let scenario = CommandLine.arguments[4]
    private var view: WKWebView!
    private var context: WKWebExtensionContext!
    private var operations: [String] = []
    private var sent = false

    func run() async throws {
        let url = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
        let webExtension = try await WKWebExtension(appExtensionBundle: Bundle(url: url)!)
        precondition(webExtension.errors.isEmpty)
        controller.delegate = self
        context = WKWebExtensionContext(for: webExtension)
        // The fixture is ephemeral, including its own browsing data and grants.
        context.hasAccessToPrivateData = true
        context.setPermissionStatus(.grantedExplicitly, for: .nativeMessaging)
        context.setPermissionStatus(.grantedExplicitly, for: parent)
        context.setPermissionStatus(scenario == "denied" ? .deniedExplicitly : .grantedExplicitly,
                                    for: supervisor)
        let configuration = WKWebViewConfiguration()
        configuration.webExtensionController = controller
        configuration.websiteDataStore = .nonPersistent()
        configuration.userContentController.add(self, name: "observer")
        view = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600), configuration: configuration)
        view.navigationDelegate = self
        try controller.load(context)
        precondition(context.hasPermission(.nativeMessaging))
        precondition(context.hasAccess(to: supervisor) == (scenario != "denied"))
        controller.didOpenWindow(self)
        controller.didOpenTab(self)
        view.load(URLRequest(url: parent))
    }

    func webExtensionController(_ controller: WKWebExtensionController,
                                openWindowsFor context: WKWebExtensionContext) -> [WKWebExtensionWindow] { [self] }
    func tabs(for context: WKWebExtensionContext) -> [WKWebExtensionTab] { [self] }
    func activeTab(for context: WKWebExtensionContext) -> WKWebExtensionTab? { self }
    func window(for context: WKWebExtensionContext) -> WKWebExtensionWindow? { self }
    func webView(for context: WKWebExtensionContext) -> WKWebView? { view }
    func url(for context: WKWebExtensionContext) -> URL? { view.url }

    func webExtensionController(_ controller: WKWebExtensionController, sendMessage message: Any,
                                toApplicationWithIdentifier identifier: String?, for context: WKWebExtensionContext,
                                replyHandler: @escaping (Any?, Error?) -> Void) {
        guard scenario == "allowed", identifier == "com.psibase.ai",
              let action = (message as? [String: Any])?["action"] as? String,
              operations.isEmpty ? action == "status" : operations == ["status"] && action == "infer"
        else { fail("Unexpected native message") }
        operations.append(action)
        Task {
            let payload = await TestContext.send([message])
            replyHandler(payload, nil)
        }
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.request.url == supervisor, view.url == parent,
              let detail = message.body as? [String: String] else { fail("Unexpected frame") }
        switch detail["event"] {
        case "sent":
            guard detail["parent"] == parent.absoluteString, detail["secure"] == "true" else {
                fail("Expected the local HTTPS test origin")
            }
            sent = true
            if scenario != "allowed" {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
                    guard self.operations.isEmpty else { self.fail("Native call from an unauthorized frame") }
                    print("blocked")
                    exit(0)
                }
            }
        case "unavailable":
            guard scenario == "allowed", sent, operations == ["status"] else { fail("Bad availability reply") }
            print("unavailable")
            exit(0)
        case "done":
            guard scenario == "allowed", sent, operations == ["status", "infer"],
                  context.errors.isEmpty, let text = detail["text"], !text.isEmpty
            else { fail("Missing native inference reply") }
            print("reply", text.prefix(80))
            exit(0)
        default:
            fail("The page rejected the extension response")
        }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                 withError error: Error) { fail(error.localizedDescription) }

    func fail(_ reason: String) -> Never {
        print("WebKit fixture failed", reason, context?.errors ?? [])
        exit(1)
    }
}

@main
private enum WebKitTest {
    @MainActor static func main() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.prohibited)
        let fixture = Fixture()
        Task {
            do { try await fixture.run() } catch { fixture.fail(error.localizedDescription) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) { fixture.fail("Timed out") }
        NSApp.run()
    }
}
