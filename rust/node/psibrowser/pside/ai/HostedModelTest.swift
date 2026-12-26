// Focused tests with no WebKit navigation, network access, native dialogs or
// model calls. Compile with ModelBridge.swift, Loopback.swift and Engine.swift.
import Foundation
import JavaScriptCore

@main
enum HostedModelTest {
    @MainActor static func main() async throws {
        let network = ModelNetwork("https://my.chain:8443")!
        let home = URL(string: network.site("home") + "/@pside/")!
        let frame = URL(string: network.site("supervisor") + "/host.html?host=frame")!
        let outside = URL(string: network.site("supervisor") + "/outside.html")!
        for bad in ["http://my.chain", "https://me@my.chain", "https://my.chain/",
                    "https://my.chain:0", "https://my.chain:65536", "https://my.chain?test",
                    "https://my.chain#fragment", "https://my.chain:0089", "https://my..chain",
                    "https://my.chain/script", "https://my.chain:8443@other.example"] {
            precondition(ModelNetwork(bad) == nil)
        }
        func allows(_ action: String, _ url: URL, parent: URL? = nil, port: Int = 8443,
                    host: String = "supervisor.my.chain", main: Bool = false) -> Bool {
            ModelBridge.allowed(home: parent ?? home, frame: url, isMain: main, scheme: "https",
                                host: host, port: port, action: action, network: network)
        }
        precondition(allows("status", frame) && allows("infer", frame) && allows("local", outside))
        precondition(!allows("infer", outside) && !allows("local", frame))
        precondition(!allows("infer", frame, main: true) && !allows("infer", frame, port: 0))
        precondition(!allows("infer", frame, host: "ai.my.chain"))
        precondition(!allows("status", frame, parent: URL(string:"https://home.my.chain/")!))
        precondition(!allows("status", frame, parent: URL(string:"https://home.my.chain.example:8443/")!))
        precondition(!allows("local", URL(string:"https://supervisor.my.chain:8443/other.html")!))
        precondition(!allows("local", URL(string:"https://supervisor.pside.test/outside.html")!))
        precondition(!ModelBridge.allowed(home: home, frame: frame, isMain:false, scheme:"https",
                                          host:"supervisor.my.chain", port:8443, action:"status"))
        let standard = ModelNetwork("https://my.chain")!
        precondition(ModelBridge.allowed(home: URL(string:"https://home.my.chain/")!,
            frame:URL(string:"https://supervisor.my.chain/host.html")!, isMain:false,
            scheme:"https", host:"supervisor.my.chain", port:0, action:"status", network:standard))

        func marked(_ origin: String, main: Bool = false) -> Bool {
            let context = JSContext()!
            context.evaluateScript("const window = {}, top = \(main ? "window" : "{}"), location = {protocol:'https:', origin:'\(origin)'};")
            context.evaluateScript(network.marker)
            precondition(context.exception == nil)
            return context.evaluateScript("window.__psibaseHostedAI === true")!.toBool()
        }
        for service in ["ai", "supervisor"] {
            precondition(marked(network.site(service)) && !marked(network.site(service), main: true))
        }
        precondition(!marked(network.site("home")) && !marked(network.site("pside")))
        precondition(!marked("https://ai.my.chain") && !marked("https://supervisor.my.chain.example:8443"))

        // Exercise the compatibility channel in a JS VM with a fake native
        // handler and reply port. There is no WebKit, model or server call.
        func legacyFrame(_ service: String, path: String, direct: Bool = true) -> JSContext {
            let context = JSContext()!
            context.evaluateScript("""
                const top = {}, location = {protocol:'https:', origin:'\(network.site(service))', pathname:'\(path)'};
                let listener, closed=0;
                const replies=[], sent=[];
                const port={postMessage(value){ replies.push(value) }, close(){ closed++ }};
                const window = {
                  parent: \(direct ? "top" : "{}"),
                  addEventListener(type, fn){ if(type==='message') listener=fn },
                  webkit:{messageHandlers:{psibaseAI:{async postMessage(message){
                    sent.push(message);
                    return {action:message.action};
                  }}}}
                };
                const send = (request, override={}) => listener({source:window,origin:location.origin,
                    data:{psibaseOnDevice:1,request},ports:[port],...override});
                """)
            context.evaluateScript(network.marker)
            precondition(context.exception == nil)
            return context
        }
        for frame in [legacyFrame("ai", path:"/host.html"), legacyFrame("supervisor", path:"/outside.html"),
                      legacyFrame("supervisor", path:"/host.html", direct:false)] {
            precondition(frame.evaluateScript("listener === undefined")!.toBool())
        }
        let legacy = legacyFrame("supervisor", path:"/host.html")
        legacy.evaluateScript("""
            send({action:'local',origin:'http://localhost:1234'});
            send({action:'status'}, {source:top});
            send({action:'status'}, {origin:'https://supervisor.my.chain'});
            send({action:'status'}, {ports:[port,port]});
            send({action:'status'}, {ports:[]});
            send({action:'status'}, {data:{psibaseOnDevice:2,request:{action:'status'}}});
            """)
        precondition(legacy.exception == nil && legacy.evaluateScript("sent.length===0 && closed===0")!.toBool())
        legacy.evaluateScript("""
            send({action:'status'});
            send({action:'infer', input:{model:'apple-on-device'}});
            """)
        precondition(legacy.exception == nil && legacy.evaluateScript("""
            sent.length===2 && sent[0].action==='status' && sent[1].action==='infer' &&
            sent[1].input.model==='apple-on-device' && replies[0].action==='status' &&
            replies[1].action==='infer' && closed===2
            """)!.toBool())
        legacy.evaluateScript("""
            window.webkit.messageHandlers.psibaseAI.postMessage = async () => {throw Error('private detail')};
            send({action:'status'});
            """)
        precondition(legacy.evaluateScript("replies[2].error==='Apple Intelligence is unavailable.' && closed===3")!.toBool())

        let status = try ModelBridge.resource(["action":"status"])
        precondition(status == nil)
        let apple = try ModelBridge.resource(["action":"infer","input":[
            "model":"apple-on-device", "messages":[["role":"user","content":"test"]]]])!
        func server(_ origin: String) throws -> HostedModelAccess.Resource {
            try ModelBridge.resource(["action":"local", "origin":origin, "method":"GET","path":"/v1/models"])!
        }
        let a = try server("http://127.0.0.1:1234")
        let b = try server("http://127.0.0.1:11434")
        precondition(a != b && apple != a && apple != b)
        precondition((try? server("http://remote.test:1234")) == nil)
        let access = HostedModelAccess()
        let initial = await access.approve(apple) { true }
        let duplicate = await access.approve(apple) { fatalError("Repeated Apple confirmation") }
        let noWindow = await access.approve(a) { nil }
        let first = await access.approve(a) { true }
        let second = await access.approve(b) { false }
        let retry = await access.approve(b) { fatalError("Repeated denied endpoint") }
        let reopened = await HostedModelAccess().approve(a) { false }
        precondition(initial && duplicate && !noWindow && first && !second && !retry && !reopened)
        print("Passed hosted origins, frame isolation, capability marker, legacy Apple messages and session approvals")
    }
}
