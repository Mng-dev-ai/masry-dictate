import AppKit

/// Floating pill near the mouse pointer: a live level meter while listening, then a spinner while translating.
@MainActor
final class Overlay {
    private let panel: NSPanel
    private let icon = NSImageView()
    private let label = NSTextField(labelWithString: "")
    private let meter = LevelMeter()
    private let spinner = NSProgressIndicator()

    init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 190, height: 40),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )
        panel.level = .statusBar
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]

        let background = NSVisualEffectView()
        background.material = .hudWindow
        background.state = .active
        background.wantsLayer = true
        background.layer?.cornerRadius = 20
        background.layer?.masksToBounds = true

        label.font = .systemFont(ofSize: 13, weight: .medium)
        spinner.style = .spinning
        spinner.controlSize = .small
        let stack = NSStackView(views: [icon, label, meter, spinner])
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 0, left: 14, bottom: 0, right: 14)
        stack.translatesAutoresizingMaskIntoConstraints = false
        background.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: background.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: background.trailingAnchor),
            stack.centerYAnchor.constraint(equalTo: background.centerYAnchor),
            meter.widthAnchor.constraint(equalToConstant: 44),
            meter.heightAnchor.constraint(equalToConstant: 18),
        ])
        panel.contentView = background
    }

    func showListening() {
        configure(symbol: "mic.fill", tint: .systemRed, text: "Listening", busy: false)
        meter.level = 0
        placeNearMouse()
        panel.orderFrontRegardless()
    }

    func update(level: Float) {
        meter.level = CGFloat(level)
    }

    func showWorking() {
        configure(symbol: "character.bubble", tint: .labelColor, text: "Translating", busy: true)
        panel.orderFrontRegardless()
    }

    func hide() {
        spinner.stopAnimation(nil)
        panel.orderOut(nil)
    }

    private func configure(symbol: String, tint: NSColor, text: String, busy: Bool) {
        icon.image = NSImage(systemSymbolName: symbol, accessibilityDescription: text)
        icon.contentTintColor = tint
        label.stringValue = text
        meter.isHidden = busy
        spinner.isHidden = !busy
        busy ? spinner.startAnimation(nil) : spinner.stopAnimation(nil)
    }

    private func placeNearMouse() {
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(mouse) } ?? NSScreen.main!
        let size = panel.frame.size
        var origin = NSPoint(x: mouse.x - size.width / 2, y: mouse.y - size.height - 24)
        let bounds = screen.visibleFrame
        origin.x = min(max(origin.x, bounds.minX + 8), bounds.maxX - size.width - 8)
        if origin.y < bounds.minY + 8 { origin.y = mouse.y + 24 }
        panel.setFrameOrigin(origin)
    }
}

/// Five bars whose height follows the microphone level.
private final class LevelMeter: NSView {
    private static let weights: [CGFloat] = [0.45, 0.75, 1, 0.75, 0.45]

    var level: CGFloat = 0 { didSet { needsDisplay = true } }

    override func draw(_ dirtyRect: NSRect) {
        let barWidth: CGFloat = 4
        let gap = (bounds.width - barWidth * CGFloat(Self.weights.count)) / CGFloat(Self.weights.count - 1)
        NSColor.labelColor.setFill()
        for (index, weight) in Self.weights.enumerated() {
            let height = max(barWidth, bounds.height * level * weight)
            let rect = NSRect(
                x: CGFloat(index) * (barWidth + gap), y: (bounds.height - height) / 2,
                width: barWidth, height: height
            )
            NSBezierPath(roundedRect: rect, xRadius: barWidth / 2, yRadius: barWidth / 2).fill()
        }
    }
}
