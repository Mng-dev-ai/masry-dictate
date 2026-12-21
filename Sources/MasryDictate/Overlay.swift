import AppKit
import MasryKit

/// Floating pill near the bottom of the screen: a live level meter while listening, a spinner while working, or a
/// notice.
@MainActor
final class Overlay {
    private let panel: NSPanel
    private let icon = NSImageView()
    private let label = NSTextField(labelWithString: "")
    private let meter = LevelMeter()
    private let spinner = NSProgressIndicator()
    private let stack: NSStackView
    private var visibleFrame = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame ?? .zero
    private var shown: PillContent?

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
        label.lineBreakMode = .byTruncatingTail
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        spinner.style = .spinning
        spinner.controlSize = .small
        stack = NSStackView(views: [icon, spinner, label, meter])
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 0, left: 14, bottom: 0, right: 14)
        stack.translatesAutoresizingMaskIntoConstraints = false
        background.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: background.centerXAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: background.leadingAnchor),
            stack.centerYAnchor.constraint(equalTo: background.centerYAnchor),
            meter.widthAnchor.constraint(equalToConstant: 44),
            meter.heightAnchor.constraint(equalToConstant: 18),
        ])
        panel.contentView = background
    }

    /// Moves the pill to the screen holding the pointer. Called at key-down only.
    func moveToPointerScreen() {
        let mouse = NSEvent.mouseLocation
        if let screen = NSScreen.screens.first(where: { $0.frame.contains(mouse) }) ?? NSScreen.main
            ?? NSScreen.screens.first
        {
            visibleFrame = screen.visibleFrame
        }
        shown = nil
    }

    func show(_ content: PillContent, level: Float) {
        meter.level = CGFloat(level)
        if content != shown { configure(content) }
        panel.orderFrontRegardless()
    }

    func hide() {
        shown = nil
        spinner.stopAnimation(nil)
        panel.orderOut(nil)
    }

    /// The pill drawn offscreen as PNG, for `--render`.
    func png(_ content: PillContent, level: Float, appearance: NSAppearance) -> Data {
        panel.appearance = appearance
        meter.level = CGFloat(level)
        configure(content)
        let view = panel.contentView!
        view.layoutSubtreeIfNeeded()
        let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
        appearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: view.bounds, to: bitmap) }
        return bitmap.representation(using: .png, properties: [:])!
    }

    private func configure(_ content: PillContent) {
        shown = content
        switch content.kind {
        case .listening:
            icon.image = NSImage(systemSymbolName: "mic.fill", accessibilityDescription: content.text)
            icon.contentTintColor = .systemRed
        case .working: break
        case .notice(let symbol):
            icon.image = NSImage(systemSymbolName: symbol, accessibilityDescription: content.text)
            icon.contentTintColor = .labelColor
        }
        icon.isHidden = content.kind == .working
        spinner.isHidden = content.kind != .working
        content.kind == .working ? spinner.startAnimation(nil) : spinner.stopAnimation(nil)
        meter.isHidden = content.kind != .listening
        label.stringValue = content.text
        panel.setFrame(PillContent.frame(fittingWidth: stack.fittingSize.width, in: visibleFrame), display: true)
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
