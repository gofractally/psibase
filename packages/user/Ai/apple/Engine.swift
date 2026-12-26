// Shared by the Safari web extension, PsiDE for Mac and the integration test runner.
// No files, credentials, external URLs, model tools or persistent conversations.
import Foundation
import FoundationModels

@available(macOS 26.0, *)
enum AppleEngine {
    private typealias JSON = [String: Any]
    private static let model = "apple-on-device"
    static let maxRequestBytes = 32_768

    private enum Failure: Error {
        case invalid, long, invalidOutput
    }

    private static var unavailable: String? {
        switch SystemLanguageModel.default.availability {
        case .available: return nil
        case .unavailable(.deviceNotEligible): return "This Mac does not support Apple Intelligence."
        case .unavailable(.appleIntelligenceNotEnabled): return "Enable Apple Intelligence in System Settings."
        case .unavailable(.modelNotReady): return "Wait for Apple Intelligence to finish downloading its model."
        case .unavailable: return "Apple Intelligence is unavailable on this Mac."
        }
    }

    private struct Request {
        let instructions: String
        let prompt: String
        let json: Bool
        let limit: Int

        init(_ body: JSON) throws {
            let fields: Set<String> = ["model", "messages", "response_format", "max_tokens", "max_completion_tokens"]
            guard fields.isSuperset(of: body.keys),
                  body["model"] as? String == model,
                  var messages = body["messages"] as? [[String: String]],
                  (1...16).contains(messages.count),
                  messages.last?["role"] == "user",
                  messages.allSatisfy({ message in
                      message.count == 2 && message["role"] != nil &&
                      message["content"]?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
                  }) else { throw Failure.invalid }
            guard messages.reduce(0, { $0 + ($1["content"]?.utf8.count ?? 0) }) <= 11_200
            else { throw Failure.long }

            if let format = body["response_format"] {
                guard let object = format as? [String: String],
                      object == ["type": "json_object"] || object == ["type": "text"]
                else { throw Failure.invalid }
                json = object["type"] == "json_object"
            } else { json = false }

            guard body["max_tokens"] == nil || body["max_completion_tokens"] == nil else { throw Failure.invalid }
            if let value = body["max_tokens"] ?? body["max_completion_tokens"] {
                guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(),
                      let count = value as? Int, (1...16_384).contains(count) else { throw Failure.invalid }
                limit = min(1024, count)
            } else { limit = 1024 }

            instructions = messages.first?["role"] == "system" ? messages.removeFirst()["content"] ?? "" : ""
            guard messages.allSatisfy({ $0["role"] == "user" || $0["role"] == "assistant" })
            else { throw Failure.invalid }
            prompt = messages.count == 1 ? messages[0]["content"] ?? "" :
                messages.map { ($0["role"] ?? "") + ": " + ($0["content"] ?? "") }.joined(separator: "\n")
        }
    }

    // Runtime schemas constrain generation. The caller independently validates
    // the returned move or checks each proposed edit before applying it.
    private static func draft() throws -> GenerationSchema {
        let edit = DynamicGenerationSchema(name: "Edit", properties: [
            .init(name: "path", description: "Exact selected file path", schema: .init(type: String.self)),
            .init(name: "find", description: "Unique text copied verbatim from source", schema: .init(type: String.self)),
            .init(name: "replace", description: "Replacement text", schema: .init(type: String.self))
        ])
        return try GenerationSchema(root: .init(name: "Proposal", properties: [
            .init(name: "message", description: "A brief answer for the developer", schema: .init(type: String.self)),
            .init(name: "edits", description: "Only explicitly requested edits. Empty for questions and reviews.",
                  schema: .init(arrayOf: edit, maximumElements: 12))
        ]), dependencies: [])
    }

    private static func generate(_ request: Request) async throws -> String {
        let session = LanguageModelSession(model: .default, instructions: request.instructions)
        let options = GenerationOptions(sampling: .greedy, maximumResponseTokens: request.limit)
        if request.json && request.instructions.contains("PsiDE") {
            let generated = try await session.respond(to: request.prompt, schema: draft(), options: options)
            return generated.content.jsonString
        }
        if request.instructions.contains("zero-based integer into moves"),
           let board = try? JSONSerialization.jsonObject(with: Data(request.prompt.utf8)) as? JSON,
           let moves = board["moves"] as? [JSON], (1...512).contains(moves.count) {
            let schema = try GenerationSchema(root: .init(name: "Move", properties: [
                .init(name: "index", description: "Zero-based index of the chosen legal move",
                      schema: .init(type: Int.self, guides: [.range(0...(moves.count - 1))]))
            ]), dependencies: [])
            let result = try await session.respond(to: request.prompt, schema: schema, options: options)
            let index: Int = try result.content.value(forProperty: "index")
            guard moves.indices.contains(index) else { throw Failure.invalidOutput }
            return result.content.jsonString
        }
        let reply = try await session.respond(to: request.prompt, options: options).content
        if request.json && !((try? JSONSerialization.jsonObject(with: Data(reply.utf8))) is JSON) {
            throw Failure.invalidOutput
        }
        return reply
    }

    private static func encode(_ value: JSON) -> Data {
        (try? JSONSerialization.data(withJSONObject: value)) ?? Data(#"{"error":"Invalid response."}"#.utf8)
    }

    // Never return an underlying Foundation Models error, which may contain
    // excerpts of the caller's input or the generated response.
    private static func error(_ description: String) -> Data { encode(["error": description]) }

    static func handle(_ data: Data) async -> Data {
        do {
            guard data.count <= maxRequestBytes else { throw Failure.long }
            guard let payload = try JSONSerialization.jsonObject(with: data) as? JSON else { throw Failure.invalid }
            if payload["action"] as? String == "status", payload.count == 1 {
                if let reason = unavailable { return encode(["available": false, "reason": reason]) }
                return encode(["available": true])
            }
            guard payload["action"] as? String == "infer", payload.count == 2,
                  let body = payload["input"] as? JSON else { throw Failure.invalid }
            let request = try Request(body)
            if let reason = unavailable { return Self.error(reason) }
            let content = try await generate(request)
            guard !content.isEmpty, content.utf8.count <= 32_768 else { throw Failure.invalidOutput }
            // macOS 26.0–26.3 has no API for token counts. Omit usage instead
            // of reporting an estimate as measured usage.
            return encode(["reply": [
                "id": "chatcmpl-" + UUID().uuidString, "object": "chat.completion",
                "created": Int(Date().timeIntervalSince1970), "model": model,
                "choices": [["index": 0, "finish_reason": "stop",
                             "message": ["role": "assistant", "content": content]]]
            ]])
        } catch Failure.long, LanguageModelSession.GenerationError.exceededContextWindowSize {
            return Self.error("The request exceeds the on-device model's context. Use a shorter prompt or smaller selection.")
        } catch Failure.invalidOutput, LanguageModelSession.GenerationError.decodingFailure {
            return Self.error("Apple Intelligence could not produce the requested response format.")
        } catch LanguageModelSession.GenerationError.guardrailViolation, LanguageModelSession.GenerationError.refusal {
            return Self.error("Apple Intelligence declined this request.")
        } catch LanguageModelSession.GenerationError.unsupportedLanguageOrLocale {
            return Self.error("Apple Intelligence does not support this language or locale.")
        } catch LanguageModelSession.GenerationError.rateLimited, LanguageModelSession.GenerationError.concurrentRequests {
            return Self.error("Apple Intelligence is busy. Try again shortly.")
        } catch is LanguageModelSession.GenerationError {
            return Self.error("Apple Intelligence could not complete this request.")
        } catch {
            return Self.error("Use a short Apple Intelligence chat request with text only.")
        }
    }
}
