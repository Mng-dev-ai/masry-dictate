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
    key: DictationKey,
    hold: Hold,
    left_control: bool,
    alt_gr_control: bool,
}

impl KeyTracker {
    pub fn new(key: DictationKey) -> Self {
        Self { key, hold: Hold::Up, left_control: false, alt_gr_control: false }
    }

    /// `is_down` tells whether a virtual key was down before this event.
    pub fn handle(&mut self, event: KeyEvent, is_down: impl Fn(u32) -> bool) -> Option<Change> {
        if event.own {
            return None;
        }
        if event.virtual_key == VK_LCONTROL {
            if event.scan_code == ALT_GR_CONTROL_SCAN {
                self.alt_gr_control = event.down;
                return None;
            }
            self.left_control = event.down;
        }
        if event.virtual_key != self.key.virtual_key() {
            return (event.down && self.hold == Hold::Down).then_some(Change::Interrupt);
        }
        match (self.hold, event.down) {
            (Hold::Up, true) if self.modifier_is_down(is_down) => {
                self.hold = Hold::Ignored;
                None
            }
            (Hold::Up, true) => {
                self.hold = Hold::Down;
                Some(Change::Press)
            }
            (Hold::Down, false) => {
                self.hold = Hold::Up;
                Some(Change::Release)
            }
            (Hold::Ignored, false) => {
                self.hold = Hold::Up;
                None
            }
            _ => None,
        }
    }

    /// Forgets the held key, whose release went unseen, so the next press starts afresh.
    pub fn release_lost(&mut self) {
        self.hold = Hold::Up;
    }

    fn modifier_is_down(&self, is_down: impl Fn(u32) -> bool) -> bool {
        let only_alt_gr = self.alt_gr_control && !self.left_control;
        MODIFIERS
            .into_iter()
            .filter(|&key| key != self.key.virtual_key() && !(key == VK_LCONTROL && only_alt_gr))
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
            assert_eq!(tracker.handle(event(VK_RCONTROL, true), nothing_down), None);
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
}
