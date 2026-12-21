import AppKit
import MasryKit

/// Pastes into the focused app by posting ⌘V, tagged so `HotKey` can tell it from the user's keys.
struct Paster: KeyPoster {
    static let eventTag: Int64 = 0x4D41_5352
    private static let vKey: CGKeyCode = 9

    var canPost: Bool { AXIsProcessTrusted() }

    func postPaste() {
        let source = CGEventSource(stateID: .combinedSessionState)
        for keyDown in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: Self.vKey, keyDown: keyDown)
            event?.flags = .maskCommand
            event?.setIntegerValueField(.eventSourceUserData, value: Self.eventTag)
            event?.post(tap: .cghidEventTap)
        }
    }
}

extension NSPasteboard: Clipboard {
    public var contents: ClipboardContents {
        get {
            pasteboardItems?.map { item in
                item.types.compactMap { type in item.data(forType: type).map { (type, $0) } }
            } ?? []
        }
        set {
            clearContents()
            writeObjects(newValue.map { pairs in
                let item = NSPasteboardItem()
                pairs.forEach { item.setData($0.data, forType: $0.type) }
                return item
            })
        }
    }
}

extension NSWorkspace: FrontmostAppLookup {
    public var frontmostPID: pid_t? { frontmostApplication?.processIdentifier }
}
