//! Piezas visuales compartidas por las ventanas.
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Abre una ventana centrada con título.
pub fn abrir_ventana<V: Render + 'static>(
    titulo: &str,
    ancho: f32,
    alto: f32,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) {
    let bounds = Bounds::centered(None, size(px(ancho), px(alto)), cx);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some(titulo.to_string().into()), ..Default::default() }),
        ..Default::default()
    };
    if let Err(e) = gpui_kit::open_window(opts, cx, |window, cx| cx.new(|cx| build(window, cx))) {
        eprintln!("no se pudo abrir la ventana '{titulo}': {e}");
    }
}

pub fn tag_estado(estado: &str) -> Tag {
    match estado {
        "PRESENTADO" => Tag::success().small().child("Presentado"),
        "NO_PRESENTADO" => Tag::warning().small().child("No presentado"),
        _ => Tag::secondary().small().child("Sin consultar"),
    }
}

pub fn tag_acceso(acceso: &str) -> Tag {
    match acceso {
        "OK" => Tag::success().small().outline().child("Acceso OK"),
        "CLAVE_INVALIDA" => Tag::danger().small().child("Clave incorrecta"),
        "ERROR" => Tag::warning().small().outline().child("Error"),
        _ => Tag::secondary().small().outline().child("Sin probar"),
    }
}

/// Texto pequeño atenuado (subtítulos, ayudas).
pub fn nota(texto: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xs().text_color(cx.theme().muted_foreground).child(texto.into())
}

/// Recuadro con borde para agrupar secciones.
pub fn tarjeta(cx: &App) -> Div {
    div().p_4().rounded_lg().border_1().border_color(cx.theme().border).bg(cx.theme().background)
}

pub fn rojo() -> Hsla {
    rgb(0xb91c1c).into()
}

pub fn verde() -> Hsla {
    rgb(0x15803d).into()
}
