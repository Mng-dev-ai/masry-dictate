use serde::{Deserialize, Serialize};

const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_RMENU: u32 = 0xA5;
/// Left and right Shift, Ctrl, Alt and Windows.
pub const MODIFIERS: [u32; 8] = [0xA0, 0xA1, VK_LCONTROL, VK_RCONTROL, 0xA4, VK_RMENU, 0x5B, 0x5C];
/// The scan code of the Left Ctrl that Windows adds to AltGr.
const ALT_GR_CONTROL_SCAN: u32 = 0x21D;

/// The key held to dictate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DictationKey {
    #[default]
    RightControl,
    RightAlt,
}

impl DictationKey {
    pub const ALL: [Self; 2] = [Self::RightControl, Self::RightAlt];

    pub fn label(self) -> &'static str {
        match self {
            Self::RightControl => "Right Ctrl",
            Self::RightAlt => "Right Alt",
        }
    }

    pub fn virtual_key(self) -> u32 {
        match self {
            Self::RightControl => VK_RCONTROL,
            Self::RightAlt => VK_RMENU,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub virtual_key: u32,
    pub scan_code: u32,
    pub down: bool,
    /// Sent by this app.
    pub own: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Press,
    /// Another key went down while the dictation key is held: a shortcut, not dictation.
    Interrupt,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Up,
    Down,
    /// Down since a moment another modifier was down, so it doesn't dictate until its next press.
    Ignored,
}

/// Follows the dictation key through keyboard events.
#[derive(Debug)]
pub struct KeyTracker {
    /// The key it follows; a held one until its release.
    key: DictationKey,
    /// The key to follow from the next press.
    next_key: DictationKey,
    hold: Hold,
    /// The Left Ctrl that is down is only the one Windows adds to AltGr.
    only_alt_gr_control: bool,
}

impl KeyTracker {
    pub fn new(key: DictationKey) -> Self {
        Self { key, next_key: key, hold: Hold::Up, only_alt_gr_control: false }
    }

    /// Follows `key` from the next press.
    pub fn set_key(&mut self, key: DictationKey) {
        self.next_key = key;
    }

    /// The key that was pressed last, or the one to press.
    pub fn key(&self) -> DictationKey {
        self.key
    }

    /// `is_down` tells whether a virtual key was down before this event.
    pub fn handle(&mut self, event: KeyEvent, is_down: impl Fn(u32) -> bool) -> Option<Change> {
        if event.own {
            return None;
        }
        if event.virtual_key == VK_LCONTROL && event.scan_code == ALT_GR_CONTROL_SCAN {
            if !event.down {
                self.only_alt_gr_control = false;
            } else if !is_down(VK_RMENU) {
                self.only_alt_gr_control = !is_down(VK_LCONTROL);
            }
            return None;
        }
        if event.virtual_key == VK_LCONTROL && event.down {
            self.only_alt_gr_control = false;
        }
        // A held key that isn't down any more was released unseen.
        if self.key != self.next_key && (self.hold == Hold::Up || !is_down(self.key.virtual_key())) {
            self.key = self.next_key;
            self.hold = Hold::Up;
        }
        if event.virtual_key != self.key.virtual_key() {
            return (event.down && self.hold == Hold::Down).then_some(Change::Interrupt);
        }
        let previous = self.hold;
        if !event.down {
            self.hold = Hold::Up;
            return (previous == Hold::Down).then_some(Change::Release);
        }
        // Held but up before this event: its release went unseen, so this is a new press and not a repeat.
        if previous != Hold::Up && is_down(event.virtual_key) {
            return None;
        }
        if self.modifier_is_down(is_down) {
            self.hold = Hold::Ignored;
            return (previous == Hold::Down).then_some(Change::Interrupt);
        }
        self.hold = Hold::Down;
        Some(Change::Press)
    }

    /// Forgets the held key, whose release went unseen, so the next press starts afresh.
    pub fn release_lost(&mut self) {
        self.hold = Hold::Up;
    }

    fn modifier_is_down(&self, is_down: impl Fn(u32) -> bool) -> bool {
        MODIFIERS
            .into_iter()
            .filter(|&key| key != self.key.virtual_key() && !(key == VK_LCONTROL && self.only_alt_gr_control))
            .any(is_down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_LSHIFT: u32 = 0xA0;

    fn event(virtual_key: u32, down: bool) -> KeyEvent {
        KeyEvent { virtual_key, scan_code: 0, down, own: false }
    }

    fn nothing_down(_: u32) -> bool {
        false
    }

    #[test]
    fn any_other_key_down_interrupts_but_repeats_and_own_events_do_not() {
        for other in [u32::from(b'C'), VK_LSHIFT] {
            let mut tracker = KeyTracker::new(DictationKey::RightControl);
            assert_eq!(tracker.handle(event(VK_RCONTROL, true), nothing_down), Some(Change::Press));
            assert_eq!(tracker.handle(event(VK_RCONTROL, true), |key| key == VK_RCONTROL), None);
            let own = KeyEvent { own: true, ..event(u32::from(b'V'), true) };
            assert_eq!(tracker.handle(own, nothing_down), None);
            assert_eq!(tracker.handle(event(other, true), nothing_down), Some(Change::Interrupt));
            assert_eq!(tracker.handle(event(VK_RCONTROL, false), nothing_down), Some(Change::Release));
        }
    }

    #[test]
    fn only_a_physical_left_control_blocks_or_interrupts_right_alt() {
        let alt_gr_control = |down| KeyEvent { scan_code: ALT_GR_CONTROL_SCAN, ..event(VK_LCONTROL, down) };
        let left_control_down = |key| key == VK_LCONTROL;

        let mut tracker = KeyTracker::new(DictationKey::RightAlt);
        assert_eq!(tracker.handle(alt_gr_control(true), nothing_down), None);
        assert_eq!(tracker.handle(event(VK_RMENU, true), left_control_down), Some(Change::Press));
        assert_eq!(tracker.handle(alt_gr_control(true), left_control_down), None);
        assert_eq!(tracker.handle(event(VK_LCONTROL, true), left_control_down), Some(Change::Interrupt));

        let mut tracker = KeyTracker::new(DictationKey::RightAlt);
        assert_eq!(tracker.handle(event(VK_LCONTROL, true), nothing_down), None);
        assert_eq!(tracker.handle(alt_gr_control(true), left_control_down), None);
        assert_eq!(tracker.handle(event(VK_RMENU, true), left_control_down), None);
        assert_eq!(tracker.handle(event(VK_RMENU, false), left_control_down), None);
    }

    #[test]
    fn a_press_after_an_ignored_one_whose_release_went_unseen_records() {
        let mut tracker = KeyTracker::new(DictationKey::RightControl);
        let shift_down = |key| key == VK_LSHIFT;
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), shift_down), None);
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), |key| key == VK_RCONTROL), None);
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), nothing_down), Some(Change::Press));
    }

    #[test]
    fn a_left_control_whose_release_went_unseen_does_not_block_right_alt() {
        let alt_gr_control = KeyEvent { scan_code: ALT_GR_CONTROL_SCAN, ..event(VK_LCONTROL, true) };
        let mut tracker = KeyTracker::new(DictationKey::RightAlt);
        assert_eq!(tracker.handle(event(VK_LCONTROL, true), nothing_down), None);
        assert_eq!(tracker.handle(alt_gr_control, nothing_down), None);
        assert_eq!(tracker.handle(event(VK_RMENU, true), |key| key == VK_LCONTROL), Some(Change::Press));
    }

    #[test]
    fn a_new_key_applies_from_the_press_after_the_hold() {
        let right_control_down = |key| key == VK_RCONTROL;
        let mut tracker = KeyTracker::new(DictationKey::RightControl);
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), nothing_down), Some(Change::Press));
        tracker.set_key(DictationKey::RightAlt);
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), right_control_down), None);
        assert_eq!(tracker.key(), DictationKey::RightControl);
        assert_eq!(tracker.handle(event(VK_RCONTROL, false), right_control_down), Some(Change::Release));
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), nothing_down), None);
        assert_eq!(tracker.handle(event(VK_RCONTROL, false), right_control_down), None);
        assert_eq!(tracker.handle(event(VK_RMENU, true), nothing_down), Some(Change::Press));
        assert_eq!(tracker.key(), DictationKey::RightAlt);
    }

    #[test]
    fn a_physical_left_control_blocks_right_control_after_an_alt_gr_whose_release_went_unseen() {
        let alt_gr_control = KeyEvent { scan_code: ALT_GR_CONTROL_SCAN, ..event(VK_LCONTROL, true) };
        let mut tracker = KeyTracker::new(DictationKey::RightControl);
        assert_eq!(tracker.handle(alt_gr_control, nothing_down), None);
        assert_eq!(tracker.handle(event(VK_LCONTROL, true), nothing_down), None);
        assert_eq!(tracker.handle(event(VK_RCONTROL, true), |key| key == VK_LCONTROL), None);
    }
}
