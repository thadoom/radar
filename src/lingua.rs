//! Lingue dell'interfaccia. Il testo italiano scritto nel codice fa da chiave: `tr!("Da leggere")`.
//! Una lingua è un file TOML che dà a ogni chiave la sua traduzione (`"Da leggere" = "To read"`).
//! L'inglese è dentro il programma; altre lingue si aggiungono mettendo `xx.toml` nella cartella `lingue`
//! dei dati, senza ricompilare. Una chiave che manca resta in italiano.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

/// Le lingue incluse nel programma, oltre all'italiano che è il testo del codice.
const INCLUSE: [(&str, &str); 1] = [("en", include_str!("../lang/en.toml"))];

static TABELLA: RwLock<Option<HashMap<String, &'static str>>> = RwLock::new(None);
static CODICE: RwLock<String> = RwLock::new(String::new());

/// Testo nella lingua scelta: `tr!("Da leggere")`, oppure con i valori: `tr!("{n} notizie", n = 3)`.
#[macro_export]
macro_rules! tr {
    ($k:literal) => {
        $crate::lingua::t($k)
    };
    ($k:literal, $($n:ident = $v:expr),+ $(,)?) => {{
        let mut s = $crate::lingua::t($k).to_string();
        $( s = s.replace(concat!("{", stringify!($n), "}"), &$v.to_string()); )+
        s
    }};
}

pub fn t(k: &'static str) -> &'static str {
    TABELLA.read().ok().and_then(|t| t.as_ref().and_then(|t| t.get(k).copied())).unwrap_or(k)
}

/// Il codice della lingua in uso ("it", "en", ...).
pub fn attuale() -> String {
    CODICE.read().map(|c| c.clone()).unwrap_or_default()
}

fn file(codice: &str, dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join("lingue").join(format!("{codice}.toml"))).ok().or_else(|| INCLUSE.iter().find(|(c, _)| *c == codice).map(|(_, t)| t.to_string()))
}

/// Sceglie la lingua: quella richiesta, altrimenti quella del sistema; se non c'è il file, inglese.
/// Un file nella cartella dei dati vince su quello incluso, così una traduzione si corregge senza ricompilare.
pub fn imposta(richiesta: &str, dir: &Path) {
    let voluta = if richiesta.is_empty() { sistema() } else { richiesta.to_string() };
    let codice = if voluta == "it" || file(&voluta, dir).is_some() { voluta } else { "en".to_string() };
    let tabella = match codice.as_str() {
        "it" => None,
        c => file(c, dir).and_then(|t| toml::from_str::<HashMap<String, String>>(&t).ok()).map(|m| m.into_iter().map(|(k, v)| (k, &*Box::leak(v.into_boxed_str()))).collect()),
    };
    if let Ok(mut t) = TABELLA.write() {
        *t = tabella;
    }
    if let Ok(mut c) = CODICE.write() {
        *c = codice;
    }
}

/// Le lingue che si possono scegliere: codice e nome scritto nella lingua stessa (chiave `_nome` del file).
pub fn disponibili(dir: &Path) -> Vec<(String, String)> {
    let mut out = vec![("it".to_string(), "Italiano".to_string())];
    let mut codici: Vec<String> = INCLUSE.iter().map(|(c, _)| c.to_string()).collect();
    if let Ok(voci) = std::fs::read_dir(dir.join("lingue")) {
        codici.extend(voci.flatten().filter_map(|v| v.path().file_stem().map(|s| s.to_string_lossy().to_string())).filter(|c| v_ok(c)));
    }
    codici.sort();
    codici.dedup();
    for c in codici {
        let nome = file(&c, dir).and_then(|t| toml::from_str::<HashMap<String, String>>(&t).ok()).and_then(|m| m.get("_nome").cloned()).unwrap_or_else(|| c.clone());
        out.push((c, nome));
    }
    out
}

fn v_ok(c: &str) -> bool {
    c.len() <= 8 && c != "it" && c.chars().all(|x| x.is_ascii_alphanumeric() || x == '-')
}

/// Le prime due lettere della lingua del sistema ("it" da "it_IT.UTF-8" o "it-IT").
pub fn sistema() -> String {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(nome: *mut u16, lunghezza: i32) -> i32;
        }
        let mut b = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
        if n > 1 {
            return String::from_utf16_lossy(&b[..2]).to_lowercase();
        }
    }
    for v in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(l) = std::env::var(v) {
            if l.len() >= 2 && l != "C" && l != "POSIX" {
                return l[..2].to_lowercase();
            }
        }
    }
    "en".into()
}

#[cfg(test)]
mod test {
    use super::*;
    use std::collections::BTreeSet;

    /// Tutte le chiavi tr!("...") del codice, per controllare che l'inglese le abbia tutte.
    fn chiavi_del_codice() -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for f in std::fs::read_dir("src").unwrap().flatten().filter(|f| f.file_name() != "lingua.rs") {
            let testo = std::fs::read_to_string(f.path()).unwrap();
            let mut resto = testo.as_str();
            while let Some(i) = resto.find("tr!(") {
                resto = resto[i + 4..].trim_start(); // anche "tr!(\n    \"..." su più righe
                let Some(r) = resto.strip_prefix('"') else { continue };
                resto = r;
                let mut k = String::new();
                let mut c = resto.chars();
                while let Some(x) = c.next() {
                    match x {
                        '\\' => match c.next() {
                            Some('n') => k.push('\n'),
                            Some(y) => k.push(y),
                            None => {}
                        },
                        '"' => break,
                        _ => k.push(x),
                    }
                }
                out.insert(k);
            }
        }
        out
    }

    #[test]
    fn inglese_completo() {
        let en: HashMap<String, String> = toml::from_str(include_str!("../lang/en.toml")).expect("lang/en.toml non è TOML valido");
        let mancano: Vec<String> = chiavi_del_codice().into_iter().filter(|k| !en.contains_key(k)).collect();
        assert!(mancano.is_empty(), "lang/en.toml non traduce {} testi:\n{}", mancano.len(), mancano.join("\n"));
        let inutili: Vec<&String> = en.keys().filter(|k| !k.starts_with('_') && !chiavi_del_codice().contains(*k)).collect();
        assert!(inutili.is_empty(), "lang/en.toml ha testi che il codice non usa più: {inutili:?}");
    }

    #[test]
    fn segnaposto_uguali() {
        let en: HashMap<String, String> = toml::from_str(include_str!("../lang/en.toml")).unwrap();
        let segni = |s: &str| s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(a, _)| a.to_string())).collect::<BTreeSet<_>>();
        for (k, v) in &en {
            assert_eq!(segni(k), segni(v), "segnaposto diversi in \"{k}\"");
        }
    }
}
