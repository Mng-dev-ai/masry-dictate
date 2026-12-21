import AppKit
import Carbon.HIToolbox

/// Hold-to-talk on the right Command key. Watching keys in other apps needs the Accessibility permission.
@MainActor
final class HotKey {
    static let label = "right ⌘"
    // Device-specific bit for right Command (NX_DEVICERCMDKEYMASK), so left ⌘ doesn't count.
    private static let rightCommandMask: UInt = 0x10

    private let onPress: () -> Void
    private let onRelease: () -> Void
    private let onInterrupt: () -> Void
    private var isPhysicallyDown = false
    private var monitors: [Any] = []

    init(onPress: @escaping () -> Void, onRelease: @escaping () -> Void, onInterrupt: @escaping () -> Void) {
        self.onPress = onPress
        self.onRelease = onRelease
        self.onInterrupt = onInterrupt
        install()
    }

    /// Removes and re-adds the monitors, which only receive events if Accessibility was allowed when they were added.
    func reinstall() {
        monitors.forEach(NSEvent.removeMonitor)
        install()
    }

    private func install() {
        monitors = [
            NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
                MainActor.assumeIsolated { self?.flagsChanged(event) }
            },
            NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] event in
                MainActor.assumeIsolated { self?.keyDown(event) }
            },
        ].compactMap { $0 }
    }

    private func flagsChanged(_ event: NSEvent) {
        guard event.keyCode == kVK_RightCommand else { return }
        let down = event.modifierFlags.rawValue & Self.rightCommandMask != 0
        guard down != isPhysicallyDown else { return }
        isPhysicallyDown = down
        down ? onPress() : onRelease()
    }

    /// Another key while right ⌘ is held is a shortcut (⌘C, ⌘Tab…), not dictation. The app's own ⌘V doesn't count.
    private func keyDown(_ event: NSEvent) {
        guard isPhysicallyDown, event.cgEvent?.getIntegerValueField(.eventSourceUserData) != Paster.eventTag
        else { return }
        onInterrupt()
    }
}
