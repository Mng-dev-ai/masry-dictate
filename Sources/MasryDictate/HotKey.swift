import AppKit
import MasryKit

/// Hold-to-talk on the chosen dictation key. Watching keys in other apps needs the Accessibility permission.
@MainActor
final class HotKey {
    private let onPress: () -> Void
    private let onRelease: () -> Void
    private let onInterrupt: () -> Void
    private var tracker: DictationKeyTracker
    private var monitors: [Any] = []

    init(
        key: DictationKey, onPress: @escaping () -> Void, onRelease: @escaping () -> Void,
        onInterrupt: @escaping () -> Void
    ) {
        tracker = DictationKeyTracker(key: key)
        self.onPress = onPress
        self.onRelease = onRelease
        self.onInterrupt = onInterrupt
        install()
    }

    /// The key to follow from its next press.
    var key: DictationKey {
        get { tracker.key }
        set { tracker.key = newValue }
    }

    var isDown: Bool { tracker.isDown }

    /// Forgets the held key, whose release went unseen.
    func releaseLost() {
        tracker.releaseLost()
    }

    /// Removes and re-adds the monitors; the global ones only receive events if Accessibility was allowed when they were
    /// added.
    func reinstall() {
        monitors.forEach(NSEvent.removeMonitor)
        install()
    }

    /// Global monitors see events sent to other apps, local ones those sent to this app's own windows.
    private func install() {
        monitors = [
            NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
                MainActor.assumeIsolated { self?.flagsChanged(event) }
            },
            NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] event in
                MainActor.assumeIsolated { self?.keyDown(event) }
            },
            NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
                MainActor.assumeIsolated { self?.flagsChanged(event) }
                return event
            },
            NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                MainActor.assumeIsolated { self?.keyDown(event) }
                return event
            },
        ].compactMap { $0 }
    }

    private func flagsChanged(_ event: NSEvent) {
        switch tracker.flagsChanged(keyCode: event.keyCode, flags: event.modifierFlags.rawValue) {
        case .down: onPress()
        case .up: onRelease()
        case nil: break
        }
    }

    /// Another key while the dictation key is held is a shortcut (⌘C, ⌘Tab…), not dictation. The app's own ⌘V doesn't
    /// count.
    private func keyDown(_ event: NSEvent) {
        guard tracker.isDown, event.cgEvent?.getIntegerValueField(.eventSourceUserData) != Paster.eventTag
        else { return }
        onInterrupt()
    }
}
