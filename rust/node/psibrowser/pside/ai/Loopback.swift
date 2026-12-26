// The approved Supervisor request has already passed Vault's grant check.
// Native networking is restricted to the same small set of keyless local
// model operations. It never interprets a caller-supplied URL or headers.
import Foundation

enum ModelRequestError: Error { case invalid, unavailable }

enum LoopbackModels {
    static let limit = 12 * 1024 * 1024

    private static func port(_ origin: String) -> UInt16? {
        for prefix in ["http://localhost:", "http://127.0.0.1:"] where origin.hasPrefix(prefix) {
            let digits = origin.dropFirst(prefix.count)
            guard let n = UInt16(digits), n > 0, String(n) == digits else { return nil }
            return n
        }
        return nil
    }

    static func request(_ message: [String: Any]) throws -> URLRequest {
        guard message["action"] as? String == "local",
              let origin = message["origin"] as? String, let number = port(origin),
              let method = message["method"] as? String,
              let path = message["path"] as? String else { throw ModelRequestError.invalid }
        var payload: Data?
        switch (method, path) {
        case ("GET", "/v1/models"), ("GET", "/api/v1/models"), ("GET", "/api/ps"):
            guard message.count == 4 else { throw ModelRequestError.invalid }
        case ("POST", "/api/show"), ("POST", "/v1/chat/completions"):
            guard message.count == 5, let body = message["body"] as? String,
                  body.utf8.count <= limit else { throw ModelRequestError.invalid }
            let data = Data(body.utf8)
            guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let model = obj["model"] as? String, (1...512).contains(model.utf8.count) else {
                throw ModelRequestError.invalid
            }
            if path == "/api/show" {
                guard obj.count == 1 else { throw ModelRequestError.invalid }
            } else {
                guard let messages = obj["messages"] as? [[String: Any]], !messages.isEmpty,
                      obj["stream"] == nil || obj["stream"] as? Bool == false else {
                    throw ModelRequestError.invalid
                }
            }
            payload = data
        default: throw ModelRequestError.invalid
        }

        // Resolve neither DNS nor a proxy for "localhost".
        let url = URL(string: "http://127.0.0.1:\(number)\(path)")!
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 600)
        request.httpMethod = method
        request.httpShouldHandleCookies = false
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        if let payload {
            request.httpBody = payload
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        return request
    }

    private final class NoCredentials: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask,
                        willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest) async -> URLRequest? { nil }
        func urlSession(_ session: URLSession, task: URLSessionTask,
                        didReceive challenge: URLAuthenticationChallenge) async
            -> (URLSession.AuthChallengeDisposition, URLCredential?) {
            (.cancelAuthenticationChallenge, nil)
        }
    }

    static func send(_ request: URLRequest) async throws -> [String: Any] {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.httpShouldSetCookies = false
        config.urlCache = nil
        config.urlCredentialStorage = nil
        config.connectionProxyDictionary = [:]
        config.timeoutIntervalForResource = 600
        let session = URLSession(configuration: config, delegate: NoCredentials(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (bytes, response) = try await session.bytes(for: request)
        guard let http = response as? HTTPURLResponse,
              response.url == request.url, !(300...399).contains(http.statusCode),
              response.expectedContentLength <= limit else { throw ModelRequestError.unavailable }
        var body = Data()
        for try await byte in bytes {
            guard body.count < limit else { throw ModelRequestError.unavailable }
            body.append(byte)
        }
        guard let text = String(data: body, encoding: .utf8) else { throw ModelRequestError.unavailable }
        return ["status": http.statusCode, "headers": ["content-type": http.mimeType ?? "application/json"], "body": text]
    }
}
