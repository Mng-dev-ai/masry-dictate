import MasryKit
import Testing

private let shift: UInt = 0x20102
private let rightKeys: [(DictationKey, UInt16, UInt)] = [
    (.rightCommand, 0x36, 0x10), (.rightOption, 0x3D, 0x40), (.rightControl, 0x3E, 0x2000), (.fn, 0x3F, 0x800000),
]
private let modifierKeyCodes: [UInt16] = [0x36, 0x37, 0x38, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x7B]

struct DictationKeyTests {
    @Test(arguments: rightKeys)
    func eachKeyDecodesItsOwnFlagAndIgnoresOtherKeys(key: DictationKey, keyCode: UInt16, flag: UInt) {
        #expect(key.change(keyCode: keyCode, flags: flag | shift) == .down)
        #expect(key.change(keyCode: keyCode, flags: shift) == .up)
        for other in modifierKeyCodes where other != keyCode {
            #expect(key.change(keyCode: other, flags: flag | shift) == nil)
        }
    }

    @Test func leftCommandBitIsNotRightCommand() {
        let leftCommand: UInt = 0x100008
        #expect(DictationKey.rightCommand.change(keyCode: 0x37, flags: leftCommand) == nil)
        #expect(DictationKey.rightCommand.change(keyCode: 0x36, flags: leftCommand) == .up)
    }

    @Test func aNewKeyAppliesFromItsNextPress() {
        var tracker = DictationKeyTracker(key: .rightCommand)
        #expect(tracker.flagsChanged(keyCode: 0x36, flags: 0x100010) == .down)
        tracker.key = .fn
        #expect(tracker.flagsChanged(keyCode: 0x3F, flags: 0x900010) == nil)
        #expect(tracker.flagsChanged(keyCode: 0x3F, flags: 0x100010) == nil)
        #expect(tracker.isDown)
        #expect(tracker.flagsChanged(keyCode: 0x36, flags: 0) == .up)
        #expect(tracker.flagsChanged(keyCode: 0x36, flags: 0x100010) == nil)
        #expect(tracker.flagsChanged(keyCode: 0x3F, flags: 0x800000) == .down)
        #expect(tracker.flagsChanged(keyCode: 0x3F, flags: 0) == .up)
        #expect(!tracker.isDown)
    }

    @Test func aLostReleaseLetsTheNextPressStart() {
        var tracker = DictationKeyTracker(key: .rightOption)
        #expect(tracker.flagsChanged(keyCode: 0x3D, flags: 0x80040) == .down)
        tracker.releaseLost()
        #expect(!tracker.isDown)
        #expect(tracker.flagsChanged(keyCode: 0x3D, flags: 0x80040) == .down)
    }
}
