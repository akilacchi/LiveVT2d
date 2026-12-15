//! Teclas asignables a expresiones, guardadas como códigos virtuales de Windows.

pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;

/// Código de una tecla a partir de su nombre: letras, números y F1–F12.
pub fn code(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(b[0]);
    }
    let n: u8 = name.strip_prefix('F')?.parse().ok()?;
    (1..=12).contains(&n).then(|| 0x6F + n)
}

pub fn name(code: u8) -> String {
    match code {
        0x70..=0x7B => format!("F{}", code - 0x6F),
        c if c.is_ascii_alphanumeric() => (c as char).to_string(),
        _ => "?".into(),
    }
}

pub fn label(code: u8, mods: u8) -> String {
    if code == 0 {
        return "sin tecla".into();
    }
    let mut s = String::new();
    for (bit, text) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Mayús+")] {
        if mods & bit != 0 {
            s += text;
        }
    }
    s + &name(code)
}

/// Teclas que ya usa la prueba de animación.
pub fn reserved(code: u8, mods: u8) -> bool {
    (mods == 0 && matches!(code, b'Q' | b'E' | b'A' | b'D')) || code == 0x74 // F5
}
