//! Importación masiva desde .xlsx: columnas ruc, razon_social, usuario_sol, clave_sol (primera hoja).
use calamine::{Data, Reader, open_workbook_auto};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct NuevoCliente {
    pub ruc: String,
    pub razon_social: String,
    pub usuario_sol: String,
    pub clave_sol: String,
}

/// Dígito verificador de RUC, igual que `valruc` del formulario de login SOL.
pub fn ruc_valido(ruc: &str) -> bool {
    let d: Vec<u32> = ruc.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 11 || ruc.len() != 11 || !matches!(&ruc[..2], "10" | "15" | "16" | "17" | "20") {
        return false;
    }
    const PESOS: [u32; 10] = [5, 4, 3, 2, 7, 6, 5, 4, 3, 2];
    let suma: u32 = d.iter().zip(PESOS).map(|(a, b)| a * b).sum();
    (11 - suma % 11) % 10 == d[10]
}

/// Valida los campos de un cliente con las reglas del login SOL. `clave` vacía se permite al editar.
pub fn validar(c: &NuevoCliente, exigir_clave: bool) -> Result<(), String> {
    if !ruc_valido(&c.ruc) {
        return Err(format!("RUC inválido: '{}'", c.ruc));
    }
    if c.razon_social.is_empty() {
        return Err("Falta la razón social".into());
    }
    if c.usuario_sol.chars().count() != 8 {
        return Err("El usuario SOL debe tener 8 caracteres".into());
    }
    if (exigir_clave || !c.clave_sol.is_empty()) && c.clave_sol.chars().count() < 6 {
        return Err("La clave SOL debe tener al menos 6 caracteres".into());
    }
    Ok(())
}

fn celda(d: &Data) -> String {
    match d {
        // RUC guardado como número en Excel
        Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
        Data::Empty => String::new(),
        other => other.to_string().trim().to_string(),
    }
}

fn normalizar(h: &str) -> String {
    h.trim().to_lowercase().replace(['á'], "a").replace(['ó'], "o").replace([' ', '-', '.'], "_")
}

/// Una fila del Excel ya validada, para la vista previa de la importación.
#[derive(Debug, Clone)]
pub struct FilaImport {
    /// Número de fila en Excel (1 = encabezado).
    pub fila: usize,
    pub cliente: NuevoCliente,
    pub error: Option<String>,
}

/// Valida cada fila (la primera es el encabezado). Err solo si falta un encabezado obligatorio.
pub fn desde_filas(filas: &[Vec<String>]) -> Result<Vec<FilaImport>, String> {
    let enc: Vec<String> = filas.first().ok_or("El archivo está vacío")?.iter().map(|h| normalizar(h)).collect();
    let col = |nombres: &[&str]| enc.iter().position(|h| nombres.contains(&h.as_str()));
    let (Some(ruc), Some(rs), Some(us), Some(cl)) = (
        col(&["ruc"]),
        col(&["razon_social", "razonsocial", "nombre"]),
        col(&["usuario_sol", "usuario", "usuariosol"]),
        col(&["clave_sol", "clave", "clavesol"]),
    ) else {
        return Err("Faltan encabezados: el archivo debe tener las columnas ruc, razon_social, usuario_sol y clave_sol (use la plantilla)".into());
    };
    let mut vistos = std::collections::HashMap::new();
    let mut out = vec![];
    for (i, f) in filas.iter().enumerate().skip(1) {
        if f.iter().all(|c| c.is_empty()) {
            continue;
        }
        let get = |j: usize| f.get(j).cloned().unwrap_or_default();
        let cliente = NuevoCliente { ruc: get(ruc), razon_social: get(rs), usuario_sol: get(us), clave_sol: get(cl) };
        let mut error = validar(&cliente, true).err();
        if error.is_none() {
            if let Some(previa) = vistos.insert(cliente.ruc.clone(), i + 1) {
                error = Some(format!("RUC repetido (ya está en la fila {previa})"));
            }
        }
        out.push(FilaImport { fila: i + 1, cliente, error });
    }
    Ok(out)
}

/// Lee la hoja "Clientes" de la plantilla, o la primera hoja si no existe.
pub fn leer_xlsx(ruta: &Path) -> Result<Vec<FilaImport>, String> {
    let mut wb = open_workbook_auto(ruta).map_err(|e| format!("No se pudo abrir el Excel: {e}"))?;
    let hoja = match wb.worksheet_range("Clientes") {
        Ok(h) => h,
        Err(_) => wb.worksheet_range_at(0).ok_or("El Excel no tiene hojas")?.map_err(|e| e.to_string())?,
    };
    let filas: Vec<Vec<String>> = hoja.rows().map(|r| r.iter().map(celda).collect()).collect();
    desde_filas(&filas)
}

/// Plantilla para la importación masiva (generada con tools/plantilla.py).
pub const PLANTILLA: &[u8] = include_bytes!("../assets/plantilla_clientes.xlsx");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruc() {
        assert!(ruc_valido("20100070970")); // SUNAT
        assert!(ruc_valido("20131312955"));
        assert!(!ruc_valido("20100070971"));
        assert!(!ruc_valido("2010007097"));
        assert!(!ruc_valido("30100070970"));
    }

    #[test]
    fn filas() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let filas = vec![
            s(&["RUC", "Razón Social", "Usuario SOL", "Clave SOL"]),
            s(&["20100070970", "SUNAT", "MODDATOS", "secreto1"]),
            s(&["", "", "", ""]),
            s(&["20100070971", "MALO", "MODDATOS", "secreto1"]),
            s(&["20131312955", "OTRO", "CORTO", "secreto1"]),
            s(&["20100070970", "SUNAT 2", "MODDATOS", "secreto1"]),
        ];
        let r = desde_filas(&filas).unwrap();
        let errores: Vec<(usize, &str)> = r.iter().filter_map(|f| Some((f.fila, f.error.as_deref()?))).collect();
        assert_eq!(r.len(), 4);
        assert!(r[0].error.is_none() && r[0].cliente.usuario_sol == "MODDATOS");
        assert_eq!(errores.len(), 3);
        assert!(errores[0].0 == 4 && errores[0].1.starts_with("RUC inválido"));
        assert!(errores[1].0 == 5 && errores[1].1.starts_with("El usuario SOL"));
        assert_eq!(errores[2], (6, "RUC repetido (ya está en la fila 2)"));
        assert!(desde_filas(&[s(&["a", "b"])]).unwrap_err().starts_with("Faltan encabezados"));
    }

    #[test]
    fn plantilla_se_lee() {
        let dir = std::env::temp_dir().join("vf3800_plantilla_test.xlsx");
        std::fs::write(&dir, PLANTILLA).unwrap();
        assert!(leer_xlsx(&dir).unwrap().is_empty(), "la plantilla trae solo encabezados");
    }
}
