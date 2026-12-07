//! Ventana que muestra la constancia PDF del FV3800, rasterizada con hayro (Rust puro, sin DLL).
use gpui_kit::prelude::*;
use gpui_kit::*;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable};
use std::path::PathBuf;
use std::sync::Arc;

const ESCALA: f32 = 2.0; // nitidez en pantallas HiDPI; se muestra a tamaño de página (1 pt = 1 px)

pub struct Pagina {
    png: Arc<Image>,
    ancho: f32,
    alto: f32,
}

/// Rasteriza todas las páginas a PNG. Pesado: llamar en el background executor.
pub fn rasterizar(pdf: Vec<u8>) -> Result<Vec<Pagina>, String> {
    let pdf = Pdf::new(pdf).map_err(|e| format!("PDF inválido: {e:?}"))?;
    let cache = RenderCache::new();
    let ajustes = PixmapSettings { x_scale: ESCALA, y_scale: ESCALA, bg_color: WHITE };
    pdf.pages()
        .iter()
        .map(|p| {
            let px = render(p, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &ajustes);
            let (ancho, alto) = (px.width() as f32 / ESCALA, px.height() as f32 / ESCALA);
            let png = px.into_png().map_err(|e| e.to_string())?;
            Ok(Pagina { png: Arc::new(Image::from_bytes(ImageFormat::Png, png)), ancho, alto })
        })
        .collect()
}

pub struct Visor {
    paginas: Vec<Pagina>,
    /// PDF en disco que se muestra.
    ruta: PathBuf,
    /// Nombre sugerido al descargar / nombre del trabajo de impresión.
    nombre: String,
    aviso: Option<(bool, String)>, // (es_error, texto)
    imprimiendo: bool,
}

impl Visor {
    fn descargar(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_new_path(&crate::importar::carpeta_inicial(), Some(&self.nombre));
        let origen = self.ruta.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(destino))) = rx.await else { return };
            let r = std::fs::copy(&origen, &destino);
            let _ = this.update(cx, |t, cx| {
                t.aviso = Some(match r {
                    Ok(_) => (false, format!("Guardado en {}", destino.display())),
                    Err(e) => (true, format!("No se pudo guardar: {e}")),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn imprimir(&mut self, cx: &mut Context<Self>) {
        let (ruta, nombre) = (self.ruta.clone(), self.nombre.clone());
        self.imprimiendo = true;
        self.aviso = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { crate::imprimir::imprimir(std::fs::read(&ruta).map_err(|e| format!("No se pudo leer el PDF: {e}"))?, &nombre) })
                .await;
            let _ = this.update(cx, |t, cx| {
                t.imprimiendo = false;
                t.aviso = match r {
                    Ok(true) => Some((false, "Enviado a la impresora".into())),
                    Ok(false) => None,
                    Err(e) => Some((true, e)),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Visor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let barra = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().truncate().child(match &self.aviso {
                Some((true, t)) => div().text_color(crate::ui::rojo()).child(t.clone()),
                Some((false, t)) => div().text_color(crate::ui::verde()).child(t.clone()),
                None => crate::ui::nota(format!("{} página(s)", self.paginas.len()), cx),
            }))
            .child(Button::new("descargar").icon(IconName::Download).label("Descargar").on_click(cx.listener(|t, _, _, cx| t.descargar(cx))))
            .child(
                Button::new("imprimir")
                    .icon(IconName::Printer)
                    .label(if self.imprimiendo { "Imprimiendo…" } else { "Imprimir" })
                    .disabled(self.imprimiendo)
                    .on_click(cx.listener(|t, _, _, cx| t.imprimir(cx))),
            );
        let hojas = div()
            .id("pdf")
            .flex_1()
            .min_h(px(0.))
            .bg(rgb(0x525659))
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .p_4()
            .children(self.paginas.iter().map(|p| img(p.png.clone()).w(px(p.ancho)).h(px(p.alto)).flex_none().shadow_lg()))
            .overflow_y_scrollbar();
        div().size_full().flex().flex_col().child(barra).child(hojas)
    }
}

pub fn abrir(titulo: String, ruta: PathBuf, nombre: String, paginas: Vec<Pagina>, cx: &mut App) {
    let ancho = paginas.iter().map(|p| p.ancho).fold(600., f32::max) + 60.;
    crate::ui::abrir_ventana(&titulo, ancho, 900., cx, |_, _| Visor { paginas, ruta, nombre, aviso: None, imprimiendo: false });
}

#[cfg(test)]
mod tests {
    /// Con una constancia real: `CONSTANCIA_PDF=ruta.pdf cargo test -- --ignored rasteriza`
    #[test]
    #[ignore]
    fn rasteriza() {
        let pdf = std::fs::read(std::env::var("CONSTANCIA_PDF").unwrap()).unwrap();
        let p = super::rasterizar(pdf).unwrap();
        assert!(!p.is_empty() && p[0].ancho > 100. && p[0].alto > 100.);
        if let Ok(out) = std::env::var("PNG_OUT") {
            std::fs::write(out, &p[0].png.bytes).unwrap();
        }
    }
}
