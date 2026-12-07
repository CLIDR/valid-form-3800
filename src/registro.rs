//! Ventana de alta / edición de un cliente, con "Probar acceso" para verificar la clave SOL antes de guardar.
use crate::import::{self, NuevoCliente};
use crate::store::Store;
use crate::{sunat, ui};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Disableable};
use gpui_kit::prelude::*;
use gpui_kit::*;

enum Prueba {
    Nada,
    Probando,
    Ok,
    Fallo(String),
}

pub struct Registro {
    store: Entity<Store>,
    /// RUC que se edita; None = cliente nuevo.
    editando: Option<String>,
    ruc: Entity<InputState>,
    razon: Entity<InputState>,
    usuario: Entity<InputState>,
    clave: Entity<InputState>,
    error: Option<String>,
    prueba: Prueba,
}

pub fn abrir(store: Entity<Store>, editando: Option<String>, cx: &mut App) {
    let titulo = if editando.is_some() { "Editar cliente" } else { "Nuevo cliente" };
    ui::abrir_ventana(titulo, 560., 560., cx, |window, cx| Registro::new(store, editando, window, cx));
}

impl Registro {
    fn new(store: Entity<Store>, editando: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let c = editando.as_deref().and_then(|r| store.read(cx).cliente(r).cloned()).unwrap_or_default();
        let campo = |valor: String, ph: &str, window: &mut Window, cx: &mut Context<Self>| {
            let ph = ph.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(valor))
        };
        let ph_clave = if editando.is_some() { "Vacío = conservar la clave guardada" } else { "Clave SOL" };
        Self {
            ruc: campo(c.ruc, "11 dígitos", window, cx),
            razon: campo(c.razon_social, "Razón social", window, cx),
            usuario: campo(c.usuario_sol, "8 caracteres", window, cx),
            clave: cx.new(|cx| InputState::new(window, cx).placeholder(ph_clave).masked(true)),
            store,
            editando,
            error: None,
            prueba: Prueba::Nada,
        }
    }

    fn leer(&self, cx: &App) -> NuevoCliente {
        let val = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        NuevoCliente {
            ruc: self.editando.clone().unwrap_or_else(|| val(&self.ruc)),
            razon_social: val(&self.razon),
            usuario_sol: val(&self.usuario),
            clave_sol: self.clave.read(cx).value().to_string(),
        }
    }

    fn guardar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.leer(cx);
        if self.editando.is_none() && self.store.read(cx).existe(&c.ruc) {
            self.error = Some(format!("El RUC {} ya está registrado: edítelo desde la lista", c.ruc));
            cx.notify();
            return;
        }
        match self.store.update(cx, |s, cx| s.guardar(&c, cx)) {
            Ok(()) => window.remove_window(),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }

    /// Inicia sesión en SOL con los datos del formulario (o la clave guardada si se deja vacía al editar).
    fn probar(&mut self, cx: &mut Context<Self>) {
        let mut c = self.leer(cx);
        if c.clave_sol.is_empty() {
            match self.store.read(cx).credenciales(&c.ruc) {
                Ok((_, clave)) => c.clave_sol = clave,
                Err(_) => {}
            }
        }
        if let Err(e) = import::validar(&c, true) {
            self.prueba = Prueba::Fallo(e);
            cx.notify();
            return;
        }
        self.prueba = Prueba::Probando;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { sunat::Sesion::login(&c.ruc, &c.usuario_sol, &c.clave_sol).map(|_| ()) }).await;
            let _ = this.update(cx, |t, cx| {
                t.prueba = match r {
                    Ok(()) => Prueba::Ok,
                    Err(e) => Prueba::Fallo(e.to_string()),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

fn campo(etiqueta: &str, input: impl IntoElement) -> Div {
    div().flex().flex_col().gap_1().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(etiqueta.to_string())).child(input)
}

impl Render for Registro {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editando = self.editando.is_some();
        let probando = matches!(self.prueba, Prueba::Probando);
        let resultado = match &self.prueba {
            Prueba::Nada => div(),
            Prueba::Probando => ui::nota("Conectando con SUNAT…", cx),
            Prueba::Ok => div().text_sm().text_color(ui::verde()).child("✔ Acceso correcto: la clave SOL es válida"),
            Prueba::Fallo(e) => div().text_sm().text_color(ui::rojo()).child(format!("✖ {e}")),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(if editando { "Editar cliente" } else { "Nuevo cliente" }))
                    .child(ui::nota("Las credenciales se guardan cifradas solo en este equipo.", cx)),
            )
            .child(campo("RUC", Input::new(&self.ruc).disabled(editando)))
            .child(campo("Razón social", Input::new(&self.razon)))
            .child(div().flex().gap_3().child(div().flex_1().child(campo("Usuario SOL", Input::new(&self.usuario)))).child(div().flex_1().child(campo("Clave SOL", Input::new(&self.clave).mask_toggle()))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Button::new("probar").icon(IconName::KeyRound).label("Probar acceso").disabled(probando).on_click(cx.listener(|t, _, _, cx| t.probar(cx))))
                    .child(resultado),
            )
            .when_some(self.error.clone(), |d, e| d.child(div().p_2().rounded_md().bg(rgb(0xfef2f2)).text_color(ui::rojo()).text_sm().child(e)))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("cancelar").label("Cancelar").on_click(|_, window, _| window.remove_window()))
                    .child(Button::new("guardar").primary().label("Guardar").on_click(cx.listener(|t, _, w, cx| t.guardar(w, cx)))),
            )
    }
}
