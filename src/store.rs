//! Estado compartido entre ventanas (Entity de GPUI): clientes, clave de cifrado y resultados.
//! Cada ventana lo observa y se repinta cuando cambia.
use crate::import::{self, NuevoCliente};
use crate::sunat::{Fallo, Resultado3800};
use crate::{crypto, db};
use gpui_kit::Context;
use std::collections::HashSet;
use std::path::PathBuf;

pub struct Store {
    db: db::Db,
    cif: crypto::Cifrador,
    pub clientes: Vec<db::Cliente>,
    /// RUC con constancia PDF guardada en disco.
    pub con_pdf: HashSet<String>,
    /// Hay una ventana de consulta trabajando (solo una a la vez).
    pub procesando: bool,
}

pub fn carpeta_datos() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("valid-form-3800");
    std::fs::create_dir_all(&dir).expect("no se pudo crear la carpeta de datos");
    dir
}

/// Constancia de presentación guardada al consultar (se puede ver sin volver a entrar a SOL).
pub fn ruta_pdf(ruc: &str) -> PathBuf {
    let dir = carpeta_datos().join("constancias");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{ruc}.pdf"))
}

impl Store {
    pub fn abrir() -> Result<Self, String> {
        let dir = carpeta_datos();
        let db = db::Db::abrir(&dir.join("clientes.db")).map_err(|e| format!("No se pudo abrir la base de datos: {e}"))?;
        let cif = crypto::Cifrador::desde_archivo(&dir.join("key"))?;
        let mut s = Self { db, cif, clientes: vec![], con_pdf: HashSet::new(), procesando: false };
        s.recargar();
        Ok(s)
    }

    fn recargar(&mut self) {
        // shortcut: si la lectura falla se conserva la lista anterior; la siguiente escritura vuelve a intentar.
        if let Ok(l) = self.db.listar() {
            self.con_pdf = l.iter().filter(|c| ruta_pdf(&c.ruc).exists()).map(|c| c.ruc.clone()).collect();
            self.clientes = l;
        }
    }

    pub fn cliente(&self, ruc: &str) -> Option<&db::Cliente> {
        self.clientes.iter().find(|c| c.ruc == ruc)
    }

    pub fn existe(&self, ruc: &str) -> bool {
        self.cliente(ruc).is_some()
    }

    /// Alta o edición. Clave vacía al editar = conservar la guardada.
    pub fn guardar(&mut self, c: &NuevoCliente, cx: &mut Context<Self>) -> Result<(), String> {
        import::validar(c, !self.existe(&c.ruc))?;
        let enc = (!c.clave_sol.is_empty()).then(|| self.cif.cifrar(&c.clave_sol));
        self.db.guardar(c, enc.as_deref()).map_err(|e| format!("No se pudo guardar: {e}"))?;
        self.recargar();
        cx.notify();
        Ok(())
    }

    /// Importa las filas válidas. Devuelve cuántas se guardaron y los errores de base de datos.
    pub fn importar(&mut self, filas: &[NuevoCliente], cx: &mut Context<Self>) -> (usize, Vec<String>) {
        let mut errores = vec![];
        let mut ok = 0;
        for c in filas {
            match self.db.guardar(c, Some(&self.cif.cifrar(&c.clave_sol))) {
                Ok(()) => ok += 1,
                Err(e) => errores.push(format!("{}: {e}", c.ruc)),
            }
        }
        self.recargar();
        cx.notify();
        (ok, errores)
    }

    pub fn eliminar(&mut self, ruc: &str, cx: &mut Context<Self>) -> Result<(), String> {
        self.db.eliminar(ruc).map_err(|e| format!("No se pudo eliminar: {e}"))?;
        let _ = std::fs::remove_file(ruta_pdf(ruc));
        self.recargar();
        cx.notify();
        Ok(())
    }

    /// (usuario, clave en claro) para consultar.
    pub fn credenciales(&self, ruc: &str) -> Result<(String, String), String> {
        let (u, enc) = self.db.credenciales(ruc).map_err(|e| e.to_string())?;
        Ok((u, self.cif.descifrar(&enc)?))
    }

    /// Graba el resultado de una consulta en cuanto llega (cerrar a medio lote no pierde lo consultado).
    pub fn registrar(&mut self, ruc: &str, res: &Result<Resultado3800, Fallo>, cx: &mut Context<Self>) -> Result<(), String> {
        let r = match res {
            Ok(x) => {
                // La constancia sigue al último resultado: se reemplaza, o se borra si ya no hay presentación.
                let pdf = ruta_pdf(ruc);
                match &x.pdf {
                    Some(bytes) => std::fs::write(&pdf, bytes).map_err(|e| format!("No se pudo guardar la constancia: {e}"))?,
                    None if !x.presentado => {
                        let _ = std::fs::remove_file(&pdf);
                    }
                    None => {}
                }
                let estado = if x.presentado { "PRESENTADO" } else { "NO_PRESENTADO" };
                self.db.guardar_resultado(ruc, estado, &x.fecha, &x.nro_orden)
            }
            Err(Fallo::Acceso(m)) => self.db.guardar_fallo(ruc, "CLAVE_INVALIDA", m),
            Err(Fallo::Otro(m)) => self.db.guardar_fallo(ruc, "ERROR", m),
        };
        self.recargar();
        cx.notify();
        r.map_err(|e| format!("No se pudo guardar el resultado: {e}"))
    }
}
