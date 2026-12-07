//! Ventana de importación masiva: 1) descargar plantilla, 2) elegir o arrastrar el Excel, 3) revisar y confirmar.
use crate::import::{self, FilaImport};
use crate::store::Store;
use crate::{proceso, ui};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::tag::Tag;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::PathBuf;

pub struct Importar {
    store: Entity<Store>,
    archivo: Option<PathBuf>,
    filas: Vec<FilaImport>,
    aviso: Option<(bool, String)>, // (es_error, texto)
    importados: Option<Vec<String>>,
}

pub fn abrir(store: Entity<Store>, cx: &mut App) {
    ui::abrir_ventana("Importar clientes", 920., 700., cx, |_, _| Importar { store, archivo: None, filas: vec![], aviso: None, importados: None });
}

pub fn carpeta_inicial() -> PathBuf {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads")).filter(|d| d.exists()).unwrap_or_else(|| PathBuf::from("."))
}

impl Importar {
    fn descargar_plantilla(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_new_path(&carpeta_inicial(), Some("plantilla_clientes_fv3800.xlsx"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(ruta))) = rx.await else { return };
            let r = std::fs::write(&ruta, import::PLANTILLA);
            let _ = this.update(cx, |t, cx| {
                t.aviso = Some(match r {
                    Ok(()) => {
                        cx.open_with_system(&ruta);
                        (false, format!("Plantilla guardada en {}. Llénela, guárdela y vuelva aquí para cargarla.", ruta.display()))
                    }
                    Err(e) => (true, format!("No se pudo guardar la plantilla: {e}")),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn elegir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Cargar".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            if let Some(p) = paths.into_iter().next() {
                let _ = this.update(cx, |t, cx| t.cargar(p, cx));
            }
        })
        .detach();
    }

    fn cargar(&mut self, ruta: PathBuf, cx: &mut Context<Self>) {
        self.importados = None;
        self.filas.clear();
        let ext = ruta.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !["xlsx", "xlsm", "xls", "ods"].contains(&ext.as_str()) {
            self.aviso = Some((true, "Seleccione un archivo de Excel (.xlsx)".into()));
            cx.notify();
            return;
        }
        match import::leer_xlsx(&ruta) {
            Ok(filas) if filas.is_empty() => self.aviso = Some((true, "El archivo no tiene clientes: llene la hoja 'Clientes' de la plantilla".into())),
            Ok(filas) => {
                self.filas = filas;
                self.aviso = None;
            }
            Err(e) => self.aviso = Some((true, e)),
        }
        self.archivo = Some(ruta);
        cx.notify();
    }

    fn importar(&mut self, cx: &mut Context<Self>) {
        let validos: Vec<_> = self.filas.iter().filter(|f| f.error.is_none()).map(|f| f.cliente.clone()).collect();
        let (ok, errores) = self.store.update(cx, |s, cx| s.importar(&validos, cx));
        self.aviso = Some(if errores.is_empty() {
            (false, format!("Se importaron {ok} clientes."))
        } else {
            (true, format!("Se importaron {ok}; fallaron {}: {}", errores.len(), errores.join("; ")))
        });
        self.importados = Some(validos.into_iter().map(|c| c.ruc).collect());
        cx.notify();
    }
}

fn paso(n: &str, titulo: &str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().size_6().rounded_full().bg(cx.theme().primary).text_color(cx.theme().primary_foreground).flex().items_center().justify_center().text_xs().child(n.to_string()))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(titulo.to_string()))
}

impl Render for Importar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let validos = self.filas.iter().filter(|f| f.error.is_none()).count();
        let actualiza = self.filas.iter().filter(|f| f.error.is_none() && store.existe(&f.cliente.ruc)).count();
        let con_error = self.filas.len() - validos;
        // Errores primero: es lo que el usuario tiene que corregir.
        let mut orden: Vec<&FilaImport> = self.filas.iter().collect();
        orden.sort_by_key(|f| (f.error.is_none(), f.fila));
        let filas = orden.into_iter().map(|f| {
            let tag = match &f.error {
                Some(_) => Tag::danger().small().child("Error"),
                None if store.existe(&f.cliente.ruc) => Tag::info().small().child("Actualiza"),
                None => Tag::success().small().child("Nuevo"),
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().w(px(50.)).flex_none().text_color(cx.theme().muted_foreground).child(f.fila.to_string()))
                .child(div().w(px(110.)).flex_none().child(f.cliente.ruc.clone()))
                .child(div().w(px(260.)).flex_none().truncate().child(f.cliente.razon_social.clone()))
                .child(div().w(px(90.)).flex_none().child(f.cliente.usuario_sol.clone()))
                .child(div().w(px(90.)).flex_none().flex().child(tag))
                .child(div().flex_1().truncate().text_xs().text_color(ui::rojo()).child(f.error.clone().unwrap_or_default()))
        });
        // Los que ya figuran como presentados no se vuelven a consultar en masa.
        let hecho: Option<Vec<String>> = self.importados.as_ref().map(|r| r.iter().filter(|r| store.cliente(r).is_none_or(|c| c.estado != "PRESENTADO")).cloned().collect());

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("Importar clientes desde Excel"))
            .child(
                ui::tarjeta(cx)
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(paso("1", "Descargue la plantilla y llénela", cx))
                            .child(ui::nota("Columnas: ruc, razon_social, usuario_sol, clave_sol. Si el RUC ya existe, se actualizan sus datos.", cx)),
                    )
                    .child(Button::new("plantilla").icon(IconName::Download).label("Descargar plantilla").on_click(cx.listener(|t, _, _, cx| t.descargar_plantilla(cx)))),
            )
            .child(
                div()
                    .id("soltar")
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .p_5()
                    .rounded_lg()
                    .border_2()
                    .border_dashed()
                    .border_color(cx.theme().border)
                    .drag_over::<ExternalPaths>(|s, _, _, cx| s.border_color(cx.theme().primary).bg(cx.theme().list_hover))
                    .on_drop(cx.listener(|t, paths: &ExternalPaths, _, cx| {
                        if let Some(p) = paths.paths().first() {
                            t.cargar(p.clone(), cx);
                        }
                    }))
                    .child(paso("2", "Arrastre aquí su Excel o selecciónelo", cx))
                    .child(Button::new("elegir").icon(IconName::FileSpreadsheet).label("Elegir archivo…").on_click(cx.listener(|t, _, _, cx| t.elegir(cx))))
                    .when_some(self.archivo.as_ref(), |d, a| d.child(ui::nota(a.display().to_string(), cx))),
            )
            .when_some(self.aviso.clone(), |d, (es_error, t)| {
                d.child(div().p_2().rounded_md().bg(if es_error { rgb(0xfef2f2) } else { rgb(0xf0fdf4) }).text_color(if es_error { ui::rojo() } else { ui::verde() }).child(t))
            })
            .when(!self.filas.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(paso("3", "Revise antes de importar", cx))
                        .child(Tag::success().small().child(format!("{} nuevos", validos - actualiza)))
                        .child(Tag::info().small().child(format!("{actualiza} actualizan")))
                        .when(con_error > 0, |d| d.child(Tag::danger().small().child(format!("{con_error} con error (no se importan)")))),
                )
                .child(
                    div()
                        .id("vista")
                        .flex_1()
                        .min_h(px(0.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded_lg()
                        .px_3()
                        .child(
                            div()
                                .flex()
                                .gap_3()
                                .py_2()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_xs()
                                .child(div().w(px(50.)).child("Fila"))
                                .child(div().w(px(110.)).child("RUC"))
                                .child(div().w(px(260.)).child("Razón social"))
                                .child(div().w(px(90.)).child("Usuario"))
                                .child(div().w(px(90.)).child("Resultado"))
                                .child(div().flex_1().child("Detalle")),
                        )
                        .children(filas)
                        .overflow_y_scrollbar(),
                )
            })
            .when(self.filas.is_empty(), |d| d.child(div().flex_1()))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("cerrar").label(if hecho.is_some() { "Cerrar" } else { "Cancelar" }).on_click(|_, w, _| w.remove_window()))
                    .when_some(hecho.clone(), |d, rucs| {
                        d.child(Button::new("consultar").primary().icon(IconName::Play).label(format!("Consultar {} sin presentar", rucs.len())).disabled(rucs.is_empty()).on_click(cx.listener(
                            move |t, _, w, cx| {
                                match proceso::abrir(t.store.clone(), rucs.clone(), cx) {
                                    Ok(()) => w.remove_window(),
                                    Err(e) => {
                                        t.aviso = Some((true, e));
                                        cx.notify();
                                    }
                                }
                            },
                        )))
                    })
                    .when(hecho.is_none(), |d| {
                        d.child(Button::new("importar").primary().icon(IconName::Upload).label(format!("Importar {validos} clientes")).disabled(validos == 0).on_click(cx.listener(|t, _, _, cx| t.importar(cx))))
                    }),
            )
    }
}
