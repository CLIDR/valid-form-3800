//! Ventana de procesamiento: consulta el FV3800 de una lista de RUC, uno por uno, con progreso y registro.
//! Cerrar la ventana detiene el lote; lo ya consultado queda guardado.
use crate::store::Store;
use crate::sunat::{self, Fallo, Resultado3800};
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Disableable};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Pausa entre RUC para que SUNAT no bloquee por frecuencia.
const PAUSA: Duration = Duration::from_secs(2);

struct Linea {
    ruc: String,
    razon: String,
    res: Result<Resultado3800, Fallo>,
}

pub struct Proceso {
    store: Entity<Store>,
    total: usize,
    lineas: Vec<Linea>,
    actual: Option<String>,
    detener: Arc<AtomicBool>,
    terminado: bool,
    _tarea: Task<()>,
}

/// Abre la ventana de consulta para `rucs`. No abre otra si ya hay una en curso.
pub fn abrir(store: Entity<Store>, rucs: Vec<String>, cx: &mut App) -> Result<(), String> {
    if rucs.is_empty() {
        return Err("No hay clientes para consultar".into());
    }
    if store.read(cx).procesando {
        return Err("Ya hay una consulta en curso: espere a que termine o deténgala".into());
    }
    store.update(cx, |s, cx| {
        s.procesando = true;
        cx.notify();
    });
    ui::abrir_ventana("Consulta FV3800", 760., 620., cx, |_, cx| Proceso::new(store, rucs, cx));
    Ok(())
}

impl Proceso {
    fn new(store: Entity<Store>, rucs: Vec<String>, cx: &mut Context<Self>) -> Self {
        let detener = Arc::new(AtomicBool::new(false));
        // Al cerrar la ventana: detener y liberar el candado de "consulta en curso".
        let d = detener.clone();
        cx.on_release(move |t: &mut Self, cx| {
            d.store(true, Ordering::Relaxed);
            t.store.update(cx, |s, cx| {
                s.procesando = false;
                cx.notify();
            });
        })
        .detach();

        let total = rucs.len();
        let d = detener.clone();
        let tarea = cx.spawn(async move |this, cx| {
            for (i, ruc) in rucs.into_iter().enumerate() {
                if d.load(Ordering::Relaxed) {
                    break;
                }
                if i > 0 {
                    cx.background_executor().timer(PAUSA).await;
                }
                let Ok((razon, cred)) = this.update(cx, |t, cx| {
                    let s = t.store.read(cx);
                    let razon = s.cliente(&ruc).map(|c| c.razon_social.clone()).unwrap_or_default();
                    let cred = s.credenciales(&ruc);
                    t.actual = Some(format!("{ruc} · {razon}"));
                    cx.notify();
                    (razon, cred)
                }) else {
                    break; // ventana cerrada
                };
                let res = match cred {
                    Ok((usuario, clave)) => {
                        let r = ruc.clone();
                        cx.background_executor().spawn(async move { sunat::consultar(&r, &usuario, &clave) }).await
                    }
                    Err(e) => Err(Fallo::Otro(e)),
                };
                let _ = this.update(cx, |t, cx| {
                    let guardado = t.store.update(cx, |s, cx| s.registrar(&ruc, &res, cx));
                    let res = match guardado {
                        Err(e) => Err(Fallo::Otro(e)),
                        Ok(()) => res,
                    };
                    t.lineas.push(Linea { ruc, razon, res });
                    cx.notify();
                });
            }
            let _ = this.update(cx, |t, cx| {
                t.terminado = true;
                t.actual = None;
                t.store.update(cx, |s, cx| {
                    s.procesando = false;
                    cx.notify();
                });
                cx.notify();
            });
        });
        Self { store, total, lineas: vec![], actual: None, detener, terminado: false, _tarea: tarea }
    }

    fn contar(&self, f: impl Fn(&Result<Resultado3800, Fallo>) -> bool) -> usize {
        self.lineas.iter().filter(|l| f(&l.res)).count()
    }
}

fn contador(valor: usize, etiqueta: &str, color: Hsla, cx: &App) -> Div {
    div()
        .flex_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(color).child(valor.to_string()))
        .child(ui::nota(etiqueta.to_string(), cx))
}

impl Render for Proceso {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hechos = self.lineas.len();
        let pct = if self.total == 0 { 100. } else { hechos as f32 * 100. / self.total as f32 };
        let detenido = self.detener.load(Ordering::Relaxed);
        let titulo = match (self.terminado, detenido) {
            (true, true) => "Consulta detenida".to_string(),
            (true, false) => "Consulta terminada".to_string(),
            _ if detenido => "Deteniendo…".to_string(),
            _ => "Consultando FV3800 en SUNAT…".to_string(),
        };
        let presentados = self.contar(|r| matches!(r, Ok(x) if x.presentado));
        let no_presentados = self.contar(|r| matches!(r, Ok(x) if !x.presentado));
        let clave = self.contar(|r| matches!(r, Err(Fallo::Acceso(_))));
        let errores = self.contar(|r| matches!(r, Err(Fallo::Otro(_))));

        let lineas = self.lineas.iter().rev().map(|l| {
            let (tag, detalle) = match &l.res {
                Ok(x) if x.presentado => (ui::tag_estado("PRESENTADO"), format!("Orden {} · {}", x.nro_orden, x.fecha)),
                Ok(_) => (ui::tag_estado("NO_PRESENTADO"), "Sin declaraciones FV3800".into()),
                Err(Fallo::Acceso(m)) => (ui::tag_acceso("CLAVE_INVALIDA"), m.clone()),
                Err(Fallo::Otro(m)) => (ui::tag_acceso("ERROR"), m.clone()),
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().w(px(100.)).flex_none().font_family("monospace").child(l.ruc.clone()))
                .child(div().w(px(220.)).flex_none().truncate().child(l.razon.clone()))
                .child(div().w(px(120.)).flex_none().flex().child(tag))
                .child(div().flex_1().truncate().text_xs().text_color(cx.theme().muted_foreground).child(detalle))
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_end()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(titulo))
                    .child(div().text_color(cx.theme().muted_foreground).child(format!("{hechos} de {}", self.total))),
            )
            .child(Progress::new("avance").value(pct))
            .child(match &self.actual {
                Some(a) => ui::nota(format!("Ahora: {a}"), cx),
                None => ui::nota(" ", cx),
            })
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(contador(presentados, "Presentados", ui::verde(), cx))
                    .child(contador(no_presentados, "No presentados", rgb(0xc2410c).into(), cx))
                    .child(contador(clave, "Clave incorrecta", ui::rojo(), cx))
                    .child(contador(errores, "Otros errores", cx.theme().muted_foreground, cx)),
            )
            .child(
                div()
                    .id("registro")
                    .flex_1()
                    .min_h(px(0.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .px_3()
                    .when(self.lineas.is_empty(), |d| d.child(div().py_4().child(ui::nota("Los resultados aparecerán aquí a medida que se consulta cada RUC.", cx))))
                    .children(lineas)
                    .overflow_y_scrollbar(),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(ui::nota("Se espera 2 s entre clientes para no saturar SUNAT. Cada resultado se guarda al llegar.", cx))
                    .child(if self.terminado {
                        Button::new("cerrar").primary().label("Cerrar").on_click(|_, w, _| w.remove_window()).into_any_element()
                    } else {
                        Button::new("detener")
                            .danger()
                            .icon(IconName::Square)
                            .label("Detener")
                            .disabled(detenido)
                            .on_click(cx.listener(|t, _, _, cx| {
                                t.detener.store(true, Ordering::Relaxed);
                                cx.notify();
                            }))
                            .into_any_element()
                    }),
            )
    }
}
