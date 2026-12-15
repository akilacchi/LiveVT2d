//! Ratón y teclas de todo el sistema, aunque la ventana no tenga el foco.
//! Fuera de Windows devuelve `None` y se usa lo que vea la ventana.

#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn GetCursorPos(point: *mut Point) -> i32;
        pub fn GetAsyncKeyState(key: i32) -> i16;
    }
}

/// Posición del cursor en píxeles de pantalla.
#[cfg(windows)]
pub fn cursor() -> Option<(f32, f32)> {
    let mut p = win::Point { x: 0, y: 0 };
    // SAFETY: `p` es un POINT válido y escribible durante toda la llamada.
    (unsafe { win::GetCursorPos(&mut p) } != 0).then_some((p.x as f32, p.y as f32))
}

/// `key` es un código virtual; para letras, la mayúscula (b'Q').
#[cfg(windows)]
pub fn key_down(key: u8) -> Option<bool> {
    // SAFETY: la función solo recibe un código de tecla.
    Some(unsafe { win::GetAsyncKeyState(key as i32) < 0 })
}

#[cfg(not(windows))]
pub fn cursor() -> Option<(f32, f32)> {
    None
}

#[cfg(not(windows))]
pub fn key_down(_key: u8) -> Option<bool> {
    None
}

pub const VK_SHIFT: u8 = 0x10;
pub const VK_CONTROL: u8 = 0x11;
pub const VK_ALT: u8 = 0x12;
