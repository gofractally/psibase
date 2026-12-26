import AppKit
import Foundation
import WebKit

// Construct the identity once from the network chosen in the native app.
// The site cannot select its own network through a script message.
struct ModelNetwork {
    let host: String
    let port: Int

    init?(_ origin: String) {
        guard let parsed = URLComponents(string: origin),
              let name = parsed.host, !name.isEmpty, name.utf8.count <= 242,
              name.split(separator: ".", omittingEmptySubsequences: false).allSatisfy({ label in
                  (1...63).contains(label.utf8.count) && label.first != "-" && label.last != "-" &&
                  label.utf8.allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 45 }
              }) else { return nil }
        let port = parsed.port ?? 443
        guard (1...65535).contains(port),
              origin == "https://" + name + (parsed.port == nil ? "" : ":\(port)") else { return nil }
        self.host = name
        self.port = port
    }

    func site(_ service: String) -> String {
        "https://\(service).\(host)" + (port == 443 ? "" : ":\(port)")
    }

    func matches(_ url: URL, _ service: String) -> Bool {
        url.scheme == "https" && url.host == "\(service).\(host)" && (url.port ?? 443) == port
            && url.user == nil && url.password == nil
    }

    var marker: String {
        // Host labels have already been restricted to ASCII letters, digits and hyphens.
        """
        (() => {
          if (window === top || location.protocol !== 'https:') return;
          if (location.origin !== '\(site("supervisor"))' && location.origin !== '\(site("ai"))') return;
          Object.defineProperty(window, '__psibaseHostedAI', {value:true});
          // Supervisors predating the native handler ask the Safari extension
          // using one private MessagePort. Keep its transport Apple-only.
          if (location.origin !== '\(site("supervisor"))' || location.pathname !== '/host.html' ||
              window.parent !== top) return;
          window.addEventListener('message', async event => {
            if (event.source !== window || event.origin !== location.origin ||
                event.data?.psibaseOnDevice !== 1 || event.ports?.length !== 1 ||
                location.pathname !== '/host.html') return;
            const request = event.data.request;
            if (request?.action !== 'status' && request?.action !== 'infer') return;
            const [port] = event.ports;
            try {
              const payload = request.action === 'status' ? {action:'status'} :
                {action:'infer',input:request.input};
              port.postMessage(await window.webkit.messageHandlers.psibaseAI.postMessage(payload));
            } catch {
              port.postMessage({error:'Apple Intelligence is unavailable.'});
            } finally {
              port.close();
            }
          });
        })();
        """
    }
}

// These decisions live only in one opted-in hosted WebKit window. Duplicate
// calls share a pending prompt. A different request cannot stack another
// sheet behind it. Denials are remembered for this window too.
@MainActor
final class HostedModelAccess {
    enum Resource: Hashable {
        case apple
        case server(String)
    }
    private var decisions = [Resource: Bool]()
    private var pending: (Resource, Task<Bool?, Never>)?

    func approve(_ resource: Resource, ask: @escaping @MainActor () async -> Bool?) async -> Bool {
        if let answer = decisions[resource] { return answer }
        if let (target, task) = pending {
            guard target == resource else { return false }
            return await task.value ?? false
        }
        let task = Task { await ask() }
        pending = (resource, task)
        let answer = await task.value
        decisions[resource] = answer
        pending = nil
        return answer ?? false
    }

    static func confirm(_ resource: Resource, network: ModelNetwork, window: NSWindow) async -> Bool {
        let alert = NSAlert()
        let site = network.site("home")
        switch resource {
        case .apple:
            alert.messageText = "Allow Apple Intelligence in this window?"
            alert.informativeText = "\(site) can send prompts to Apple Intelligence on this Mac and read its replies until you close this window."
        case .server(let origin):
            alert.messageText = "Allow access to this local model server?"
            alert.informativeText = "\(site) can list models, send prompts and read replies at \(origin) until you close this window. Allow only if you started a model server at this address."
        }
        alert.addButton(withTitle: "Don’t Allow")
        alert.addButton(withTitle: "Allow for This Window")
        return await alert.beginSheetModal(for: window) == .alertSecondButtonReturn
    }
}

// WebKit supplies both origins, the frame URL and the reply port.
// Only Local Home or an explicitly opted-in hosted Home gets this handler.
@MainActor
final class ModelBridge: NSObject, WKScriptMessageHandlerWithReply {
    private var active = 0
    private let network: ModelNetwork
    private let hosted: HostedModelAccess?
    private weak var owner: WKWebView?

    init(hostedNetwork: ModelNetwork? = nil, owner: WKWebView? = nil) {
        self.network = hostedNetwork ?? ModelNetwork("https://pside.test")!
        self.hosted = hostedNetwork == nil ? nil : HostedModelAccess()
        self.owner = owner
    }

    static func allowed(home: URL, frame: URL, isMain: Bool, scheme: String, host: String,
                        port: Int, action: String, network: ModelNetwork = ModelNetwork("https://pside.test")!) -> Bool {
        guard !isMain, network.matches(home, "home"),
              scheme == "https", host == "supervisor." + network.host,
              (port == 0 ? 443 : port) == network.port,
              network.matches(frame, "supervisor") else { return false }
        switch action {
        case "status", "infer": return frame.path(percentEncoded: true) == "/host.html"
        case "local": return frame.path(percentEncoded: true) == "/outside.html"
        default: return false
        }
    }

    static func resource(_ payload: [String: Any]) throws -> HostedModelAccess.Resource? {
        switch payload["action"] as? String {
        case "status" where payload.count == 1:
            return nil
        case "infer":
            guard payload.count == 2, let input = payload["input"] as? [String: Any],
                  input["model"] as? String == "apple-on-device", input["tools"] == nil,
                  input["messages"] is [[String: Any]] else { throw ModelRequestError.invalid }
            return .apple
        case "local":
            // Check the operation and exact port before showing any dialog.
            // This constructs a URLRequest but never opens a network connection.
            _ = try LoopbackModels.request(payload)
            guard let origin = payload["origin"] as? String else { throw ModelRequestError.invalid }
            return .server(origin)
        default:
            throw ModelRequestError.invalid
        }
    }

    private func authorize(_ payload: [String: Any], view: WKWebView) async throws -> Bool {
        guard let hosted else { return true }
        guard owner === view, let home = view.url, network.matches(home, "home") else { return false }
        guard let resource = try Self.resource(payload) else { return true }
        guard let window = view.window else { return false }
        let network = self.network
        let granted = await hosted.approve(resource) {
            // A hidden window or existing sheet is not a user decision.
            guard window.isVisible, window.attachedSheet == nil else { return nil }
            return await HostedModelAccess.confirm(resource, network: network, window: window)
        }
        guard granted, view.window === window, let current = view.url else { return false }
        return network.matches(current, "home")
    }

    func userContentController(_ controller: WKUserContentController,
                               didReceive message: WKScriptMessage,
                               replyHandler: @escaping @MainActor (Any?, String?) -> Void) {
        let frame = message.frameInfo
        let origin = frame.securityOrigin
        guard let view = message.webView, let home = view.url, let url = frame.request.url,
              let payload = message.body as? [String: Any], let action = payload["action"] as? String,
              Self.allowed(home: home, frame: url, isMain: frame.isMainFrame,
                           scheme: origin.protocol, host: origin.host, port: origin.port,
                           action: action, network: network) else {
            replyHandler(["error": "Unavailable in this frame."], nil)
            return
        }
        guard active < 8 else {
            replyHandler(["error": "Local models are busy."], nil)
            return
        }
        active += 1
        Task {
            defer { active -= 1 }
            do {
                guard try await authorize(payload, view: view) else {
                    replyHandler(["error": "Local model access was not approved for this window."], nil)
                    return
                }
                let result = try await Self.handle(payload)
                replyHandler(result, nil)
            } catch {
                // No raw networking errors, source text or service details in diagnostics.
                replyHandler(["error": "Local model request failed."], nil)
            }
        }
    }

    static func handle(_ payload: [String: Any]) async throws -> [String: Any] {
        if payload["action"] as? String == "local" {
            return try await LoopbackModels.send(LoopbackModels.request(payload))
        }
        guard #available(macOS 26.0, *) else {
            return ["available": false, "reason": "This Mac does not support Apple Intelligence."]
        }
        guard JSONSerialization.isValidJSONObject(payload) else { throw ModelRequestError.invalid }
        let data = try JSONSerialization.data(withJSONObject: payload)
        guard data.count <= AppleEngine.maxRequestBytes else { throw ModelRequestError.invalid }
        let response = await AppleEngine.handle(data)
        guard let reply = try JSONSerialization.jsonObject(with: response) as? [String: Any] else {
            throw ModelRequestError.unavailable
        }
        return reply
    }
}

// Borrowed WKWebView, valid for this synchronous main-thread call only.
// WKUserContentController retains the handler for the lifetime of the view.
@_cdecl("pside_install_ai")
@MainActor
public func installModelBridge(_ raw: UnsafeMutableRawPointer) {
    let view = Unmanaged<WKWebView>.fromOpaque(raw).takeUnretainedValue()
    view.configuration.userContentController.addScriptMessageHandler(
        ModelBridge(), contentWorld: .page, name: "psibaseAI")
}

@_cdecl("pside_install_hosted_ai")
@MainActor
public func installHostedModelBridge(_ raw: UnsafeMutableRawPointer, _ root: UnsafePointer<CChar>) {
    guard let value = String(validatingUTF8: root), let network = ModelNetwork(value) else { return }
    let view = Unmanaged<WKWebView>.fromOpaque(raw).takeUnretainedValue()
    let content = view.configuration.userContentController
    content.addUserScript(WKUserScript(source: network.marker, injectionTime: .atDocumentStart, forMainFrameOnly: false))
    content.addScriptMessageHandler(
        ModelBridge(hostedNetwork: network, owner: view), contentWorld: .page, name: "psibaseAI")
}
