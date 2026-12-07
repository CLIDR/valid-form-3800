//! Impresión con el diálogo de Windows: cada página se rasteriza con hayro y se envía a la impresora por GDI.
//! No depende del programa de PDF instalado (algunos, como Nitro, no registran la acción "Imprimir").
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Controls::Dialogs::{PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PRINTDLGW, PrintDlgW};

/// Abre el diálogo de impresión y, si se acepta, imprime todas las páginas.
/// Bloquea mientras el diálogo está abierto: llamar fuera del hilo de la interfaz.
/// Devuelve Ok(false) si el usuario canceló.
pub fn imprimir(pdf: Vec<u8>, nombre: &str) -> Result<bool, String> {
    // Hilo propio: el executor de gpui usa el threadpool de Windows, y PrintDlgW deja cambiado el idioma
    // del hilo; al volver al pool, ntdll aborta el proceso (0xC000071F STATUS_CALLBACK_RETURNED_LANG).
    let nombre = nombre.to_owned();
    std::thread::spawn(move || dialogo(pdf, &nombre)).join().map_err(|_| "Falló la impresión".to_string())?
}

fn dialogo(pdf: Vec<u8>, nombre: &str) -> Result<bool, String> {
    let doc = Pdf::new(pdf).map_err(|e| format!("PDF inválido: {e:?}"))?;
    let mut pd: PRINTDLGW = unsafe { std::mem::zeroed() };
    pd.lStructSize = size_of::<PRINTDLGW>() as u32;
    pd.Flags = PD_RETURNDC | PD_NOSELECTION | PD_NOPAGENUMS;
    pd.nCopies = 1;
    if unsafe { PrintDlgW(&mut pd) } == 0 || pd.hDC.is_null() {
        return Ok(false);
    }
    let r = enviar(pd.hDC, &doc, nombre);
    unsafe {
        DeleteDC(pd.hDC);
        if !pd.hDevMode.is_null() {
            GlobalFree(pd.hDevMode);
        }
        if !pd.hDevNames.is_null() {
            GlobalFree(pd.hDevNames);
        }
    }
    r.map(|_| true)
}

fn enviar(hdc: HDC, doc: &Pdf, nombre: &str) -> Result<(), String> {
    unsafe {
        let (area_w, area_h) = (GetDeviceCaps(hdc, HORZRES as i32), GetDeviceCaps(hdc, VERTRES as i32));
        // Hasta 300 ppp: suficiente para texto nítido sin generar imágenes enormes.
        let escala = GetDeviceCaps(hdc, LOGPIXELSX as i32).clamp(72, 300) as f32 / 72.;
        let titulo: Vec<u16> = nombre.encode_utf16().chain([0]).collect();
        let di = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: titulo.as_ptr(), ..Default::default() };
        if StartDocW(hdc, &di) <= 0 {
            return Err("No se pudo iniciar la impresión".into());
        }
        let cache = RenderCache::new();
        let ajustes = PixmapSettings { x_scale: escala, y_scale: escala, bg_color: WHITE };
        for p in doc.pages().iter() {
            let px = render(p, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &ajustes);
            let (w, h) = (px.width() as i32, px.height() as i32);
            // Fondo blanco opaco: RGBA premultiplicado = RGBA; GDI espera BGRA.
            let mut bgra = px.data_as_u8_slice().to_vec();
            bgra.chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
            // Ajustar al área imprimible conservando proporción, centrado en horizontal.
            let s = (area_w as f32 / w as f32).min(area_h as f32 / h as f32);
            let (dw, dh) = ((w as f32 * s) as i32, (h as f32 * s) as i32);
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // filas de arriba hacia abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let ok = StartPage(hdc) > 0 && {
                SetStretchBltMode(hdc, HALFTONE);
                StretchDIBits(hdc, (area_w - dw) / 2, 0, dw, dh, 0, 0, w, h, bgra.as_ptr().cast(), &bmi, DIB_RGB_COLORS, SRCCOPY) != 0
            } && EndPage(hdc) > 0;
            if !ok {
                AbortDoc(hdc);
                return Err("La impresora rechazó la página".into());
            }
        }
        EndDoc(hdc);
    }
    Ok(())
}
