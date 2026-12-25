// Test harness only. The companion extension calls AppleEngine directly.
// swiftc -parse-as-library Engine.swift Runner.swift -o engine
import Foundation

@main
private enum Runner {
    static func main() async throws {
        var input = Data()
        while input.count <= AppleEngine.maxRequestBytes {
            let remaining = AppleEngine.maxRequestBytes + 1 - input.count
            guard let chunk = try FileHandle.standardInput.read(upToCount: remaining),
                  !chunk.isEmpty else { break }
            input.append(chunk)
        }
        let reply = await AppleEngine.handle(input)
        try FileHandle.standardOutput.write(contentsOf: reply + Data([10]))
    }
}
