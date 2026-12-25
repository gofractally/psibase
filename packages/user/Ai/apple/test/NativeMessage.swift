// One request through Safari's native message handler, without requiring a
// browser profile or installing the extension. Never bundled in the product.
import SafariServices

final class TestContext: NSExtensionContext {
    var entries: [NSExtensionItem] = []
    var receive: (([String: Any]) -> Void)?

    override var inputItems: [Any] { entries }

    override func completeRequest(returningItems items: [Any]?,
                                  completionHandler: (@Sendable (Bool) -> Void)? = nil) {
        guard items?.count == 1,
              let item = items?.first as? NSExtensionItem,
              let payload = item.userInfo?[SFExtensionMessageKey] as? [String: Any],
              let callback = receive else {
            fatalError("Expected one extension reply.")
        }
        receive = nil
        callback(payload)
        completionHandler?(false)
    }

    static func send(_ messages: [Any]) async -> [String: Any] {
        let context = TestContext()
        context.entries = messages.map { message in
            let item = NSExtensionItem()
            item.userInfo = [SFExtensionMessageKey: message]
            return item
        }
        return await withCheckedContinuation { continuation in
            context.receive = { continuation.resume(returning: $0) }
            SafariWebExtensionHandler().beginRequest(with: context)
        }
    }
}

#if !PSIBASE_WEBKIT
@main
private enum TestNativeMessage {
    static func main() async throws {
        let request: [Any]
        if CommandLine.arguments.dropFirst() == ["--check"] {
            let status = ["action": "status"]
            for bad: [Any] in [[], [1], [status, status], [Date()], [["value": Date()]],
                               [["action": "status", "input": "unauthorized"]],
                               [["data": String(repeating: "X", count: AppleEngine.maxRequestBytes)]]] {
                let result = await TestContext.send(bad)
                precondition(result["error"] is String && result.count == 1)
            }
            request = [status]
        } else {
            let stream = FileHandle.standardInput
            var input = Data()
            while input.count <= AppleEngine.maxRequestBytes,
                  let data = try stream.read(upToCount: AppleEngine.maxRequestBytes + 1 - input.count),
                  !data.isEmpty {
                input.append(data)
            }
            guard input.count <= AppleEngine.maxRequestBytes else { exit(2) }
            request = [try JSONSerialization.jsonObject(with: input, options: .fragmentsAllowed)]
        }
        let result = await TestContext.send(request)
        if CommandLine.arguments.dropFirst() == ["--check"] {
            precondition(result["available"] is Bool)
        }
        let output = try JSONSerialization.data(withJSONObject: result)
        try FileHandle.standardOutput.write(contentsOf: output + Data([10]))
    }
}
#endif
