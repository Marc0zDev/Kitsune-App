//! Troca a imagem da tela de bloqueio; de um vídeo, usa um quadro parado.

use core_win32::{
    config::{beside_exe, is_image},
    thumbnail,
};
use skin_render::picture::{imaging_factory, load};
use std::{error::Error, path::Path};
use windows::{
    Storage::StorageFile,
    System::UserProfile::LockScreen,
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::Imaging::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    },
    core::{HSTRING, Interface},
};

type Outcome = Result<(), Box<dyn Error + Send + Sync>>;

pub fn set(source: &Path) -> Outcome {
    in_thread(source, |source| {
        let png = beside_exe("lock-screen.png")?;
        save_png(source, &png)?;
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(png.as_path()))?.join()?;
        LockScreen::SetImageFileAsync(&file)?.join()?;
        Ok(())
    })
}

/// Thread própria: esperar o WinRT na thread da janela pode travar.
fn in_thread(source: &Path, work: impl FnOnce(&Path) -> Outcome + Send) -> Outcome {
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| work(source));
        thread
            .join()
            .unwrap_or_else(|_| Err("falha interna".into()))
    })
}

/// PNG porque a tela de bloqueio não abre todos os formatos que o Kitsune aceita.
fn save_png(source: &Path, target: &Path) -> Outcome {
    // Antes do COM daqui: a miniatura inicializa o dela, de outro tipo.
    let still = if is_image(source) {
        None
    } else {
        Some(thumbnail::load(source, 3840, 2160)?)
    };
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let imaging = imaging_factory()?;
        let picture: IWICBitmapSource = match still {
            None => load(&imaging, source)?,
            Some(still) => imaging
                .CreateBitmapFromMemory(
                    still.width as u32,
                    still.height as u32,
                    &GUID_WICPixelFormat32bppRGBA,
                    still.width as u32 * 4,
                    &still.rgba,
                )?
                .cast()?,
        };
        let stream = imaging.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(target), GENERIC_WRITE.0)?;
        let encoder = imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or("o Windows não criou a imagem")?;
        frame.Initialize(None)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Não chama `set`, que trocaria a tela de bloqueio de quem roda os testes.
    #[test]
    fn converts_an_image_to_png() {
        let folder = std::env::temp_dir();
        let source = folder.join("kitsune-lock-test.bmp");
        let target = folder.join("kitsune-lock-test.png");
        // BMP de 2x1, 24 bits: um pixel vermelho e um azul.
        let mut bmp = b"BM".to_vec();
        for value in [62u32, 0, 54, 40, 2, 1, 1 | 24 << 16, 0, 8, 0, 0, 0, 0] {
            bmp.extend(value.to_le_bytes());
        }
        bmp.extend([0, 0, 255, 255, 0, 0, 0, 0]);
        std::fs::write(&source, bmp).unwrap();

        in_thread(&source, |source| {
            save_png(source, &target)?;
            let picture = load(&imaging_factory()?, &target)?;
            let mut pixels = [0u8; 8];
            unsafe { picture.CopyPixels(std::ptr::null(), 8, &mut pixels)? };
            assert_eq!(pixels, [0, 0, 255, 255, 255, 0, 0, 255]);
            Ok(())
        })
        .unwrap();
        let _ = std::fs::remove_file(source);
        let _ = std::fs::remove_file(target);
    }
}
