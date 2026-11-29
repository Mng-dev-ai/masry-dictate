import AppKit
import MasryEngine

/// First-launch window that downloads the models, with progress and a retry after failures.
@MainActor
final class SetupWindow: NSObject {
    var onDownload: (() -> Void)?

    private let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 460, height: 230),
        styleMask: [.titled, .closable],
        backing: .buffered,
        defer: true
    )
    private let message = NSTextField(wrappingLabelWithString: "")
    private let progress = NSProgressIndicator()
    private let status = NSTextField(labelWithString: "")
    private let button = NSButton(title: "Download", target: nil, action: nil)

    override init() {
        super.init()
        window.title = "Set Up Masry Dictate"
        window.isReleasedWhenClosed = false

        let memory = ProcessInfo.processInfo.physicalMemory / 1_073_741_824
        var text = "Masry Dictate runs entirely on this Mac. It needs to download two models once "
            + "(\(ModelStore.downloadSize)): one that turns Egyptian Arabic speech into text, and one that translates it."
        if memory < 16 {
            text += "\n\nThis Mac has \(memory) GB of memory; the models need about 9 GB, so it may be slow."
        }
        message.stringValue = text
        message.preferredMaxLayoutWidth = 412

        progress.isIndeterminate = false
        progress.minValue = 0
        progress.maxValue = 1
        progress.isHidden = true
        status.textColor = .secondaryLabelColor
        status.font = .systemFont(ofSize: NSFont.smallSystemFontSize)

        button.bezelStyle = .push
        button.keyEquivalent = "\r"
        button.target = self
        button.action = #selector(startDownload)
        let quit = NSButton(title: "Quit", target: NSApp, action: #selector(NSApplication.terminate(_:)))
        quit.bezelStyle = .push
        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        let buttons = NSStackView(views: [spacer, quit, button])

        let stack = NSStackView(views: [message, progress, status, buttons])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 12
        stack.edgeInsets = NSEdgeInsets(top: 20, left: 24, bottom: 20, right: 24)
        stack.setCustomSpacing(20, after: status)
        progress.widthAnchor.constraint(equalToConstant: 412).isActive = true
        buttons.widthAnchor.constraint(equalToConstant: 412).isActive = true
        window.contentView = stack
        window.setContentSize(stack.fittingSize)
    }

    func show() {
        window.center()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    func update(stage: String, progress value: Progress) {
        progress.doubleValue = value.fractionCompleted
        let done = ByteCountFormatter.string(fromByteCount: value.completedUnitCount, countStyle: .file)
        let total = ByteCountFormatter.string(fromByteCount: value.totalUnitCount, countStyle: .file)
        status.stringValue = "Downloading \(stage): \(done) of \(total)"
    }

    func showFailure(_ error: Error) {
        progress.isHidden = true
        status.stringValue = "Download failed: \(error.localizedDescription). It resumes where it stopped."
        button.title = "Retry"
        button.isEnabled = true
    }

    func close() {
        window.close()
    }

    @objc private func startDownload() {
        button.isEnabled = false
        progress.isHidden = false
        progress.doubleValue = 0
        status.stringValue = "Starting download…"
        onDownload?()
    }
}
