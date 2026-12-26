// Ephemeral WebKit test. The test origin proxy and model server are the
// fixtures started by bridge.test.mjs. No user model server is contacted.
import AppKit
import Network
import WebKit

@MainActor
private final class Fixture: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    var view: WKWebView!
    var editor: WKWebView!
    var ready = Set<String>()

    func checkPolicy() throws {
        let home = URL(string: "https://home.pside.test/")!
        let frame = URL(string: "https://supervisor.pside.test/host.html?host=frame")!
        func allows(_ page: URL, _ caller: URL, _ action: String, _ main: Bool = false) -> Bool {
            ModelBridge.allowed(home: page, frame: caller, isMain: main,
                                scheme: "https", host: "supervisor.pside.test", port: 443, action: action)
        }
        precondition(allows(home, frame, "infer"))
        precondition(!allows(home, frame, "status", true))
        precondition(!allows(home, frame, "local"))
        precondition(!allows(home, URL(string: "https://ai.pside.test/host.html")!, "infer"))
        precondition(!allows(URL(string: "https://home.pside.test.example/")!, frame, "infer"))
        precondition(!allows(home, URL(string: "https://supervisor.pside.test:9001/host.html")!, "infer"))
        precondition(!allows(home, URL(string: "https://supervisor.pside.test/%68ost.html")!, "infer"))

        let get: [String: Any] = ["action":"local", "origin":"http://localhost:1234",
                                  "method":"GET", "path":"/v1/models"]
        let request = try LoopbackModels.request(get)
        precondition(request.url?.absoluteString == "http://127.0.0.1:1234/v1/models")
        precondition(!request.httpShouldHandleCookies && request.httpBody == nil)
        let post = get.merging(["method":"POST", "path":"/api/show",
                               "body":#"{"model":"test"}"#]) { _, b in b }
        _ = try LoopbackModels.request(post)
        for origin in ["http://localhost", "http://127.0.0.1:0", "http://localhost:65536",
                       "https://localhost:8888", "http://localhost:80@remote.example:1234",
                       "http://localhost:1234/", "http://localhost:1234#x", "http://127.0.0.2:80"] {
            precondition((try? LoopbackModels.request(get.merging(["origin":origin]) { _, b in b })) == nil)
        }
        for edit: [String: Any] in [["headers":[:]], ["path":"/v1/models?page=2"], ["path":"/api/pull"],
                                  ["body":""], ["method":"PUT"], ["method":"POST", "path":"/api/show",
                                     "body":#"{"model":"test","path":"extra"}"#],
                                  ["method":"POST", "path":"/v1/chat/completions",
                                     "body":String(repeating:"a", count:LoopbackModels.limit+1)]] {
            precondition((try? LoopbackModels.request(get.merging(edit) { _, b in b })) == nil)
        }
    }

    func start() throws {
        try checkPolicy()
        let configuration = WKWebViewConfiguration()
        let store = WKWebsiteDataStore.nonPersistent()
        let port = NWEndpoint.Port(rawValue: UInt16(CommandLine.arguments[1])!)!
        store.proxyConfigurations = [ProxyConfiguration(httpCONNECTProxy: .hostPort(host:"127.0.0.1", port:port))]
        configuration.websiteDataStore = store
        configuration.userContentController.add(self, name: "observed")
        view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = self
        installModelBridge(Unmanaged.passUnretained(view).toOpaque())
        psideAttachAssistant(Unmanaged.passUnretained(view).toOpaque(), 0)
        let desktop = WKWebViewConfiguration()
        desktop.websiteDataStore = .nonPersistent()
        desktop.userContentController.add(self, name: "observed")
        editor = WKWebView(frame: .zero, configuration: desktop)
        editor.navigationDelegate = self
        let local = UInt16(CommandLine.arguments[3])!
        psideAttachAssistant(Unmanaged.passUnretained(editor).toOpaque(),local)
        editor.load(URLRequest(url:URL(string:"http://127.0.0.1:\(local)/#workspace=fixture")!))
        view.load(URLRequest(url:URL(string:"https://home.pside.test/")!))
    }

    func webView(_ webView: WKWebView, didReceive challenge: URLAuthenticationChallenge,
                 completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let space = challenge.protectionSpace
        guard ["home.pside.test", "supervisor.pside.test", "example.pside.test", "pside.pside.test"].contains(space.host),
              let trust = space.serverTrust, let certs = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
              let first = certs.first,
              SecCertificateCopyData(first) as Data == (try? Data(contentsOf: URL(fileURLWithPath:CommandLine.arguments[2])))
        else { completionHandler(.cancelAuthenticationChallenge,nil); return }
        completionHandler(.useCredential, URLCredential(trust:trust))
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let result = message.body as? String,
              ["home", "outside", "wrong-frame", "sibling", "apple available", "apple unavailable", "apple inference",
               "editor calls", "editor setup", "editor session", "editor subframe blocked", "forged ready blocked"].contains(result)
        else { print("WebKit scenario failed", message.body); exit(1) }
        print("Passed", result)
        ready.insert(result)
        if ready.count == 10 { exit(0) }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                 withError error: Error) { print("Fixture load failed", error); exit(1) }
}

@main
enum Test {
    @MainActor static func main() throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.prohibited)
        let fixture = Fixture()
        try fixture.start()
        DispatchQueue.main.asyncAfter(deadline: .now() + 90) {
            print("Timeout after", fixture.ready); exit(1)
        }
        NSApp.run()
    }
}
