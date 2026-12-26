import Foundation
import WebKit

// The separate Mac editor window can use only its own signed-in @pside
// client in Local Home. There is no server route, shared credential, URL
// argument, arbitrary JavaScript, or generic inter-app request channel.
@MainActor
final class PsiDELink: NSObject, WKScriptMessageHandlerWithReply {
    static let shared = PsiDELink()
    private weak var home: WKWebView?
    private weak var editor: WKWebView?
    private var frame: WKFrameInfo?
    private var generation = 0
    private var port = 0
    private var active = 0
    private let name = "psideAssistant"
    static let commands: Set<String> = [
        "state", "setup", "ai_status", "ai_models", "ai_submit", "ai_cancel", "ai_poll"
    ]

    func attach(_ view: WKWebView, port: Int) {
        let content = view.configuration.userContentController
        if port == 0 {
            home = view
            generation += 1
            frame = nil
            content.addUserScript(WKUserScript(source: """
              if (window !== top && location.origin === 'https://pside.pside.test' &&
                  location.pathname === '/' && document.querySelector('meta[name="pside-host"][content="psibase"]')) {
                window.webkit.messageHandlers.psideAssistant.postMessage('ready').catch(()=>{});
              }
              """, injectionTime: .atDocumentEnd, forMainFrameOnly: false))
        } else {
            editor = view
            self.port = port
        }
        content.addScriptMessageHandler(self, contentWorld: .page, name: name)
    }

    static func page(_ url: URL?, scheme: String, host: String, port: Int) -> Bool {
        guard let url else { return false }
        return url.scheme == scheme && url.host == host &&
            (url.port ?? 443) == port && url.user == nil && url.password == nil
    }

    static func allowed(_ method: String, _ args: [String: Any]) -> Bool {
        guard commands.contains(method) else { return false }
        switch method {
        case "ai_submit":
            guard args.count == 1, let text = args["request"] as? String else { return false }
            return text.utf8.count <= 1048576
        case "ai_poll", "ai_cancel":
            guard args.count == 1, let id = args["id"] as? String else { return false }
            return !id.isEmpty && id.utf8.count <= 128
        default:
            return args.isEmpty
        }
    }

    // WebKit serializes the data arguments independently of this fixed source.
    private static let invoke = """
        const {clientPlugin,dock} = await import('/sdk/deps/common-lib.js');
        const client=clientPlugin();
        const current=()=>client.state();
        const state=current();
        if(!state.user || state.status!=='live') return {ready:false};
        const same=()=>current().session===state.session && current().user===state.user;
        if(method==='state') return {ready:true,user:state.user,session:state.session};
        if(state.user!==who || state.session!==session) return {changed:true};
        if(method==='setup') {
          await new Promise((resolve,reject)=>{
            let hidden=false;
            const timer=setTimeout(()=>finish(false), 300000);
            const unbind=client.onSession(()=>finish(false));
            const unwatch=dock.onVisibility(visible=>{
              if(!visible) hidden=true;
              else if(hidden) finish(true);
            });
            function finish(ok) {
              clearTimeout(timer); unbind(); unwatch();
              ok ? resolve() : reject(new Error('Model setup ended'));
            }
            dock.open('ai','/?share=pside');
          });
          return same()?{ready:true}:{changed:true};
        }
        try {
          const reply=await client.call(method,args);
          return same()?{ready:true,result:reply??null}:{changed:true};
        } catch (e) {
          return {error:String(e.message || 'AI request failed').slice(0,350)};
        }
        """

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping (Any?, String?) -> Void) {
        let f = message.frameInfo
        let origin = f.securityOrigin
        guard let view = message.webView else { return reply(nil, "Missing window") }
        if view === home {
            guard !f.isMainFrame, message.body as? String == "ready",
                  Self.page(view.url, scheme:"https", host:"home.pside.test", port:443),
                  Self.page(f.request.url, scheme:"https",host:"pside.pside.test",port:443),
                  f.request.url?.path == "/", origin.protocol == "https",
                  origin.host == "pside.pside.test", [0,443].contains(origin.port)
                  else { return reply(nil, "Unexpected Home frame") }
            frame = f
            generation += 1
            return reply(true, nil)
        }
        guard view === editor, port > 0, f.isMainFrame,
              Self.page(view.url, scheme:"http", host:"127.0.0.1", port:port),
              view.url?.path == "/", origin.protocol == "http",
              origin.host == "127.0.0.1", origin.port == port,
              let body = message.body as? [String: Any],
              let method = body["method"] as? String,
              let args = body["args"] as? [String: Any], Self.allowed(method,args),
              active < 5 else { return reply(nil,"Invalid editor request") }
        let version = generation
        let passive = method == "state"
        guard let app = home, let current = frame,
              Self.page(app.url, scheme:"https",host:"home.pside.test",port:443),
              passive || body["generation"] as? Int == version else {
            if passive { return reply(["ready":false],nil) }
            return reply(nil,"Home changed. Reconnect AI in PsiDE.")
        }
        let input: [String:Any] = ["method":method,"args":args,"who":body["user"] as? String ?? "",
                                    "session":body["session"] as? Int ?? -1]
        active += 1
        let show = ["setup", "ai_models", "ai_submit"].contains(method)
        let front = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 400_000_000)
            guard show && !Task.isCancelled && self.generation == version else { return }
            app.window?.makeKeyAndOrderFront(nil)
        }
        app.callAsyncJavaScript(Self.invoke, arguments: input, in:current, in:.page) { result in
            front.cancel()
            self.active -= 1
            guard self.generation == version, self.home === app,
                  case .success(let data) = result, var object = data as? [String:Any],
                  object["changed"] == nil else {
                if passive { return reply(["ready":false], nil) }
                return reply(nil, "Home connection changed. Reopen the assistant.")
            }
            if show && app.window?.isKeyWindow == true { view.window?.makeKeyAndOrderFront(nil) }
            object["generation"] = version
            reply(object, nil)
        }
    }
}

@_cdecl("pside_attach_assistant")
@MainActor
public func psideAttachAssistant(_ raw: UnsafeMutableRawPointer, _ port: UInt16) {
    let view = Unmanaged<WKWebView>.fromOpaque(raw).takeUnretainedValue()
    PsiDELink.shared.attach(view, port: Int(port))
}
