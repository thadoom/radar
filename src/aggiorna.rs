//! Aggiornamenti: chiede a GitHub l'ultima release, la confronta con questa versione e, se è più nuova,
//! scarica l'eseguibile giusto per il sistema e prende il posto di quello in uso.
//! Su Windows e Linux un eseguibile in uso si può rinominare: il vecchio diventa radar.old e si cancella al giro dopo.

use crate::motore::versione;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const ULTIMA: &str = "https://api.github.com/repos/thadoom/radar/releases/latest";
const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"));

pub struct Nuova {
    pub numero: String,
    pub pagina: String,
    /// Dove scaricare l'eseguibile per questo sistema; None se la release non ne ha uno (macOS, per esempio).
    pub file: Option<String>,
}

/// Il nome del file nella release che fa per questo programma.
pub fn nome_file() -> Option<&'static str> {
    match (cfg!(windows), cfg!(target_os = "linux"), cfg!(feature = "finestra")) {
        (true, _, _) => Some("Radar.exe"),
        (_, true, true) => Some("radar-linux-x86_64"),
        (_, true, false) => Some("radar-servizio-linux-x86_64"),
        _ => None,
    }
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).build().into()
}

/// La release più recente, se è più nuova di questa.
pub fn controlla() -> Result<Option<Nuova>, String> {
    let r: Value = agente().get(ULTIMA).header("User-Agent", UA).header("Accept", "application/vnd.github+json").call().and_then(|mut r| r.body_mut().read_json()).map_err(|e| e.to_string())?;
    let numero = r["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    if numero.is_empty() || versione(&numero) <= versione(env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let file = nome_file().and_then(|n| r["assets"].as_array()?.iter().find(|a| a["name"] == n)?["browser_download_url"].as_str().map(String::from));
    Ok(Some(Nuova { numero, pagina: r["html_url"].as_str().unwrap_or("https://github.com/thadoom/radar/releases").to_string(), file }))
}

/// Scarica e mette la versione nuova al posto di questa. Torna il percorso da riavviare.
pub fn installa(n: &Nuova) -> Result<PathBuf, String> {
    let url = n.file.as_deref().ok_or(tr!("questa release non ha un eseguibile per il tuo sistema"))?;
    let corpo = agente().get(url).header("User-Agent", UA).call().and_then(|mut r| r.body_mut().with_config().limit(80 << 20).read_to_vec()).map_err(|e| e.to_string())?;
    // un eseguibile vero pesa qualche MB: una pagina d'errore no
    if corpo.len() < 1 << 20 {
        return Err(tr!("il file scaricato è troppo piccolo ({n} byte)", n = corpo.len()));
    }
    let attuale = std::env::current_exe().map_err(|e| e.to_string())?;
    let nuovo = attuale.with_extension("new");
    let vecchio = attuale.with_extension("old");
    std::fs::write(&nuovo, &corpo).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&nuovo, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&vecchio);
    std::fs::rename(&attuale, &vecchio).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&nuovo, &attuale) {
        let _ = std::fs::rename(&vecchio, &attuale); // rimette com'era: meglio la versione vecchia che nessuna
        return Err(e.to_string());
    }
    Ok(attuale)
}

/// Fa ripartire il programma aggiornato con gli stessi argomenti e chiude questo.
pub fn riavvia(percorso: &PathBuf) -> ! {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--aggiorna").collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = std::process::Command::new(percorso).args(&args).exec(); // stesso processo: systemd non se ne accorge
        eprintln!("{e}");
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    {
        let _ = std::process::Command::new(percorso).args(&args).spawn();
        std::process::exit(0);
    }
}

/// Cancella il radar.old lasciato dall'ultimo aggiornamento.
pub fn pulisci() {
    if let Ok(a) = std::env::current_exe() {
        let _ = std::fs::remove_file(a.with_extension("old"));
    }
}
