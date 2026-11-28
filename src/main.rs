//! Radar: le notizie che vuoi seguire e le falle nelle dipendenze dei tuoi progetti, in una casella da smistare.
//! Doppio clic apre la finestra. Senza finestra:
//!   radar --giro            un controllo e basta (per un'attività pianificata)
//!   radar --servizio        controlla da solo all'intervallo di fonti.toml, per sempre (systemd su Linux)
//!   radar --prova-webhook   manda tre avvisi finti al webhook per vedere come arrivano
//! Compilato con --no-default-features non c'è la finestra e senza argomenti parte --servizio.
//! Configurazione e stato stanno in %APPDATA%\Radar (Windows) o ~/.config/radar; RADAR_DIR o un argomento li spostano.
#![cfg_attr(all(not(test), feature = "finestra"), windows_subsystem = "windows")]
#![cfg_attr(not(feature = "finestra"), allow(dead_code))] // senza finestra restano funzioni che usa solo lei

mod avvisi;
#[cfg(feature = "finestra")]
mod finestra;
mod motore;

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

fn main() {
    // Su Windows il programma con la finestra non ha una console: le opzioni da terminale si agganciano a quella da cui partono.
    #[cfg(all(windows, feature = "finestra"))]
    if env::args().any(|a| a.starts_with("--")) {
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        unsafe { AttachConsole(u32::MAX) }; // ATTACH_PARENT_PROCESS; senza una console non succede niente
    }
    let dir = cartella();
    let opzione = |x: &str| env::args().any(|a| a == x);
    if opzione("--giro") {
        if let Err(e) = motore::giro(&dir, motore::carica(&dir)) {
            let _ = fs::write(dir.join("errore.txt"), &e);
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if opzione("--prova-webhook") {
        let esito = motore::config(&dir).and_then(|c| c.webhook().ok_or_else(|| "nessun webhook: mettilo in fonti.toml (webhook = \"...\") o in RADAR_WEBHOOK".into())).and_then(|u| avvisi::prova(&u));
        match esito {
            Ok(()) => println!("Mandati tre avvisi di prova."),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // --esporta [file] e --importa file: fonti e parole in JSON, da passare a qualcun altro.
    let dopo = |x: &str| env::args().skip_while(|a| a != x).nth(1);
    if opzione("--esporta") {
        let esito = motore::config(&dir).map(|c| motore::esporta(&c)).and_then(|j| match dopo("--esporta") {
            Some(f) => fs::write(&f, j).map(|_| eprintln!("Salvato {f}")).map_err(|e| e.to_string()),
            None => {
                println!("{j}");
                Ok(())
            }
        });
        if let Err(e) = esito {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if opzione("--importa") {
        let esito = dopo("--importa").ok_or_else(|| "uso: radar --importa file.json".to_string()).and_then(|f| fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))).and_then(|t| {
            let mut c = motore::config(&dir)?;
            let (nf, np) = motore::importa(&mut c, &t)?;
            motore::salva_config(&dir, &c)?;
            println!("Aggiunte {nf} fonti e {np} parole.");
            Ok(())
        });
        if let Err(e) = esito {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if opzione("--servizio") || !cfg!(feature = "finestra") {
        servizio(&dir);
    }
    #[cfg(feature = "finestra")]
    if let Err(e) = finestra::apri(dir) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Un giro, poi dorme fino al prossimo. Rilegge fonti.toml ogni volta: le modifiche valgono senza riavviare.
fn servizio(dir: &Path) -> ! {
    println!("Radar in servizio, dati in {}", dir.display());
    loop {
        let cfg = motore::config(dir);
        match motore::giro(dir, motore::carica(dir)) {
            Ok(st) => {
                let nuove = st.voci.values().filter(|v| v.visto == st.ultimo_giro.unwrap_or_default()).count();
                let rotte = st.fonti.values().filter(|s| s.errore.is_some()).count();
                println!("Giro fatto: {nuove} notizie nuove, {} falle note, {rotte} fonti non rispondono.", st.falle.len());
                if let Some(e) = st.errore_webhook {
                    eprintln!("{e}");
                }
            }
            Err(e) => eprintln!("Giro non riuscito: {e}"),
        }
        let ogni = cfg.map(|c| c.ogni()).unwrap_or(3600);
        std::thread::sleep(Duration::from_secs(ogni as u64));
    }
}

fn cartella() -> PathBuf {
    // il primo argomento libero è la cartella, ma non il file che segue --esporta o --importa
    let args: Vec<String> = env::args().skip(1).collect();
    let libero = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !matches!(args[i - 1].as_str(), "--esporta" | "--importa"))).map(|(_, a)| a.clone());
    let d: PathBuf = if let Some(a) = libero {
        a.into()
    } else if let Ok(d) = env::var("RADAR_DIR") {
        d.into()
    } else if let Ok(a) = env::var("APPDATA") {
        Path::new(&a).join("Radar")
    } else if let Ok(x) = env::var("XDG_CONFIG_HOME") {
        Path::new(&x).join("radar")
    } else {
        Path::new(&env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config").join("radar")
    };
    let _ = fs::create_dir_all(&d);
    d
}
