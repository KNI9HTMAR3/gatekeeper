//! Keys that work in every program, written like `Ctrl+Alt+G`.

use windows::{
    core::{w, Error, Result, PCWSTR},
    Win32::{
        Foundation::{ERROR_NOT_SUPPORTED, HANDLE, HWND},
        UI::{
            Input::KeyboardAndMouse::{
                GetKeyboardLayout, MapVirtualKeyExW, RegisterHotKey, ToUnicodeEx, UnregisterHotKey,
                HOT_KEY_MODIFIERS, MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
                VK_CONTROL, VK_MENU, VK_SHIFT,
            },
            WindowsAndMessaging::{FindWindowW, GetPropW, RemovePropW, SetPropW},
        },
    },
};

use crate::{config::Config, route::Modifiers};

/// Any number will do: ids belong to the thread or window that uses them.
const PROBE: i32 = 1;

/// What a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    CopiedLink,
    NextSpace,
}

impl Purpose {
    pub const ALL: [Self; 2] = [Self::CopiedLink, Self::NextSpace];

    /// The name the settings window uses.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "copied_link" => Some(Self::CopiedLink),
            "next_space" => Some(Self::NextSpace),
            _ => None,
        }
    }

    pub fn id(self) -> i32 {
        match self {
            Self::CopiedLink => 1,
            Self::NextSpace => 2,
        }
    }

    pub fn key_in(self, config: &Config) -> &str {
        match self {
            Self::CopiedLink => &config.copied_link_key,
            Self::NextSpace => &config.next_space_key,
        }
    }

    /// On the daemon's window while this key does not work.
    fn useless(self) -> PCWSTR {
        match self {
            Self::CopiedLink => w!("BetterlinkKeyUseless"),
            Self::NextSpace => w!("BetterlinkSpaceKeyUseless"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    modifiers: Modifiers,
    /// An upper-case letter or a digit.
    key: char,
}

impl Hotkey {
    /// At least two of Ctrl, Alt and Shift are needed. With fewer, the key would
    /// be lost to other programs, for which it means copy, paste or a letter.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::default();
        let mut parts: Vec<_> = text.split('+').map(str::trim).collect();
        let last = parts.pop()?.to_ascii_uppercase();
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => modifiers.ctrl = true,
                "alt" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                _ => return None,
            }
        }
        let held = [modifiers.ctrl, modifiers.alt, modifiers.shift];
        let mut chars = last.chars();
        let key = chars.next().filter(char::is_ascii_alphanumeric)?;
        let is_valid = chars.next().is_none() && held.iter().filter(|h| **h).count() >= 2;
        is_valid.then_some(Self { modifiers, key })
    }

    /// From now on pressing it sends `WM_HOTKEY` with `id` to `window`. Fails if
    /// another program uses the key, or if it types a character: AltGr, with
    /// which many keyboards type `@` or `]`, is Ctrl+Alt to Windows.
    pub fn register(self, window: HWND, id: i32) -> Result<()> {
        self.register_for(Some(window), id)
    }

    fn register_for(self, window: Option<HWND>, id: i32) -> Result<()> {
        if self.types_a_character() {
            return Err(Error::from(ERROR_NOT_SUPPORTED.to_hresult()));
        }
        let flag = |is_on: bool, flag: HOT_KEY_MODIFIERS| match is_on {
            true => flag,
            false => HOT_KEY_MODIFIERS::default(),
        };
        let modifiers = flag(self.modifiers.ctrl, MOD_CONTROL)
            | flag(self.modifiers.alt, MOD_ALT)
            | flag(self.modifiers.shift, MOD_SHIFT)
            | MOD_NOREPEAT;
        // SAFETY: no pointers. Letters and digits are their own key codes.
        unsafe { RegisterHotKey(window, id, modifiers, u32::from(self.key)) }
    }

    fn types_a_character(self) -> bool {
        const IS_DOWN: u8 = 0x80;
        /// Leaves accents that wait for their letter alone.
        const NO_CHANGE: u32 = 1 << 2;
        if !(self.modifiers.ctrl && self.modifiers.alt) {
            return false;
        }
        let mut keys = [0; 256];
        keys[usize::from(VK_CONTROL.0)] = IS_DOWN;
        keys[usize::from(VK_MENU.0)] = IS_DOWN;
        if self.modifiers.shift {
            keys[usize::from(VK_SHIFT.0)] = IS_DOWN;
        }
        let key = u32::from(self.key);
        let mut typed = [0; 8];
        // SAFETY: the arrays outlive the call and have the sizes it expects.
        let length = unsafe {
            let layout = GetKeyboardLayout(0);
            let scan = MapVirtualKeyExW(key, MAPVK_VK_TO_VSC, Some(layout));
            ToUnicodeEx(key, scan, &keys, &mut typed, NO_CHANGE, Some(layout))
        };
        // Negative for an accent. A control character is not typed.
        length < 0 || length > 0 && typed[0] >= u16::from(b' ')
    }

    /// Whether no program uses the key, this one included.
    pub fn is_free(self) -> bool {
        let is_free = self.register_for(None, PROBE).is_ok();
        if is_free {
            // SAFETY: registered by this thread just now.
            let _ = unsafe { UnregisterHotKey(None, PROBE) };
        }
        is_free
    }
}

pub fn unregister(window: HWND, id: i32) {
    // SAFETY: no pointers. Fails harmlessly if nothing was registered.
    let _ = unsafe { UnregisterHotKey(Some(window), id) };
}

/// Let the settings know whether the key works.
pub fn report(window: HWND, purpose: Purpose, is_working: bool) {
    // SAFETY: our own window. The value is never used as a handle.
    unsafe {
        if is_working {
            let _ = RemovePropW(window, purpose.useless());
        } else {
            let _ = SetPropW(
                window,
                purpose.useless(),
                Some(HANDLE(std::ptr::dangling_mut())),
            );
        }
    }
}

/// Whether a running daemon could not get this key.
pub fn is_useless(purpose: Purpose) -> bool {
    // SAFETY: static strings. A window that is gone has no properties.
    unsafe {
        FindWindowW(w!("BetterlinkMain"), None)
            .is_ok_and(|window| !GetPropW(window, purpose.useless()).is_invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_two_held_keys_and_one_letter_or_digit() {
        let key = Hotkey::parse("ctrl + Alt+g").unwrap();
        assert_eq!((key.key, key.modifiers.shift), ('G', false));
        assert!(key.modifiers.ctrl && key.modifiers.alt);
        assert!(Hotkey::parse("Ctrl+Shift+7").is_some());
        for bad in [
            "",
            "G",
            "Ctrl+C",
            "Ctrl+Ctrl+C",
            "Ctrl+Alt",
            "Ctrl+Alt+",
            "Ctrl+Alt+F5",
            "Win+Alt+G",
            "Ctrl+Alt+é",
        ] {
            assert_eq!(Hotkey::parse(bad), None, "{bad}");
        }
    }
}
