//! Actualizaciones desde las Releases de GitHub: se baja el instalador nuevo y se ejecuta en modo silencioso.
use std::process::Command;

const ULTIMA: &str = "https://api.github.com/repos/CLIDR/valid-form-3800/releases/latest";
const ACTUAL: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub struct Nueva {
    pub version: String,
    url: String,
}

fn cliente() -> reqwest::Result<reqwest::blocking::Client> {
    // GitHub rechaza pedidos sin User-Agent.
    reqwest::blocking::Client::builder().user_agent(concat!("valid-form-3800/", env!("CARGO_PKG_VERSION"))).build()
}

/// Bloqueante. None si no hay versión más nueva, si no hay red o si la release no trae instalador.
pub fn buscar() -> Option<Nueva> {
    let texto = cliente().ok()?.get(ULTIMA).send().ok()?.error_for_status().ok()?.text().ok()?;
    let r: serde_json::Value = serde_json::from_str(&texto).ok()?;
    let version = r["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let url = r["assets"].as_array()?.iter().find_map(|a| a["browser_download_url"].as_str().filter(|u| u.ends_with("-setup.exe")))?;
    mas_nueva(&version, ACTUAL).then(|| Nueva { version, url: url.to_string() })
}

/// Bloqueante: baja el instalador y lo lanza. Después hay que cerrar la app para que pueda reemplazar el .exe.
pub fn instalar(n: &Nueva) -> Result<(), String> {
    let bytes = cliente()
        .and_then(|c| c.get(&n.url).send()?.error_for_status()?.bytes())
        .map_err(|e| format!("No se pudo descargar la actualización: {e}"))?;
    let ruta = std::env::temp_dir().join("valid-form-3800-setup.exe");
    std::fs::write(&ruta, &bytes).map_err(|e| format!("No se pudo guardar la actualización: {e}"))?;
    // /SILENT muestra solo la barra de progreso; el instalador vuelve a abrir la app al terminar.
    Command::new(&ruta).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn().map_err(|e| format!("No se pudo iniciar el instalador: {e}"))?;
    Ok(())
}

fn partes(v: &str) -> [u32; 3] {
    let mut p = [0; 3];
    v.split('.').take(3).enumerate().for_each(|(i, x)| p[i] = x.parse().unwrap_or(0));
    p
}

fn mas_nueva(remota: &str, actual: &str) -> bool {
    partes(remota) > partes(actual)
}

#[cfg(test)]
mod tests {
    use super::mas_nueva;

    #[test]
    fn compara_versiones() {
        assert!(mas_nueva("0.2.0", "0.1.9"));
        assert!(mas_nueva("0.10.0", "0.9.0"));
        assert!(mas_nueva("1.0", "0.9.9"));
        assert!(!mas_nueva("0.1.0", "0.1.0"));
        assert!(!mas_nueva("0.1", "0.1.0"));
        assert!(!mas_nueva("0.0.9", "0.1.0"));
    }
}
