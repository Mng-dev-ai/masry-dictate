import AppKit
import Carbon.HIToolbox
import IOKit.hidsystem

/// The key held to dictate.
public enum DictationKey: String, CaseIterable, Sendable {
    case rightCommand
    case rightOption
    case rightControl
    case fn

    public enum Change: Sendable {
        case down
        case up
    }

    /// The name in the Settings popup.
    public var title: String {
        switch self {
        case .rightCommand: "Right ⌘"
        case .rightOption: "Right ⌥"
        case .rightControl: "Right ⌃"
        case .fn: "Fn (🌐)"
        }
    }

    /// The name inside a sentence, as in "Hold right ⌘ and speak".
    public var label: String {
        switch self {
        case .rightCommand: "right ⌘"
        case .rightOption: "right ⌥"
        case .rightControl: "right ⌃"
        case .fn: "fn"
        }
    }

    private var keyCode: Int {
        switch self {
        case .rightCommand: kVK_RightCommand
        case .rightOption: kVK_RightOption
        case .rightControl: kVK_RightControl
        case .fn: kVK_Function
        }
    }

    /// The flag set while this key is down: the right-side device bit, so the left key doesn't count.
    private var mask: UInt {
        switch self {
        case .rightCommand: UInt(NX_DEVICERCMDKEYMASK)
        case .rightOption: UInt(NX_DEVICERALTKEYMASK)
        case .rightControl: UInt(NX_DEVICERCTLKEYMASK)
        case .fn: NSEvent.ModifierFlags.function.rawValue
        }
    }

    /// What a `flagsChanged` event with `keyCode` and `flags` does to this key, or nil when it is about another key.
    public func change(keyCode: UInt16, flags: UInt) -> Change? {
        guard Int(keyCode) == self.keyCode else { return nil }
        return flags & mask != 0 ? .down : .up
    }
}

/// Follows the dictation key through `flagsChanged` events. A newly chosen key is used from its next press; until
/// then the key being held is followed to its release.
public struct DictationKeyTracker: Sendable {
    public var key: DictationKey
    private var held: DictationKey?

    public init(key: DictationKey) {
        self.key = key
    }

    public var isDown: Bool { held != nil }

    /// Forgets the held key, whose release went unseen, so the next press starts afresh.
    public mutating func releaseLost() {
        held = nil
    }

    /// `.down` when the key goes down, `.up` when the held key goes up, else nil.
    public mutating func flagsChanged(keyCode: UInt16, flags: UInt) -> DictationKey.Change? {
        switch (held ?? key).change(keyCode: keyCode, flags: flags) {
        case .down where held == nil:
            held = key
            return .down
        case .up where held != nil:
            held = nil
            return .up
        default:
            return nil
        }
    }
}
