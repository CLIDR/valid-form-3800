//! Clientes en SQLite local. La clave SOL se guarda cifrada (crypto.rs) y nunca sale de aquí en claro salvo para consultar.
use crate::import::NuevoCliente;
use rusqlite::{Connection, params};
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct Cliente {
    pub ruc: String,
    pub razon_social: String,
    pub usuario_sol: String,
    /// Último resultado conocido del FV3800: PENDIENTE | PRESENTADO | NO_PRESENTADO
    pub estado: String,
    pub fecha_pres: String,
    pub nro_orden: String,
    pub consultado_en: String,
    /// Acceso SOL en la última consulta: "" (sin probar) | OK | CLAVE_INVALIDA | ERROR
    pub acceso: String,
    pub error: String,
}

pub struct Db(Connection);

fn ahora() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}

impl Db {
    pub fn abrir(ruta: &Path) -> rusqlite::Result<Self> {
        let c = Connection::open(ruta)?;
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS clientes(
                ruc TEXT PRIMARY KEY, razon_social TEXT NOT NULL, usuario_sol TEXT NOT NULL, clave_enc TEXT NOT NULL,
                estado TEXT NOT NULL DEFAULT 'PENDIENTE', fecha_pres TEXT NOT NULL DEFAULT '', nro_orden TEXT NOT NULL DEFAULT '',
                consultado_en TEXT NOT NULL DEFAULT '', error TEXT NOT NULL DEFAULT '')",
        )?;
        // v2: el acceso SOL va aparte del estado del FV3800 (una clave cambiada no borra el último resultado conocido).
        let tiene_acceso = c.prepare("SELECT 1 FROM pragma_table_info('clientes') WHERE name='acceso'")?.exists([])?;
        if !tiene_acceso {
            c.execute_batch(
                "ALTER TABLE clientes ADD COLUMN acceso TEXT NOT NULL DEFAULT '';
                 UPDATE clientes SET acceso='ERROR', estado='PENDIENTE' WHERE estado='ERROR';
                 UPDATE clientes SET acceso='OK' WHERE estado IN ('PRESENTADO', 'NO_PRESENTADO');",
            )?;
        }
        Ok(Self(c))
    }

    /// Inserta o actualiza por RUC. `clave_enc = None` conserva la clave guardada (edición sin cambiar clave).
    /// Con clave nueva el acceso vuelve a "sin probar".
    pub fn guardar(&self, c: &NuevoCliente, clave_enc: Option<&str>) -> rusqlite::Result<()> {
        match clave_enc {
            Some(enc) => self.0.execute(
                "INSERT INTO clientes(ruc, razon_social, usuario_sol, clave_enc) VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(ruc) DO UPDATE SET razon_social=?2, usuario_sol=?3, clave_enc=?4, acceso='', error=''",
                params![c.ruc, c.razon_social, c.usuario_sol, enc],
            )?,
            None => self.0.execute(
                "UPDATE clientes SET razon_social=?2, usuario_sol=?3 WHERE ruc=?1",
                params![c.ruc, c.razon_social, c.usuario_sol],
            )?,
        };
        Ok(())
    }

    pub fn eliminar(&self, ruc: &str) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM clientes WHERE ruc=?1", [ruc]).map(|_| ())
    }

    pub fn listar(&self) -> rusqlite::Result<Vec<Cliente>> {
        let mut st = self.0.prepare(
            "SELECT ruc, razon_social, usuario_sol, estado, fecha_pres, nro_orden, consultado_en, acceso, error
             FROM clientes ORDER BY razon_social",
        )?;
        st.query_map([], |r| {
            Ok(Cliente {
                ruc: r.get(0)?,
                razon_social: r.get(1)?,
                usuario_sol: r.get(2)?,
                estado: r.get(3)?,
                fecha_pres: r.get(4)?,
                nro_orden: r.get(5)?,
                consultado_en: r.get(6)?,
                acceso: r.get(7)?,
                error: r.get(8)?,
            })
        })?
        .collect()
    }

    /// (usuario_sol, clave_enc) para consultar.
    pub fn credenciales(&self, ruc: &str) -> rusqlite::Result<(String, String)> {
        self.0.query_row("SELECT usuario_sol, clave_enc FROM clientes WHERE ruc=?1", [ruc], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// Consulta completada: acceso OK y nuevo estado del FV3800.
    pub fn guardar_resultado(&self, ruc: &str, estado: &str, fecha: &str, orden: &str) -> rusqlite::Result<()> {
        self.0
            .execute(
                "UPDATE clientes SET estado=?2, fecha_pres=?3, nro_orden=?4, consultado_en=?5, acceso='OK', error='' WHERE ruc=?1",
                params![ruc, estado, fecha, orden, ahora()],
            )
            .map(|_| ())
    }

    /// Consulta fallida: el estado del FV3800 conserva su último valor conocido.
    pub fn guardar_fallo(&self, ruc: &str, acceso: &str, error: &str) -> rusqlite::Result<()> {
        self.0
            .execute("UPDATE clientes SET consultado_en=?2, acceso=?3, error=?4 WHERE ruc=?1", params![ruc, ahora(), acceso, error])
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_resultado_y_fallo() {
        let db = Db::abrir(Path::new(":memory:")).unwrap();
        let c = NuevoCliente { ruc: "20100070970".into(), razon_social: "A".into(), usuario_sol: "USUARIO1".into(), clave_sol: String::new() };
        db.guardar(&c, Some("enc1")).unwrap();
        db.guardar(&NuevoCliente { razon_social: "B".into(), ..c.clone() }, None).unwrap();
        db.guardar_resultado(&c.ruc, "PRESENTADO", "18/06/2024", "138511").unwrap();
        db.guardar_fallo(&c.ruc, "CLAVE_INVALIDA", "Clave SOL incorrecta").unwrap();
        let l = db.listar().unwrap();
        assert_eq!((l[0].razon_social.as_str(), l[0].estado.as_str(), l[0].acceso.as_str()), ("B", "PRESENTADO", "CLAVE_INVALIDA"));
        // Clave nueva: vuelve a "sin probar" pero conserva el FV3800 conocido.
        db.guardar(&c, Some("enc2")).unwrap();
        let l = db.listar().unwrap();
        assert_eq!((l[0].estado.as_str(), l[0].acceso.as_str(), l[0].error.as_str()), ("PRESENTADO", "", ""));
        assert_eq!(db.credenciales(&c.ruc).unwrap().1, "enc2");
    }
}
