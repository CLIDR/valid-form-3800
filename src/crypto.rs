//! Port de starsoft-rea `apps/api/src/sire/crypto.ts`: AES-256-GCM, base64(iv(12) + tag(16) + cifrado).
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use std::path::Path;

pub struct Cifrador(Aes256Gcm);

impl Cifrador {
    /// Lee la clave de 32 bytes de `ruta` o la crea al primer uso (equivale a SIRE_KEY de starsoft).
    // shortcut: clave en archivo junto a la BD; protégela con DPAPI si el equipo es compartido.
    pub fn desde_archivo(ruta: &Path) -> Result<Self, String> {
        let key = match std::fs::read(ruta) {
            Ok(k) => k,
            Err(_) => {
                let mut k = [0u8; 32];
                getrandom::fill(&mut k).map_err(|e| e.to_string())?;
                std::fs::write(ruta, k).map_err(|e| format!("No se pudo crear la clave: {e}"))?;
                k.to_vec()
            }
        };
        Self::new(&key)
    }

    pub fn new(key: &[u8]) -> Result<Self, String> {
        Aes256Gcm::new_from_slice(key).map(Self).map_err(|_| "La clave de cifrado debe tener 32 bytes".into())
    }

    pub fn cifrar(&self, plano: &str) -> String {
        let mut iv = [0u8; 12];
        getrandom::fill(&mut iv).expect("sin fuente de aleatoriedad");
        let ct_tag = self.0.encrypt(&Nonce::from(iv), plano.as_bytes()).expect("AES-GCM");
        let (ct, tag) = ct_tag.split_at(ct_tag.len() - 16);
        B64.encode([&iv[..], tag, ct].concat())
    }

    pub fn descifrar(&self, valor: &str) -> Result<String, String> {
        let b = B64.decode(valor).map_err(|_| "Clave cifrada corrupta")?;
        if b.len() < 28 {
            return Err("Clave cifrada corrupta".into());
        }
        let iv: [u8; 12] = b[..12].try_into().unwrap();
        let ct_tag = [&b[28..], &b[12..28]].concat();
        let plano = self.0.decrypt(&Nonce::from(iv), ct_tag.as_slice()).map_err(|_| "No se pudo descifrar la clave SOL (¿cambió el archivo key?)")?;
        String::from_utf8(plano).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let c = Cifrador::new(&[7u8; 32]).unwrap();
        let enc = c.cifrar("MiClaveSol1");
        assert!(!enc.contains("MiClaveSol1"));
        assert_ne!(enc, c.cifrar("MiClaveSol1"), "IV aleatorio");
        assert_eq!(c.descifrar(&enc).unwrap(), "MiClaveSol1");
        assert!(Cifrador::new(&[8u8; 32]).unwrap().descifrar(&enc).is_err());
    }
}
