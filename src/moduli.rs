//! Mod: cartelle in `<dati>/mod/<nome>/` con un `mod.toml`. Una mod può:
//! - aggiungere segnali (frasi che alzano il livello di una notizia),
//! - portare un pacchetto di fonti e parole da aggiungere con un clic,
//! - eseguire comandi quando arrivano notizie, a ogni controllo o al riassunto (il JSON arriva sullo stdin).
//!
//! Le mod partono spente: si accendono in Impostazioni, perché una mod con comandi esegue programmi.
//! La guida per scriverne una è AGENTS.md.

use crate::avvisi::Avviso;
use crate::motore::Fonte;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, Instant};

const SECONDI_COMANDO: u64 = 60;

#[derive(Deserialize, Clone, Default)]
pub struct Mod {
    /// Il nome della cartella: è l'identità della mod in fonti.toml (mod_accese).
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub cartella: PathBuf,
    pub nome: String,
    #[serde(default)]
    pub descrizione: String,
    #[serde(default)]
    pub autore: String,
    #[serde(default)]
    pub versione: String,
    #[serde(default, rename = "segnale")]
    pub segnali: Vec<Segnale>,
    #[serde(default, rename = "fonte")]
    pub fonti: Vec<Fonte>,
    #[serde(default)]
    pub parole: Vec<String>,
    #[serde(default, rename = "comando")]
    pub comandi: Vec<Comando>,
}

#[derive(Deserialize, Clone)]
pub struct Segnale {
    /// L'etichetta che compare accanto alla notizia ("ransomware").
    pub nome: String,
    /// Parole o frasi intere che lo accendono, senza badare alle maiuscole.
    pub frasi: Vec<String>,
    /// "urgente" o "importante": il livello minimo che dà alla notizia. Vuoto = conta come gli altri segnali.
    #[serde(default)]
    pub livello: String,
    /// true = alza il livello anche se la notizia non contiene nessuna delle tue parole.
    #[serde(default)]
    pub anche_senza_parole: bool,
}

#[derive(Deserialize, Clone)]
pub struct Comando {
    /// "notizie" (arrivano notizie nuove), "giro" (a ogni controllo) o "riassunto" (riassunto quotidiano).
    pub quando: String,
    /// La riga da eseguire, nella cartella della mod: "python telegram.py", "./avvisa.sh"...
    pub esegui: String,
}

impl Segnale {
    pub fn livello(&self) -> Option<u8> {
        match self.livello.as_str() {
            "urgente" => Some(0),
            "importante" => Some(1),
            _ => None,
        }
    }
}

static ACCESE: RwLock<Vec<Mod>> = RwLock::new(Vec::new());

/// Tutte le mod nella cartella, accese o no, e gli errori di quelle che non si leggono.
pub fn trova(dir: &Path) -> (Vec<Mod>, Vec<String>) {
    let mut mods = vec![];
    let mut errori = vec![];
    let Ok(voci) = std::fs::read_dir(dir.join("mod")) else { return (mods, errori) };
    let mut cartelle: Vec<PathBuf> = voci.flatten().map(|v| v.path()).filter(|p| p.join("mod.toml").is_file()).collect();
    cartelle.sort();
    for c in cartelle {
        let id = c.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match std::fs::read_to_string(c.join("mod.toml")).map_err(|e| e.to_string()).and_then(|t| toml::from_str::<Mod>(&t).map_err(|e| e.to_string())) {
            Ok(mut m) => {
                m.id = id;
                m.cartella = c;
                mods.push(m);
            }
            Err(e) => errori.push(format!("{id}/mod.toml: {e}")),
        }
    }
    (mods, errori)
}

/// Rilegge le mod e tiene quelle accese: le usano classificazione e comandi.
pub fn imposta(dir: &Path, accese: &[String]) {
    let (mods, _) = trova(dir);
    if let Ok(mut a) = ACCESE.write() {
        *a = mods.into_iter().filter(|m| accese.contains(&m.id)).collect();
    }
}

/// I segnali delle mod accese che il testo accende.
pub fn segnali(testo: &str) -> Vec<Segnale> {
    let a = ACCESE.read().map(|a| a.clone()).unwrap_or_default();
    a.iter().flat_map(|m| m.segnali.iter()).filter(|s| !crate::motore::parole(&s.frasi, testo).is_empty()).cloned().collect()
}

/// Esegue i comandi delle mod accese per un evento. Torna gli errori, già con il nome della mod.
pub fn evento(quando: &str, dati: Value) -> Vec<String> {
    let a = ACCESE.read().map(|a| a.clone()).unwrap_or_default();
    let mut errori = vec![];
    for m in &a {
        for c in m.comandi.iter().filter(|c| c.quando == quando) {
            let mut dati = dati.clone();
            dati["evento"] = json!(quando);
            dati["mod"] = json!(m.id);
            if let Err(e) = esegui(m, c, &dati.to_string()) {
                errori.push(format!("{}: {e}", m.nome));
            }
        }
    }
    errori
}

/// Gli avvisi come li riceve una mod: gli stessi campi del webhook JSON generico.
pub fn json_avvisi(avvisi: &[Avviso]) -> Value {
    json!({ "avvisi": crate::avvisi::dati(avvisi) })
}

/// Lancia il comando nella cartella della mod con il JSON sullo stdin; lo ferma dopo un minuto.
pub fn esegui(m: &Mod, c: &Comando, stdin: &str) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        let mut x = std::process::Command::new("cmd");
        x.args(["/C", &c.esegui]);
        x
    } else {
        let mut x = std::process::Command::new("sh");
        x.args(["-c", &c.esegui]);
        x
    };
    cmd.current_dir(&m.cartella).env("RADAR_MOD", &m.id).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // niente finestra nera
    let mut figlio = cmd.spawn().map_err(|e| tr!("non parte \"{c}\": {e}", c = c.esegui, e = e))?;
    if let Some(mut s) = figlio.stdin.take() {
        let _ = s.write_all(stdin.as_bytes()); // chiudendo lo stdin il comando sa che il JSON è finito
    }
    let inizio = Instant::now();
    loop {
        match figlio.try_wait().map_err(|e| e.to_string())? {
            Some(stato) if stato.success() => return Ok(()),
            Some(stato) => {
                let mut err = String::new();
                if let Some(mut e) = figlio.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut e, &mut err);
                }
                let riga = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
                return Err(tr!("\"{c}\" è finito con {s}: {r}", c = c.esegui, s = stato, r = riga));
            }
            None if inizio.elapsed() > Duration::from_secs(SECONDI_COMANDO) => {
                let _ = figlio.kill();
                return Err(tr!("\"{c}\" ci mette più di un minuto: fermato", c = c.esegui));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn legge_una_mod_e_ne_esegue_il_comando() {
        let dir = std::env::temp_dir().join(format!("radar-test-mod-{}", std::process::id()));
        let cartella = dir.join("mod").join("prova");
        std::fs::create_dir_all(&cartella).unwrap();
        // il comando copia lo stdin in un file: su Windows "more", altrove "cat"
        let copia = if cfg!(windows) { "more > uscita.json" } else { "cat > uscita.json" };
        std::fs::write(
            cartella.join("mod.toml"),
            format!("nome = \"Prova\"\nparole = [\"lockbit\"]\n\n[[segnale]]\nnome = \"ransomware\"\nfrasi = [\"ransomware\", \"lockbit\"]\nlivello = \"urgente\"\n\n[[comando]]\nquando = \"notizie\"\nesegui = \"{copia}\"\n"),
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("mod").join("rotta")).unwrap();
        std::fs::write(dir.join("mod").join("rotta").join("mod.toml"), "nome = ").unwrap();

        let (mods, errori) = trova(&dir);
        assert_eq!((mods.len(), errori.len()), (1, 1), "la mod rotta si segnala, non ferma le altre");
        assert_eq!((mods[0].id.as_str(), mods[0].segnali[0].livello()), ("prova", Some(0)));

        let m = mods[0].clone();
        esegui(&m, &m.comandi[0], &json!({"evento": "notizie", "avvisi": []}).to_string()).unwrap();
        let uscita = std::fs::read_to_string(cartella.join("uscita.json")).unwrap();
        assert!(uscita.contains("\"evento\":\"notizie\""), "{uscita}");

        let rotto = Comando { quando: "notizie".into(), esegui: "esci-con-errore-che-non-esiste".into() };
        assert!(esegui(&m, &rotto, "{}").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
