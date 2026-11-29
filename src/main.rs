//! Radar: le notizie che vuoi seguire e le falle nelle dipendenze dei tuoi progetti, in una casella da smistare.
//! Doppio clic apre la finestra. Senza finestra:
//!   radar --giro            un controllo e basta (per un'attività pianificata)
//!   radar --servizio        controlla da solo all'intervallo di fonti.toml, per sempre (systemd su Linux)
//!   radar --prova-webhook   manda tre avvisi finti al webhook per vedere come arrivano
//!   radar --aggiorna        scarica e installa l'ultima versione, se è più nuova
//!   radar --prova-mod nome  esegue i comandi di una mod con dati finti


//! Compilato con --no-default-features non c'è la finestra e senza argomenti parte --servizio.
//! Configurazione e stato stanno in %APPDATA%\Radar (Windows) o ~/.config/radar; RADAR_DIR o un argomento li spostano.
#![cfg_attr(all(not(test), feature = "finestra"), windows_subsystem = "windows")]
#![cfg_attr(not(feature = "finestra"), allow(dead_code))] // senza finestra restano funzioni che usa solo lei

#[macro_use]
mod lingua;
mod moduli;
mod aggiorna;
mod avvisi;
#[cfg(feature = "finestra")]
mod finestra;
mod github;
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
    let cfg_avvio = motore::config(&dir).unwrap_or_default();
    lingua::imposta(&cfg_avvio.lingua, &dir);
    moduli::imposta(&dir, &cfg_avvio.mod_accese);
    aggiorna::pulisci();
    let opzione = |x: &str| env::args().any(|a| a == x);
    if opzione("--aggiorna") {
        match aggiorna::controlla() {
            Ok(None) => println!("{}", tr!("Hai già l'ultima versione ({v}).", v = env!("CARGO_PKG_VERSION"))),
            Ok(Some(n)) => match aggiorna::installa(&n) {
                Ok(_) => println!("{}", tr!("Aggiornato alla {v}.", v = n.numero)),
                Err(e) => {
                    eprintln!("{}", tr!("Aggiornamento non riuscito: {e}", e = e));
                    std::process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("{}", tr!("Non riesco a sapere qual è l'ultima versione: {e}", e = e));
                std::process::exit(1);
            }
        }
        return;
    }
    if opzione("--giro") {
        if let Err(e) = motore::giro(&dir, motore::carica(&dir)) {
            let _ = fs::write(dir.join("errore.txt"), &e);
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if opzione("--prova-webhook") {
        let esito = motore::config(&dir).and_then(|c| c.webhook().ok_or_else(|| tr!("nessun webhook: mettilo in fonti.toml (webhook = \"...\") o in RADAR_WEBHOOK").into())).and_then(|u| avvisi::prova(&u));
        match esito {
            Ok(()) => println!("{}", tr!("Mandati tre avvisi di prova.")),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // --esporta [file] e --importa file: fonti e parole in JSON, da passare a qualcun altro.
    let dopo = |x: &str| env::args().skip_while(|a| a != x).nth(1);
    // --prova-mod nome: esegue i comandi della mod con dati finti, anche se è spenta. Serve a chi la scrive.
    if opzione("--prova-mod") {
        let Some(id) = dopo("--prova-mod") else {
            eprintln!("{}", tr!("uso: radar --prova-mod nome-della-cartella"));
            std::process::exit(2);
        };
        let (mods, errori) = moduli::trova(&dir);
        let Some(m) = mods.into_iter().find(|m| m.id == id) else {
            eprintln!("{}", tr!("Non trovo la mod \"{id}\" in {dir}", id = id, dir = dir.join("mod").display()));
            for e in errori {
                eprintln!("{e}");
            }
            std::process::exit(1);
        };
        println!("{} {} · {} segnali, {} fonti, {} comandi", m.nome, m.versione, m.segnali.len(), m.fonti.len(), m.comandi.len());
        let finti = [avvisi::Avviso { livello: 0, titolo: "CVE-2026-0001 nginx: prova".into(), link: "https://github.com/thadoom/radar".into(), fonte: "Radar".into(), perche: vec!["nginx".into()], testo: tr!("Una notizia finta per provare la mod.").into() }];
        let mut esito = 0;
        for c in &m.comandi {
            let mut dati = match c.quando.as_str() {
                "giro" => serde_json::json!({ "nuove": 1, "falle": 0, "fonti_rotte": 0 }),
                "riassunto" => {
                    let mut d = moduli::json_avvisi(&finti);
                    d["titolo"] = serde_json::json!("Riassunto di oggi: 1 notizia importante, 3 da leggere");
                    d
                }
                _ => moduli::json_avvisi(&finti),
            };
            dati["evento"] = serde_json::json!(c.quando);
            dati["mod"] = serde_json::json!(m.id);
            match moduli::esegui(&m, c, &dati.to_string()) {
                Ok(()) => println!("ok   [{}] {}", c.quando, c.esegui),
                Err(e) => {
                    println!("NO   [{}] {e}", c.quando);
                    esito = 1;
                }
            }
        }
        std::process::exit(esito);
    }
    if opzione("--esporta") {
        let esito = motore::config(&dir).map(|c| motore::esporta(&c)).and_then(|j| match dopo("--esporta") {
            Some(f) => fs::write(&f, j).map(|_| eprintln!("{}", tr!("Salvato {file}", file = f))).map_err(|e| e.to_string()),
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
        let esito = dopo("--importa").ok_or_else(|| tr!("uso: radar --importa file.json").to_string()).and_then(|f| fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))).and_then(|t| {
            let mut c = motore::config(&dir)?;
            let (nf, np) = motore::importa(&mut c, &t)?;
            motore::salva_config(&dir, &c)?;
            println!("{}", tr!("Aggiunte {f} fonti e {p} parole.", f = nf, p = np));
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
/// Una volta al giorno guarda se c'è una versione nuova e, se gli aggiornamenti sono accesi, la installa e riparte.
fn servizio(dir: &Path) -> ! {
    println!("{}", tr!("Radar in servizio, dati in {dir}", dir = dir.display()));
    let mut prossimo_controllo = 0;
    loop {
        let cfg = motore::config(dir);
        if cfg.as_ref().is_ok_and(|c| c.aggiornamenti) && motore::adesso() >= prossimo_controllo {
            prossimo_controllo = motore::adesso() + 86_400;
            if let Ok(Some(n)) = aggiorna::controlla() {
                match aggiorna::installa(&n) {
                    Ok(p) => {
                        println!("{}", tr!("Aggiornato alla {v}: riparto.", v = n.numero));
                        aggiorna::riavvia(&p);
                    }
                    Err(e) => eprintln!("{}", tr!("Aggiornamento non riuscito: {e}", e = e)),
                }
            }
        }
        match motore::giro(dir, motore::carica(dir)) {
            Ok(st) => {
                let nuove = st.voci.values().filter(|v| v.visto == st.ultimo_giro.unwrap_or_default()).count();
                let rotte = st.fonti.values().filter(|s| s.errore.is_some()).count();
                println!("{}", tr!("Giro fatto: {nuove} notizie nuove, {falle} falle note, {rotte} fonti non rispondono.", nuove = nuove, falle = st.falle.len(), rotte = rotte));
                if let Some(e) = st.errore_webhook {
                    eprintln!("{e}");
                }
            }
            Err(e) => eprintln!("{}", tr!("Giro non riuscito: {e}", e = e)),

        }
        let ogni = cfg.map(|c| c.ogni()).unwrap_or(3600);
        std::thread::sleep(Duration::from_secs(ogni as u64));
    }
}

fn cartella() -> PathBuf {
    // il primo argomento libero è la cartella, ma non il file che segue --esporta o --importa
    let args: Vec<String> = env::args().skip(1).collect();
    let libero = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !matches!(args[i - 1].as_str(), "--esporta" | "--importa" | "--prova-mod"))).map(|(_, a)| a.clone());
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
