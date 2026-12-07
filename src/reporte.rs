//! Reporte exportable (Excel y PDF) de la lista de clientes que se ve en pantalla.
//! No incluye credenciales: ni usuario ni clave SOL.
use crate::db::Cliente;

const COLUMNAS: [&str; 8] = ["RUC", "Razón social", "Acceso SOL", "FV3800", "Presentación", "N° orden", "Última consulta", "Observación"];

fn acceso(a: &str) -> &'static str {
    match a {
        "OK" => "Acceso OK",
        "CLAVE_INVALIDA" => "Clave incorrecta",
        "ERROR" => "Error",
        _ => "Sin probar",
    }
}

fn estado(e: &str) -> &'static str {
    match e {
        "PRESENTADO" => "Presentado",
        "NO_PRESENTADO" => "No presentado",
        _ => "Sin consultar",
    }
}

fn celdas(c: &Cliente) -> [String; 8] {
    let pres = c.estado == "PRESENTADO";
    [
        c.ruc.clone(),
        c.razon_social.clone(),
        acceso(&c.acceso).into(),
        estado(&c.estado).into(),
        if pres { c.fecha_pres.clone() } else { String::new() },
        if pres { c.nro_orden.clone() } else { String::new() },
        c.consultado_en.clone(),
        c.error.clone(),
    ]
}

fn resumen(cs: &[Cliente]) -> [(&'static str, usize); 6] {
    let n = |f: &dyn Fn(&Cliente) -> bool| cs.iter().filter(|c| f(c)).count();
    [
        ("Clientes", cs.len()),
        ("Presentados", n(&|c| c.estado == "PRESENTADO")),
        ("No presentados", n(&|c| c.estado == "NO_PRESENTADO")),
        ("Sin consultar", n(&|c| c.estado == "PENDIENTE" && !matches!(c.acceso.as_str(), "CLAVE_INVALIDA" | "ERROR"))),
        ("Clave incorrecta", n(&|c| c.acceso == "CLAVE_INVALIDA")),
        ("Con error", n(&|c| c.acceso == "ERROR")),
    ]
}

fn generado() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}

// ---------------------------------------------------------------- Excel

pub fn excel(cs: &[Cliente], filtro: &str) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Color, Format, Workbook, Worksheet, XlsxError};
    let armar = || -> Result<Vec<u8>, XlsxError> {
        let cab = Format::new().set_bold().set_font_color(Color::White).set_background_color(Color::RGB(0x1f2937));
        let color = |rgb: u32| Format::new().set_bold().set_font_color(Color::RGB(rgb));
        let (verde, naranja, rojo) = (color(0x15803d), color(0xc2410c), color(0xb91c1c));

        let mut hoja = Worksheet::new();
        hoja.set_name("Clientes")?;
        for (i, (h, ancho)) in COLUMNAS.iter().zip([13., 50., 16., 15., 14., 11., 17., 50.]).enumerate() {
            hoja.write_with_format(0, i as u16, *h, &cab)?;
            hoja.set_column_width(i as u16, ancho)?;
        }
        for (f, c) in cs.iter().enumerate() {
            let f = f as u32 + 1;
            for (i, v) in celdas(c).iter().enumerate() {
                hoja.write(f, i as u16, v.as_str())?;
            }
            match c.estado.as_str() {
                "PRESENTADO" => hoja.write_with_format(f, 3, "Presentado", &verde)?,
                "NO_PRESENTADO" => hoja.write_with_format(f, 3, "No presentado", &naranja)?,
                _ => &mut hoja,
            };
            if c.acceso == "CLAVE_INVALIDA" {
                hoja.write_with_format(f, 2, "Clave incorrecta", &rojo)?;
            }
        }
        hoja.autofilter(0, 0, cs.len() as u32, COLUMNAS.len() as u16 - 1)?;
        hoja.set_freeze_panes(1, 0)?;

        let mut res = Worksheet::new();
        res.set_name("Resumen")?;
        res.set_column_width(0, 22)?;
        res.write_with_format(0, 0, "Reporte FV3800 · Beneficiario Final", &Format::new().set_bold().set_font_size(14))?;
        res.write(1, 0, format!("Generado: {} · Filtro: {filtro}", generado()))?;
        for (i, (k, v)) in resumen(cs).iter().enumerate() {
            res.write(3 + i as u32, 0, *k)?;
            res.write(3 + i as u32, 1, *v as u32)?;
        }

        let mut wb = Workbook::new();
        wb.push_worksheet(hoja);
        wb.push_worksheet(res);
        wb.save_to_buffer()
    };
    armar().map_err(|e| format!("No se pudo generar el Excel: {e}"))
}

// ---------------------------------------------------------------- PDF
// PDF mínimo escrito a mano: A4 apaisado, fuentes estándar Helvetica (WinAnsi), sin dependencias.

const ANCHO: f32 = 842.;
const ALTO: f32 = 595.;
const MARGEN: f32 = 30.;
const FILA: f32 = 15.;
const LETRA: f32 = 7.5;
/// Anchos en puntos; suman 782 = ANCHO - 2·MARGEN.
const ANCHOS: [f32; 8] = [62., 220., 70., 68., 62., 50., 72., 178.];

/// Ancho aproximado en Helvetica (solo para recortar textos largos con "…").
fn ancho_texto(s: &str, t: f32) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | '.' | ',' | ' ' | '\'' | 'I' | '!' | ':' | ';' | '|' => 0.28,
            'f' | 't' | 'r' | '(' | ')' | '-' => 0.34,
            'm' | 'w' => 0.84,
            'M' | 'W' => 0.88,
            'A'..='Z' | 'Ñ' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' => 0.70,
            _ => 0.56,
        })
        .sum::<f32>()
        * t
}

fn recortar(s: &str, max: f32, t: f32) -> String {
    if ancho_texto(s, t) <= max {
        return s.to_string();
    }
    let mut r: String = s.to_string();
    while !r.is_empty() && ancho_texto(&r, t) + ancho_texto("…", t) > max {
        r.pop();
    }
    format!("{}…", r.trim_end())
}

/// Cadena literal PDF en WinAnsi: Latin-1 pasa tal cual, "…" es 0x85, lo demás "?".
fn literal(s: &str) -> Vec<u8> {
    let mut b = vec![b'('];
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => b.extend([b'\\', c as u8]),
            '…' => b.push(0x85),
            c if (c as u32) < 0x100 => b.push(c as u32 as u8),
            _ => b.push(b'?'),
        }
    }
    b.push(b')');
    b
}

struct Lienzo(Vec<u8>);

impl Lienzo {
    fn op(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(b'\n');
    }
    fn texto(&mut self, negrita: bool, t: f32, x: f32, y: f32, rgb: u32, s: &str) {
        let (r, g, b) = ((rgb >> 16) as f32 / 255., ((rgb >> 8) & 0xff) as f32 / 255., (rgb & 0xff) as f32 / 255.);
        self.op(&format!("BT /{} {t} Tf {r:.3} {g:.3} {b:.3} rg {x:.1} {y:.1} Td", if negrita { "F2" } else { "F1" }));
        self.0.extend(literal(s));
        self.op(" Tj ET");
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, gris: f32) {
        self.op(&format!("{gris} g {x:.1} {y:.1} {w:.1} {h:.1} re f"));
    }
}

fn color_celda(col: usize, c: &Cliente) -> (bool, u32) {
    match (col, c.estado.as_str(), c.acceso.as_str()) {
        (3, "PRESENTADO", _) => (true, 0x15803d),
        (3, "NO_PRESENTADO", _) => (true, 0xc2410c),
        (2, _, "CLAVE_INVALIDA") => (true, 0xb91c1c),
        (7, _, _) => (false, 0x6b7280),
        _ => (false, 0x111827),
    }
}

pub fn pdf(cs: &[Cliente], filtro: &str) -> Vec<u8> {
    let inicio_tabla = ALTO - MARGEN - 62.;
    let por_pagina = (((inicio_tabla - FILA) - (MARGEN + 18.)) / FILA).floor() as usize;
    let paginas: Vec<&[Cliente]> = if cs.is_empty() { vec![&[]] } else { cs.chunks(por_pagina).collect() };
    let resumen = resumen(cs).iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("     ");
    let fecha = generado();

    let contenidos: Vec<Vec<u8>> = paginas
        .iter()
        .enumerate()
        .map(|(p, filas)| {
            let mut l = Lienzo(vec![]);
            let mut y = ALTO - MARGEN - 14.;
            l.texto(true, 15., MARGEN, y, 0x111827, "Reporte FV3800 · Beneficiario Final");
            y -= 16.;
            l.texto(false, 8.5, MARGEN, y, 0x6b7280, &format!("Generado: {fecha}     Filtro: {filtro}"));
            y -= 14.;
            l.texto(false, 8.5, MARGEN, y, 0x111827, &resumen);

            // Encabezado de la tabla
            let mut y = inicio_tabla;
            l.rect(MARGEN, y - 4., ANCHO - 2. * MARGEN, FILA, 0.12);
            let mut x = MARGEN;
            for (h, w) in COLUMNAS.iter().zip(ANCHOS) {
                l.texto(true, LETRA, x + 3., y, 0xffffff, h);
                x += w;
            }
            for (i, c) in filas.iter().enumerate() {
                y -= FILA;
                if i % 2 == 1 {
                    l.rect(MARGEN, y - 4., ANCHO - 2. * MARGEN, FILA, 0.95);
                }
                let mut x = MARGEN;
                for (col, (v, w)) in celdas(c).iter().zip(ANCHOS).enumerate() {
                    let (negrita, rgb) = color_celda(col, c);
                    l.texto(negrita, LETRA, x + 3., y, rgb, &recortar(v, w - 6., LETRA));
                    x += w;
                }
            }
            if cs.is_empty() {
                l.texto(false, 9., MARGEN + 3., y - FILA, 0x6b7280, "No hay clientes para este filtro.");
            }
            l.texto(false, 7., MARGEN, MARGEN, 0x9ca3af, "valid-form-3800 · datos consultados en SUNAT Operaciones en Línea");
            l.texto(false, 7., ANCHO - MARGEN - 60., MARGEN, 0x9ca3af, &format!("Página {} de {}", p + 1, paginas.len()));
            l.0
        })
        .collect();

    // Objetos: 1 catálogo, 2 páginas, 3-4 fuentes, luego (página, contenido) por cada página.
    let n = contenidos.len();
    let mut objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", (0..n).map(|i| format!("{} 0 R", 5 + 2 * i)).collect::<Vec<_>>().join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    for (i, c) in contenidos.into_iter().enumerate() {
        objs.push(
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {ANCHO} {ALTO}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", 6 + 2 * i)
                .into_bytes(),
        );
        let mut s = format!("<< /Length {} >>\nstream\n", c.len()).into_bytes();
        s.extend(c);
        s.extend_from_slice(b"\nendstream");
        objs.push(s);
    }
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).into_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").into_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).into_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muestra(n: usize) -> Vec<Cliente> {
        (0..n)
            .map(|i| Cliente {
                ruc: format!("2010007{:04}", i),
                razon_social: format!("CONSTRUCCIONES METÁLICAS Y MULTISERVICIOS GENERALES DEL PERÚ (Ñ) S.A.C. {i}"),
                estado: ["PRESENTADO", "NO_PRESENTADO", "PENDIENTE"][i % 3].into(),
                acceso: ["OK", "OK", "CLAVE_INVALIDA"][i % 3].into(),
                fecha_pres: "18/04/2026".into(),
                nro_orden: "328519".into(),
                consultado_en: "06/12/2026 09:57".into(),
                error: if i % 3 == 2 { "Clave SOL incorrecta: RUC, usuario o clave no coinciden (¿cambió la clave?)".into() } else { String::new() },
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn pdf_se_puede_leer() {
        let bytes = pdf(&muestra(70), "Todos");
        let doc = hayro::hayro_syntax::Pdf::new(bytes.clone()).expect("PDF válido");
        assert_eq!(doc.pages().len(), 3);
        assert_eq!(pdf(&[], "Todos").starts_with(b"%PDF"), true);
        // Para revisarlo a ojo: REPORTE_PDF=ruta cargo test pdf_se_puede_leer
        if let Ok(ruta) = std::env::var("REPORTE_PDF") {
            std::fs::write(ruta, bytes).unwrap();
        }
    }

    #[test]
    fn excel_se_puede_leer() {
        use calamine::{Reader, Xlsx};
        let bytes = excel(&muestra(5), "Todos").unwrap();
        let mut wb: Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let hoja = wb.worksheet_range("Clientes").unwrap();
        assert_eq!(hoja.height(), 6);
        assert_eq!(hoja.get((1, 3)).unwrap().to_string(), "Presentado");
        assert_eq!(hoja.get((0, 0)).unwrap().to_string(), "RUC");
    }

    #[test]
    fn recorta_con_puntos() {
        let r = recortar("CONSTRUCCIONES METALICAS Y MULTISERVICIOS GENERALES DEL PERU", 100., 7.5);
        assert!(r.ends_with('…') && ancho_texto(&r, 7.5) <= 100.);
        assert_eq!(literal("a(b)…ñ€"), b"(a\\(b\\)\x85\xf1?)".to_vec());
    }
}
