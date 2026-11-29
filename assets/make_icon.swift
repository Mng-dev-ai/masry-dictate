// Renders the app icon into an .iconset folder; build.sh turns it into AppIcon.icns.
// Usage: swift assets/make_icon.swift OUTPUT.iconset
import AppKit

let sizes = [16, 32, 128, 256, 512]

func render(pixels: Int) -> Data {
    let size = CGFloat(pixels)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0
    )!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)

    // macOS icon grid: the tile fills ~80% of the canvas with a ~22% corner radius.
    let inset = size * 0.1
    let tile = NSRect(x: inset, y: inset, width: size - 2 * inset, height: size - 2 * inset)
    let path = NSBezierPath(roundedRect: tile, xRadius: tile.width * 0.225, yRadius: tile.width * 0.225)
    NSGradient(colors: [
        NSColor(red: 0.10, green: 0.62, blue: 0.64, alpha: 1),
        NSColor(red: 0.04, green: 0.25, blue: 0.45, alpha: 1),
    ])!.draw(in: path, angle: -90)

    let config = NSImage.SymbolConfiguration(pointSize: tile.width * 0.46, weight: .semibold)
        .applying(NSImage.SymbolConfiguration(paletteColors: [.white]))
    let mic = NSImage(systemSymbolName: "mic.fill", accessibilityDescription: nil)!
        .withSymbolConfiguration(config)!
    let micRect = NSRect(
        x: tile.midX - mic.size.width / 2, y: tile.midY - mic.size.height / 2,
        width: mic.size.width, height: mic.size.height
    )
    mic.draw(in: micRect)

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let output = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
for size in sizes {
    try render(pixels: size).write(to: output.appendingPathComponent("icon_\(size)x\(size).png"))
    try render(pixels: size * 2).write(to: output.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
