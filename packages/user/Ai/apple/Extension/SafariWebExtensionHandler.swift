import SafariServices

/// The Safari extension background script has already checked the frame and
/// site grant. Forward only its message. Never log the prompt or profile.
final class SafariWebExtensionHandler: NSObject, NSExtensionRequestHandling {
    private static func complete(_ context: NSExtensionContext, _ payload: [String: Any]) {
        let response = NSExtensionItem()
        response.userInfo = [SFExtensionMessageKey: payload]
        context.completeRequest(returningItems: [response], completionHandler: nil)
    }

    func beginRequest(with context: NSExtensionContext) {
        guard context.inputItems.count == 1,
              let item = context.inputItems.first as? NSExtensionItem,
              let message = item.userInfo?[SFExtensionMessageKey] as? [String: Any],
              JSONSerialization.isValidJSONObject(message),
              let input = try? JSONSerialization.data(withJSONObject: message),
              input.count <= AppleEngine.maxRequestBytes else {
            Self.complete(context, ["error": "Expected one bounded model request."])
            return
        }
        Task {
            let data = await AppleEngine.handle(input)
            guard data.count <= 1_048_576,
                  let payload = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                Self.complete(context, ["error": "The on-device reply was unavailable."])
                return
            }
            Self.complete(context, payload)
        }
    }
}
