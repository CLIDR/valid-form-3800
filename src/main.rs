#![windows_subsystem = "windows"]
mod actualizar;
mod crypto;
mod db;
mod import;
mod importar;
mod imprimir;
mod proceso;
mod registro;
mod reporte;
mod store;
mod sunat;
mod ui;
mod visor;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;
use store::Store;

#[derive(Clone, Copy, PartialEq)]
enum Filtro {
    Todos,
    Presentados,
    NoPresentados,
    ClaveIncorrecta,
    ConError,
    SinConsultar,
}

impl Filtro {
    fn acepta(self, c: &db::Cliente) -> bool {
        match self {
            Filtro::Todos => true,
            Filtro::Presentados => c.estado == "PRESENTADO",
            Filtro::NoPresentados => c.estado == "NO_PRESENTADO",
            Filtro::ClaveIncorrecta => c.acceso == "CLAVE_INVALIDA",
            Filtro::ConError => c.acceso == "ERROR",
            // Sin resultado y sin intento fallido: los fallos ya se cuentan en sus propias tarjetas.
            Filtro::SinConsultar => c.estado == "PENDIENTE" && !matches!(c.acceso.as_str(), "CLAVE_INVALIDA" | "ERROR"),
        }
    }

    fn nombre(self) -> &'static str {
        match self {
            Filtro::Todos => "Todos",
            Filtro::Presentados => "Presentados",
            Filtro::NoPresentados => "No presentados",
            Filtro::ClaveIncorrecta => "Clave incorrecta",
            Filtro::ConError => "Con error",
            Filtro::SinConsultar => "Sin consultar",
        }
    }
}

struct Principal {
    store: Entity<Store>,
    buscar: Entity<InputState>,
    filtro: Filtro,
    aviso: Option<String>,
    /// Versión publicada más nueva que esta, si la hay.
    nueva: Option<actualizar::Nueva>,
    actualizando: bool,
    _subs: Vec<Subscription>,
}

impl Principal {
    fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let buscar = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar por RUC o razón social"));
        let subs = vec![cx.observe(&store, |_, _, cx| cx.notify()), cx.observe(&buscar, |_, _, cx| cx.notify())];
        cx.spawn(async move |this, cx| {
            let nueva = cx.background_executor().spawn(async { actualizar::buscar() }).await;
            let _ = this.update(cx, |t, cx| {
                t.nueva = nueva;
                cx.notify();
            });
        })
        .detach();
        Self { store, buscar, filtro: Filtro::Todos, aviso: None, nueva: None, actualizando: false, _subs: subs }
    }

    fn actualizar(&mut self, nueva: actualizar::Nueva, cx: &mut Context<Self>) {
        self.actualizando = true;
        self.aviso = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { actualizar::instalar(&nueva) }).await;
            let _ = this.update(cx, |t, cx| match r {
                // El instalador necesita la app cerrada para reemplazar el .exe.
                Ok(()) => cx.quit(),
                Err(e) => {
                    t.actualizando = false;
                    t.aviso = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn visibles(&self, cx: &App) -> Vec<db::Cliente> {
        let q = self.buscar.read(cx).value().trim().to_lowercase();
        self.store
            .read(cx)
            .clientes
            .iter()
            .filter(|c| self.filtro.acepta(c) && (q.is_empty() || c.ruc.contains(&q) || c.razon_social.to_lowercase().contains(&q)))
            .cloned()
            .collect()
    }

    fn consultar(&mut self, rucs: Vec<String>, cx: &mut Context<Self>) {
        self.aviso = proceso::abrir(self.store.clone(), rucs, cx).err();
        cx.notify();
    }

    /// Exporta la lista visible (filtro + búsqueda) a Excel o PDF y la abre.
    fn exportar(&mut self, pdf: bool, cx: &mut Context<Self>) {
        let clientes = self.visibles(cx);
        let q = self.buscar.read(cx).value().trim().to_string();
        let filtro = if q.is_empty() { self.filtro.nombre().to_string() } else { format!("{} · búsqueda \"{q}\"", self.filtro.nombre()) };
        let nombre = format!("reporte_fv3800_{}.{}", chrono::Local::now().format("%Y%m%d_%H%M"), if pdf { "pdf" } else { "xlsx" });
        let rx = cx.prompt_for_new_path(&importar::carpeta_inicial(), Some(&nombre));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(ruta))) = rx.await else { return };
            let r = if pdf { Ok(reporte::pdf(&clientes, &filtro)) } else { reporte::excel(&clientes, &filtro) }
                .and_then(|b| std::fs::write(&ruta, b).map_err(|e| format!("No se pudo guardar el reporte (¿está abierto en otro programa?): {e}")));
            let _ = this.update(cx, |t, cx| {
                match r {
                    Ok(()) => {
                        t.aviso = None;
                        cx.open_with_system(&ruta);
                    }
                    Err(e) => t.aviso = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn eliminar(&mut self, ruc: String, window: &mut Window, cx: &mut Context<Self>) {
        let razon = self.store.read(cx).cliente(&ruc).map(|c| c.razon_social.clone()).unwrap_or_default();
        let resp = window.prompt(
            PromptLevel::Warning,
            &format!("¿Eliminar a {razon} ({ruc})?"),
            Some("Se borran sus credenciales SOL y la constancia guardada en este equipo."),
            &["Eliminar", "Cancelar"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if resp.await.ok() != Some(0) {
                return;
            }
            let _ = this.update(cx, |t, cx| {
                t.aviso = t.store.update(cx, |s, cx| s.eliminar(&ruc, cx)).err();
                cx.notify();
            });
        })
        .detach();
    }

    fn ver_pdf(&mut self, ruc: String, cx: &mut Context<Self>) {
        let c = self.store.read(cx).cliente(&ruc).cloned().unwrap_or_default();
        let titulo = format!("Constancia FV3800 · {} {} · orden {}", c.ruc, c.razon_social, c.nro_orden);
        let ruta = store::ruta_pdf(&ruc);
        let nombre = format!("constancia_fv3800_{ruc}.pdf");
        cx.spawn(async move |this, cx| {
            let r = ruta.clone();
            let paginas = cx
                .background_executor()
                .spawn(async move { visor::rasterizar(std::fs::read(&r).map_err(|e| format!("No se pudo leer la constancia: {e}"))?) })
                .await;
            let _ = this.update(cx, |t, cx| match paginas {
                Ok(p) => visor::abrir(titulo, ruta, nombre, p, cx),
                Err(e) => {
                    t.aviso = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// Anchos de columna de la tabla principal (None = ocupa el resto).
const COLS: [(&str, Option<f32>); 8] = [
    ("RUC", Some(110.)),
    ("Razón social", None),
    ("Usuario SOL", Some(100.)),
    ("Acceso SOL", Some(130.)),
    ("FV3800", Some(120.)),
    ("Presentación", Some(150.)),
    ("Última consulta", Some(120.)),
    ("", Some(150.)),
];

fn celda(i: usize) -> Div {
    match COLS[i].1 {
        Some(w) => div().w(px(w)).flex_none(),
        None => div().flex_1().min_w(px(180.)),
    }
}

impl Render for Principal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let total = s.clientes.len();
        let procesando = s.procesando;
        let cuenta = |f: Filtro| s.clientes.iter().filter(|c| f.acepta(c)).count();
        let tarjetas = [
            (Filtro::Todos, "Clientes", cuenta(Filtro::Todos), cx.theme().foreground),
            (Filtro::Presentados, "Presentados", cuenta(Filtro::Presentados), ui::verde()),
            (Filtro::NoPresentados, "No presentados", cuenta(Filtro::NoPresentados), rgb(0xc2410c).into()),
            (Filtro::ClaveIncorrecta, "Clave incorrecta", cuenta(Filtro::ClaveIncorrecta), ui::rojo()),
            (Filtro::ConError, "Con error", cuenta(Filtro::ConError), rgb(0xa16207).into()),
            (Filtro::SinConsultar, "Sin consultar", cuenta(Filtro::SinConsultar), cx.theme().muted_foreground),
        ];
        let con_pdf = s.con_pdf.clone();
        let visibles = self.visibles(cx);
        // Lo ya presentado queda guardado (fecha, orden y constancia): la consulta masiva no vuelve a SUNAT por ellos.
        // Tampoco los de clave incorrecta: fallarían otra vez y suman intentos que pueden bloquear el usuario SOL.
        // Al cambiarles la clave (✎) vuelven a entrar.
        let pendientes: Vec<String> = visibles.iter().filter(|c| c.estado != "PRESENTADO" && c.acceso != "CLAVE_INVALIDA").map(|c| c.ruc.clone()).collect();
        let en_cache = visibles.iter().filter(|c| c.estado == "PRESENTADO").count();
        let con_clave_mala = visibles.iter().filter(|c| c.estado != "PRESENTADO" && c.acceso == "CLAVE_INVALIDA").count();

        let tarjetas = tarjetas.into_iter().map(|(f, nombre, n, color)| {
            let activa = self.filtro == f;
            div()
                .id(SharedString::from(format!("f-{nombre}")))
                .flex_1()
                .p_3()
                .rounded_lg()
                .border_1()
                .border_color(if activa { cx.theme().primary } else { cx.theme().border })
                .when(activa, |d| d.bg(cx.theme().list_hover))
                .cursor_pointer()
                .hover(|d| d.bg(cx.theme().list_hover))
                .on_click(cx.listener(move |t, _, _, cx| {
                    t.filtro = if t.filtro == f { Filtro::Todos } else { f };
                    cx.notify();
                }))
                .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(color).child(n.to_string()))
                .child(ui::nota(nombre, cx))
        });

        let encabezado = div()
            .flex()
            .gap_3()
            .px_3()
            .py_2()
            .bg(cx.theme().table_head)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .children(COLS.iter().enumerate().map(|(i, (n, _))| celda(i).child(n.to_string())));

        let filas = visibles.iter().enumerate().map(|(i, c)| {
            let ruc = c.ruc.clone();
            let id = |p: &str| SharedString::from(format!("{p}-{ruc}"));
            let (r1, r2, r3, r4) = (ruc.clone(), ruc.clone(), ruc.clone(), ruc.clone());
            let tip_consultar = if c.estado == "PRESENTADO" { "Volver a consultar en SUNAT" } else { "Consultar este cliente" };
            let acciones = div()
                .flex()
                .gap_1()
                .justify_end()
                .when(con_pdf.contains(&ruc), |d| {
                    d.child(Button::new(id("pdf")).ghost().small().icon(IconName::FileText).tooltip("Ver constancia PDF").on_click(cx.listener(move |t, _, _, cx| t.ver_pdf(r1.clone(), cx))))
                })
                .child(Button::new(id("con")).ghost().small().icon(IconName::Play).tooltip(tip_consultar).disabled(procesando).on_click(cx.listener(move |t, _, _, cx| t.consultar(vec![r2.clone()], cx))))
                .child(Button::new(id("edi")).ghost().small().icon(IconName::Pencil).tooltip("Editar / cambiar clave").on_click(cx.listener(move |t, _, _, cx| registro::abrir(t.store.clone(), Some(r3.clone()), cx))))
                .child(Button::new(id("eli")).ghost().small().icon(IconName::Trash).tooltip("Eliminar").on_click(cx.listener(move |t, _, w, cx| t.eliminar(r4.clone(), w, cx))));
            let presentacion = if c.estado == "PRESENTADO" { format!("{} · N° {}", c.fecha_pres, c.nro_orden) } else { String::new() };
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .when(i % 2 == 1, |d| d.bg(cx.theme().table_even))
                .child(celda(0).font_family("monospace").child(c.ruc.clone()))
                .child(
                    celda(1)
                        .overflow_hidden()
                        .child(div().truncate().child(c.razon_social.clone()))
                        .when(!c.error.is_empty(), |d| d.child(div().text_xs().text_color(if c.acceso == "CLAVE_INVALIDA" { ui::rojo() } else { rgb(0xa16207).into() }).child(c.error.clone()))),
                )
                .child(celda(2).child(c.usuario_sol.clone()))
                .child(celda(3).flex().child(ui::tag_acceso(&c.acceso)))
                .child(celda(4).flex().child(ui::tag_estado(&c.estado)))
                .child(celda(5).text_xs().child(presentacion))
                .child(celda(6).text_xs().text_color(cx.theme().muted_foreground).child(c.consultado_en.clone()))
                .child(celda(7).child(acciones))
        });

        let vacio = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(div().text_lg().child(if total == 0 { "Aún no hay clientes" } else { "Ningún cliente coincide con el filtro" }))
            .child(ui::nota(if total == 0 { "Agréguelos uno por uno o impórtelos desde la plantilla de Excel." } else { "Cambie la búsqueda o haga clic en otra tarjeta." }, cx));

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .child(div().text_xl().font_weight(FontWeight::BOLD).child("Beneficiario Final · FV3800"))
                            .child(ui::nota("Verifica en SUNAT si cada cliente presentó la declaración, con su constancia.", cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .when_some(self.nueva.clone(), |d, n| {
                                d.child(
                                    Button::new("actualizar")
                                        .primary()
                                        .icon(IconName::Download)
                                        .label(if self.actualizando { "Descargando…".to_string() } else { format!("Actualizar a {}", n.version) })
                                        .disabled(self.actualizando || procesando) // no cortar una consulta en curso
                                        .on_click(cx.listener(move |t, _, _, cx| t.actualizar(n.clone(), cx))),
                                )
                            })
                            .child(Button::new("nuevo").icon(IconName::Plus).label("Nuevo cliente").on_click(cx.listener(|t, _, _, cx| registro::abrir(t.store.clone(), None, cx))))
                            .child(Button::new("importar").icon(IconName::Upload).label("Importar Excel").on_click(cx.listener(|t, _, _, cx| importar::abrir(t.store.clone(), cx)))),
                    ),
            )
            .child(div().flex().gap_3().children(tarjetas))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(360.)).child(Input::new(&self.buscar).prefix(IconName::Search).cleanable(true)))
                    .child(div().flex_1().child(match &self.aviso {
                        Some(a) => div().text_color(ui::rojo()).child(a.clone()),
                        None if procesando => ui::nota("Consulta en curso en otra ventana…", cx),
                        None if en_cache + con_clave_mala > 0 => {
                            let mut partes = vec![];
                            if en_cache > 0 {
                                partes.push(format!("{en_cache} presentados ya guardados"));
                            }
                            if con_clave_mala > 0 {
                                partes.push(format!("{con_clave_mala} con clave incorrecta (corríjala con ✎)"));
                            }
                            ui::nota(format!("No se consultan: {}. Use ▶ en la fila para forzar uno.", partes.join(" y ")), cx)
                        }
                        None => div(),
                    }))
                    .child(Button::new("xlsx").icon(IconName::FileSpreadsheet).label("Excel").tooltip("Exportar la lista visible a Excel").disabled(visibles.is_empty()).on_click(cx.listener(|t, _, _, cx| t.exportar(false, cx))))
                    .child(Button::new("pdf").icon(IconName::FileText).label("PDF").tooltip("Exportar la lista visible a PDF").disabled(visibles.is_empty()).on_click(cx.listener(|t, _, _, cx| t.exportar(true, cx))))
                    .child(
                        Button::new("consultar")
                            .primary()
                            .icon(IconName::Play)
                            .label(format!("Consultar pendientes ({})", pendientes.len()))
                            .disabled(procesando || pendientes.is_empty())
                            .on_click(cx.listener(move |t, _, _, cx| t.consultar(pendientes.clone(), cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .overflow_hidden()
                    .child(encabezado)
                    .child(if visibles.is_empty() { vacio.into_any_element() } else { div().id("filas").flex_1().min_h(px(0.)).children(filas).overflow_y_scrollbar().into_any_element() }),
            )
    }
}

fn main() {
    // Catálogo completo de íconos Lucide embebido en el ejecutable.
    application().with_assets(gpui_kit::assets::AllAssets).run(|cx| {
        gpui_kit::init(cx);
        // Barras de desplazamiento siempre visibles: la tabla puede tener cientos de clientes.
        gpui_kit::component::Theme::global_mut(cx).scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
        let store = match Store::abrir() {
            Ok(s) => cx.new(|_| s),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        };
        ui::abrir_ventana("valid-form-3800 · Beneficiario Final", 1360., 820., cx, |window, cx| Principal::new(store, window, cx));
        // Cerrar la última ventana cierra la aplicación.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
