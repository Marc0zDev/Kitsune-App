//! Ícones do Kitsune: RGBA cru, com alfa não pré-multiplicado, para não precisar de decodificador.

pub const FACE_SIZE: u32 = 128;
/// Rosto da raposa, usado na janela.
pub const FACE: &[u8; (FACE_SIZE * FACE_SIZE * 4) as usize] =
    include_bytes!("../assets/rosto-128.rgba");

pub const TRAY_SIZE: u32 = 32;
/// Raposa deitada, usada na bandeja.
pub const TRAY: &[u8; (TRAY_SIZE * TRAY_SIZE * 4) as usize] =
    include_bytes!("../assets/deitada-32.rgba");
