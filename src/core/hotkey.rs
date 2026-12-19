//! Parsing shortcuts like "Win+Alt+B" into modifier flags and a virtual key.

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

impl Hotkey {
    pub fn parse(s: &str) -> Result<Hotkey, String> {
        let mut modifiers = 0;
        let mut vk = None;
        for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            let lower = part.to_ascii_lowercase();
            match lower.as_str() {
                "win" | "windows" | "super" => modifiers |= MOD_WIN,
                "alt" => modifiers |= MOD_ALT,
                "ctrl" | "control" => modifiers |= MOD_CONTROL,
                "shift" => modifiers |= MOD_SHIFT,
                _ => {
                    if vk.is_some() {
                        return Err(format!("more than one key in \"{s}\""));
                    }
                    vk = Some(key_code(&lower).ok_or_else(|| format!("unknown key \"{part}\""))?);
                }
            }
        }
        let vk = vk.ok_or_else(|| format!("no key in \"{s}\""))?;
        if modifiers == 0 {
            return Err(format!("\"{s}\" needs Ctrl, Alt, Shift or Win"));
        }
        Ok(Hotkey { modifiers, vk })
    }
}

fn key_code(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.len() == 1 {
        let c = b[0].to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    Some(match k {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "`" | "backtick" => 0xC0,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default() {
        let h = Hotkey::parse("Win+Alt+B").unwrap();
        assert_eq!(h.modifiers, MOD_WIN | MOD_ALT);
        assert_eq!(h.vk, b'B' as u32);
    }

    #[test]
    fn is_case_and_space_insensitive() {
        assert_eq!(
            Hotkey::parse(" ctrl + SHIFT + space ").unwrap(),
            Hotkey {
                modifiers: MOD_CONTROL | MOD_SHIFT,
                vk: 0x20
            }
        );
    }

    #[test]
    fn function_keys() {
        assert_eq!(Hotkey::parse("Win+F2").unwrap().vk, 0x71);
        assert!(Hotkey::parse("Win+F25").is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Hotkey::parse("B").is_err());
        assert!(Hotkey::parse("Ctrl+").is_err());
        assert!(Hotkey::parse("Ctrl+A+B").is_err());
        assert!(Hotkey::parse("Ctrl+Banana").is_err());
        assert!(Hotkey::parse("").is_err());
    }
}
