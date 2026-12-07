//! Acceso a SUNAT con RUC + usuario SOL + clave SOL (sin client_id): login del Menú SOL por HTTP
//! (mismo formulario que usa el navegador) y consulta del Formulario Virtual 3800.
//! Reintentos y mensajes de error: port de starsoft-rea `apps/api/src/sire/sunat.client.ts`.
use std::thread::sleep;
use std::time::Duration;
use reqwest::blocking::{Client as Agent, RequestBuilder, Response};

const MENU_URL: &str = "https://e-menu.sunat.gob.pe/cl-ti-itmenu/MenuInternet.htm";
// SUNAT corta la conexión a clientes sin User-Agent de navegador.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado3800 {
    pub presentado: bool,
    pub fecha: String,
    pub nro_orden: String,
    /// Constancia de presentación (PDF) de la última declaración.
    pub pdf: Option<Vec<u8>>,
    /// `codigoIdentificacionRecurso` de la constancia (para descargarla).
    pub id_constancia: String,
}

/// Por qué falló una consulta. `Acceso` = SUNAT rechazó el RUC/usuario/clave (la clave cambió o el usuario está bloqueado).
#[derive(Debug, Clone, PartialEq)]
pub enum Fallo {
    Acceso(String),
    Otro(String),
}

impl From<String> for Fallo {
    fn from(e: String) -> Self {
        Fallo::Otro(e)
    }
}

impl std::fmt::Display for Fallo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fallo::Acceso(m) | Fallo::Otro(m) => f.write_str(m),
        }
    }
}

/// Inicia sesión y consulta el FV3800 (lo que hace el lote para cada cliente).
pub fn consultar(ruc: &str, usuario: &str, clave: &str) -> Result<Resultado3800, Fallo> {
    Ok(Sesion::login(ruc, usuario, clave)?.consultar_3800()?)
}

pub struct Sesion {
    agent: Agent,
}

fn agente() -> Agent {
    Agent::builder()
        .user_agent(UA)
        .cookie_store(true)
        .timeout(TIMEOUT)
        // El firewall de SUNAT rechaza ("Request Rejected") peticiones HTTP/1.1 con todos los encabezados en minúscula.
        .http1_title_case_headers()
        .build()
        .expect("cliente HTTP")
}

/// GET/POST con reintentos ante 429/502/503 y fallos de red (4 intentos, espera 1.5 s ×2, respeta Retry-After).
fn con_reintentos(hacer: impl Fn() -> RequestBuilder) -> Result<Response, String> {
    let mut espera = Duration::from_millis(1500);
    for intento in 1..=4 {
        match hacer().send() {
            Ok(r) if matches!(r.status().as_u16(), 429 | 502 | 503) && intento < 4 => {
                let ra = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                sleep(ra.filter(|s| *s > 0).map(Duration::from_secs).unwrap_or(espera));
            }
            Ok(r) => return Ok(r),
            Err(e) if intento == 4 => {
                return Err(if e.is_timeout() { "SUNAT no respondió a tiempo".into() } else { format!("No se pudo conectar con SUNAT: {e}") });
            }
            Err(_) => sleep(espera),
        }
        espera *= 2;
    }
    unreachable!()
}

fn texto(r: Response) -> Result<String, String> {
    r.text().map_err(|e| format!("Respuesta de SUNAT ilegible: {e}"))
}

/// Valor de un parámetro de la query tal como lo toma `url2Fields` del login SOL: `split('=')[1]` + `unescape`
/// (sí: un `state` base64 terminado en `=` pierde el relleno, igual que en el navegador).
fn param_url2fields(url: &str, nombre: &str) -> String {
    let query = url.split_once('?').map(|(_, q)| q).unwrap_or("");
    query
        .split('&')
        .find_map(|kv| {
            let mut p = kv.split('=');
            (p.next() == Some(nombre)).then(|| p.next().unwrap_or("").to_string())
        })
        .map(|v| percent_decode(&v))
        .unwrap_or_default()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("x"), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Texto visible aproximado de un HTML (para mensajes de error de SUNAT).
fn texto_visible(html: &str) -> String {
    let mut out = String::new();
    let mut dentro = false;
    for c in html.chars() {
        match c {
            '<' => dentro = true,
            '>' => {
                dentro = false;
                out.push(' ');
            }
            _ if !dentro => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Sesion {
    /// Inicia sesión en el Menú SOL. Detecta clave errada / bloqueo / captcha y no reintenta el login
    /// (3 fallos seguidos activan el captcha de SUNAT).
    pub fn login(ruc: &str, usuario: &str, clave: &str) -> Result<Self, Fallo> {
        let agent = agente();
        // 1. Menú SOL: página con redirect("https://api-seguridad.../oauth2/authen?...") en JS.
        let menu = texto(con_reintentos(|| agent.get(MENU_URL))?)?;
        let authen = menu
            .split("redirect(\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .ok_or_else(|| Fallo::Otro("SUNAT cambió la página del Menú SOL (no se encontró la redirección al login)".into()))?
            .to_string();
        // 2. authen → loginMenuSol?originalUrl=...&state=... (formulario de login).
        let r = con_reintentos(|| agent.get(&authen))?;
        let url_login = r.url().to_string();
        let form = texto(r)?;
        if !form.contains("j_security_check") {
            return Err(Fallo::Otro("SUNAT no mostró el formulario de login SOL".into()));
        }
        let accion = format!("{}/j_security_check", url_login.split('?').next().unwrap().rsplit_once('/').unwrap().0);
        let campos = [
            ("tipo", "2".to_string()),
            ("dni", String::new()),
            ("custom_ruc", ruc.to_string()),
            ("j_username", usuario.to_string()),
            ("j_password", clave.to_string()),
            ("captcha", String::new()),
            ("originalUrl", param_url2fields(&url_login, "originalUrl")),
            ("lang", param_url2fields(&url_login, "lang")),
            ("state", param_url2fields(&url_login, "state")),
        ];
        // 3. POST del formulario; sin reintento automático para no sumar fallos de clave.
        let r = agent
            .post(&accion)
            .header("Referer", &url_login)
            .form(&campos)
            .send()
            .map_err(|e| Fallo::Otro(format!("No se pudo conectar con SUNAT: {e}")))?;
        let final_url = r.url().to_string();
        let html = texto(r)?;
        // Clave/usuario errados: SUNAT redirige a .../oauth2/error con "RUC, Usuario y/o contraseña son incorrectos".
        if final_url.contains("/oauth2/error") {
            let t = texto_visible(&html).to_lowercase();
            return Err(Fallo::Acceso(if t.contains("bloquead") {
                "Usuario SOL bloqueado".into()
            } else {
                "Clave SOL incorrecta: RUC, usuario o clave no coinciden (¿cambió la clave?)".into()
            }));
        }
        if final_url.contains("api-seguridad") || html.contains("j_security_check") {
            return Err(Fallo::Otro("SOL no completó el inicio de sesión; intente de nuevo más tarde".into()));
        }
        Ok(Self { agent })
    }

    /// Consulta si el RUC presentó alguna vez el FV3800 (Beneficiario Final): menú "Consulta de Declaraciones
    /// Informativas" (opción 12.2.1.1.27), tipo Formulario Virtual, periodo vacío = todos los periodos.
    pub fn consultar_3800(&self) -> Result<Resultado3800, String> {
        // Abrir la opción del menú crea la sesión de la aplicación en ww1 (igual que el iframe del Menú SOL).
        texto(con_reintentos(|| self.agent.get(format!("{APP_MENU}&s=ww1")))?)?;
        let url = format!("{CONSULTA}?idRequerimiento=&tipoDeclaracion=3&subtipoDeclaracion=FV3800&periodo=&_={}", chrono::Utc::now().timestamp_millis());
        let r = con_reintentos(|| self.agent.get(&url).header("X-Requested-With", "XMLHttpRequest").header("Accept", "application/json"))?;
        let status = r.status();
        let body = texto(r)?;
        if !status.is_success() {
            return Err(format!("SUNAT respondió {}: {}", status.as_u16(), sunat_message(&body)));
        }
        let mut res = parse_3800(&body)?;
        // Sin constancia el resultado sigue valiendo: la app conserva el PDF anterior si lo había.
        if res.presentado && !res.id_constancia.is_empty() {
            res.pdf = self.constancia_pdf(&res.id_constancia).ok();
        }
        Ok(res)
    }

    /// Botón "Descargar PDF" de la consulta: archivo del recurso asociado (constancia de presentación).
    fn constancia_pdf(&self, id: &str) -> Result<Vec<u8>, String> {
        let url = format!("{DESCARGA}?data0_sis_id=1000&data0_num_id={id}");
        let r = con_reintentos(|| self.agent.get(&url))?;
        let bytes = r.bytes().map_err(|e| e.to_string())?;
        if bytes.starts_with(b"%PDF") { Ok(bytes.to_vec()) } else { Err("SUNAT no devolvió un PDF".into()) }
    }
}

const APP_MENU: &str = "https://e-menu.sunat.gob.pe/cl-ti-itmenu/MenuInternet.htm?action=execute&code=12.2.1.1.27";
const DESCARGA: &str = "https://ww1.sunat.gob.pe/cl-at-framework-unloadfile/descargaArchivoAlias";
const CONSULTA: &str = "https://ww1.sunat.gob.pe/ol-ti-itanalisis-consulta/ConsultaDeclaracionInformativa";

/// Respuesta de ConsultaDeclaracionInformativa → última presentación (mayor número de orden).
pub fn parse_3800(body: &str) -> Result<Resultado3800, String> {
    let j: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "SUNAT no devolvió la consulta (la sesión SOL no abrió la aplicación de declaraciones informativas)".to_string())?;
    let msg = j.pointer("/mensaje/mensaje").and_then(|m| m.as_str()).unwrap_or("");
    if j["estadoRespuesta"].as_i64() != Some(1) {
        return if msg.contains("No existen declaraciones") {
            Ok(Resultado3800 { presentado: false, fecha: String::new(), nro_orden: String::new(), pdf: None, id_constancia: String::new() })
        } else {
            Err(format!("SUNAT: {}", if msg.is_empty() { sunat_message(body) } else { msg.to_string() }))
        };
    }
    let datos = j["datos"].as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(ultima) = datos.iter().max_by_key(|d| d["numeroOrden"].as_i64().unwrap_or(0)) else {
        return Ok(Resultado3800 { presentado: false, fecha: String::new(), nro_orden: String::new(), pdf: None, id_constancia: String::new() });
    };
    let fecha = ultima
        .pointer("/recursosAsociados/0/fechaGeneracionRecurso")
        .or_else(|| ultima.get("fechaEstadoActual"))
        .and_then(|f| f.as_str())
        .unwrap_or("");
    let id_constancia = ultima.pointer("/recursosAsociados/0/codigoIdentificacionRecurso").and_then(|v| v.as_str()).unwrap_or("").to_string();
    Ok(Resultado3800 { presentado: true, fecha: fecha.to_string(), nro_orden: ultima["numeroOrden"].to_string(), pdf: None, id_constancia })
}

/// Mensaje legible de una respuesta de error de SUNAT (JSON con msg / errors[].msg o texto). Port de `sunatMessage`.
pub fn sunat_message(text: &str) -> String {
    if let Ok(j) = serde_json::from_str::<serde_json::Value>(text) {
        let mut partes: Vec<String> = ["msg", "message", "error_description", "error"]
            .iter()
            .filter_map(|k| j.get(k)?.as_str().filter(|s| !s.is_empty()).map(String::from))
            .collect();
        if let Some(errs) = j.get("errors").and_then(|e| e.as_array()) {
            partes.extend(errs.iter().filter_map(|e| {
                ["msg", "message", "cod"].iter().find_map(|k| e.get(k)?.as_str().map(String::from))
            }));
        }
        if !partes.is_empty() {
            return partes.join(" · ").chars().take(500).collect();
        }
    }
    let t: String = text.chars().take(500).collect();
    if t.is_empty() { "sin detalle".into() } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mensajes() {
        assert_eq!(sunat_message(r#"{"msg":"Error","errors":[{"cod":"1","msg":"RUC no válido"}]}"#), "Error · RUC no válido");
        assert_eq!(sunat_message(r#"{"error":"invalid_grant","error_description":"Bad credentials"}"#), "Bad credentials · invalid_grant");
        assert_eq!(sunat_message(""), "sin detalle");
        assert_eq!(sunat_message("<html>x</html>"), "<html>x</html>");
    }

    /// Red real, sin credenciales: menú → formulario de login. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn formulario_login_en_vivo() {
        let agent = agente();
        let menu = texto(con_reintentos(|| agent.get(MENU_URL)).unwrap()).unwrap();
        let authen = menu.split("redirect(\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let r = con_reintentos(|| agent.get(&authen)).unwrap();
        let url = r.url().to_string();
        assert!(texto(r).unwrap().contains("j_security_check"));
        assert!(param_url2fields(&url, "originalUrl").starts_with("https://e-menu.sunat.gob.pe/"));
        assert!(!param_url2fields(&url, "state").is_empty());
    }

    #[test]
    fn respuesta_3800() {
        let si = parse_3800(include_str!("../tests/fixtures/fv3800_presentado.json")).unwrap();
        assert_eq!(si, Resultado3800 { presentado: true, fecha: "18/06/2024".into(), nro_orden: "138511".into(), pdf: None, id_constancia: "869062504".into() });
        let no = parse_3800(include_str!("../tests/fixtures/fv3800_no_presentado.json")).unwrap();
        assert!(!no.presentado);
        assert!(parse_3800("<html>login</html>").unwrap_err().contains("sesión SOL"));
        assert_eq!(parse_3800(r#"{"estadoRespuesta":0,"mensaje":{"mensaje":"Servicio no disponible"}}"#).unwrap_err(), "SUNAT: Servicio no disponible");
    }

    #[test]
    fn query_como_url2fields() {
        let u = "https://x/oauth2/loginMenuSol?lang=es-PE&originalUrl=https://e-menu.sunat.gob.pe/A.htm&state=rO0AB==";
        assert_eq!(param_url2fields(u, "lang"), "es-PE");
        assert_eq!(param_url2fields(u, "originalUrl"), "https://e-menu.sunat.gob.pe/A.htm");
        assert_eq!(param_url2fields(u, "state"), "rO0AB");
        assert_eq!(param_url2fields("https://x/?a=%2Fb", "a"), "/b");
    }
}

#[cfg(test)]
mod en_vivo {
    /// Un intento con un usuario inexistente (no bloquea a nadie): `RUC_PRUEBA=... cargo test -- --ignored login_fallido`
    #[test]
    #[ignore]
    fn login_fallido() {
        let ruc = std::env::var("RUC_PRUEBA").unwrap();
        let e = super::Sesion::login(&ruc, "PRUEBA00", "claveIncorrecta1").err().expect("no debía entrar");
        assert!(matches!(e, super::Fallo::Acceso(_)), "{e:?}");
    }
}
