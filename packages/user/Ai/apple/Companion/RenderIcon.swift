// Render the AI listing's vector mark at each macOS resolution during the build.
import AppKit

let path = CommandLine.arguments
let source = URL(fileURLWithPath: path[1])
let iconset = URL(fileURLWithPath: path[2])
let web = URL(fileURLWithPath: path[3])
guard let mark = NSImage(contentsOf: source) else { fatalError("Missing AI icon.") }

func render(_ size: Int, padded: Bool, to path: URL) throws {
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    ), let context = NSGraphicsContext(bitmapImageRep: rep) else {
        fatalError("Unable to render the icon.")
    }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    let inset = CGFloat(size) * (padded ? 0.098 : 0)
    let width = CGFloat(size) - 2 * inset
    let box = CGRect(x: inset, y: inset, width: width, height: width)
    let radius = width * 0.225
    NSBezierPath(roundedRect: box, xRadius: radius, yRadius: radius).addClip()
    mark.draw(in: box)
    NSGraphicsContext.restoreGraphicsState()
    try rep.representation(using: .png, properties: [:])!.write(to: path)
}

for n in [16, 32, 128, 256, 512] {
    for scale in 1...2 {
        let suffix = scale == 1 ? "" : "@2x"
        let name = "icon_\(n)x\(n)\(suffix).png"
        try render(n * scale, padded: true, to: iconset.appendingPathComponent(name))
    }
}
for n in [48, 96, 128] {
    try render(n, padded: false, to: web.appendingPathComponent("icon-\(n).png"))
}
