//! Motore del radar: legge le fonti di fonti.toml, controlla i lockfile contro OSV, tiene lo stato in stato.json.
//! Nessuna interfaccia qui: la finestra sta in main.rs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;
use std::{env, fs};

use crate::avvisi::{Avviso, manda, riepilogo};

const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"), " (lettore di feed personale, poche richieste all'ora)");
pub const GIORNI_MEMORIA: i64 = 30;
const MAX_CODA: usize = 100;


/// Quello che l'utente sceglie di seguire. Parte vuoto: si riempie dalla finestra o a mano in fonti.toml.
#[derive(Deserialize, Serialize, Default, Clone)]
pub struct Config {
    /// Minuti tra un controllo e l'altro, a finestra aperta e con --servizio. 0 = 60.
    #[serde(default, skip_serializing_if = "zero")]
    pub ogni_minuti: u32,
    /// Dove mandare gli avvisi: webhook di Discord, Slack, ntfy o qualsiasi indirizzo che accetta JSON. RADAR_WEBHOOK vince.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub webhook: String,
    /// Cosa mandare al webhook: "urgente", "importante" (se vuoto) o "tutto".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub avvisa: String,
    /// Ora del riassunto quotidiano al webhook, "08:00". Vuoto = niente riassunto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub riassunto: String,
    /// Lingua dell'interfaccia e degli avvisi ("it", "en", ...). Vuoto = quella del sistema.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lingua: String,
    /// Ingrandimento della finestra (1.0 = normale). 0 = quello di partenza.
    #[serde(default, skip_serializing_if = "zero_f")]
    pub zoom: f32,
    /// false = non controllare se esce una versione nuova di Radar.
    #[serde(default = "vero", skip_serializing_if = "Clone::clone")]
    pub aggiornamenti: bool,
    /// Le mod accese, per nome della cartella in mod/. Partono tutte spente.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mod_accese: Vec<String>,
    /// Parole che rendono importante un post di una fonte con l'allerta accesa.
    #[serde(default, alias = "stack")]
    pub parole: Vec<String>,
    #[serde(default)]
    pub dipendenze: Vec<Dip>,
    #[serde(default)]
    pub fonte: Vec<Fonte>,
}

impl Config {
    /// Secondi tra un controllo e l'altro, mai meno di 5 minuti per non martellare le fonti.
    pub fn ogni(&self) -> i64 {
        if self.ogni_minuti == 0 { 3600 } else { i64::from(self.ogni_minuti.max(5)) * 60 }
    }

    /// Livello più basso che va al webhook: 0 urgente, 1 importante, 2 tutto.
    pub fn soglia(&self) -> u8 {
        match self.avvisa.as_str() {
            "urgente" => 0,
            "tutto" => 2,
            _ => 1,
        }
    }

    /// Ingrandimento da usare: quello scelto, o 1.15 (un po' più grande del normale, per leggere senza sforzo).
    pub fn zoom(&self) -> f32 {
        if self.zoom <= 0.0 { 1.15 } else { self.zoom.clamp(0.75, 2.0) }
    }

    /// L'ora del riassunto, se è scritta bene ("8:00" o "08:00").
    pub fn ora_riassunto(&self) -> Option<chrono::NaiveTime> {
        chrono::NaiveTime::parse_from_str(self.riassunto.trim(), "%H:%M").ok()
    }

    /// RADAR_WEBHOOK se c'è, altrimenti quello di fonti.toml.
    pub fn webhook(&self) -> Option<String> {
        env::var("RADAR_WEBHOOK").ok().filter(|u| !u.trim().is_empty()).or_else(|| Some(self.webhook.clone()).filter(|u| !u.trim().is_empty()))
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Dip {
    pub nome: String,
    /// Percorso del lockfile sul computer; per un progetto GitHub, il percorso dentro il repository.
    pub lockfile: String,
    /// "utente/progetto" se il progetto si legge da GitHub invece che dal computer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub github: String,
    /// Se c'è (es. "origin/main"), il lockfile si legge da quel ramo con git invece che dalla cartella di lavoro:
    /// conta quello che è in produzione, non il ramo su cui stai lavorando.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ramo: String,
}

/// Il lockfile come sta nel ramo indicato. Prima aggiorna il ramo remoto (fetch non tocca i file di lavoro).
fn da_git(lockfile: &str, ramo: &str) -> Result<String, String> {
    let p = Path::new(lockfile);
    let dir = p.parent().ok_or(tr!("percorso senza cartella"))?;
    let file = p.file_name().and_then(|f| f.to_str()).ok_or(tr!("percorso senza file"))?;
    let git = |args: &[&str]| {
        let mut c = std::process::Command::new("git");
        c.arg("-C").arg(dir).args(args).env("GIT_TERMINAL_PROMPT", "0");
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // niente finestra nera a ogni giro
        c.output()
    };
    if let Some((remoto, nome)) = ramo.split_once('/') {
        let _ = git(&["fetch", "--quiet", remoto, nome]); // offline va bene: si usa l'ultimo ramo scaricato
    }
    let out = git(&["show", &format!("{ramo}:./{file}")]).map_err(|e| tr!("git non trovato ({e})", e = e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Fonte {
    pub nome: String,
    pub url: String,
    #[serde(alias = "area")]
    pub sezione: String,
    /// Con l'allerta, i post che contengono una delle parole diventano importanti e gli altri vanno in secondo piano.
    #[serde(default, skip_serializing_if = "falso")]
    pub allerta: bool,
    #[serde(default = "due")]
    pub priorita: u8,
    #[serde(default = "feed")]
    pub tipo: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solo_se: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub escludi: Vec<String>,
    #[serde(default = "vero")]
    pub attiva: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nota: String,
}
fn due() -> u8 {
    2
}
fn feed() -> String {
    "feed".into()
}
fn vero() -> bool {
    true
}
fn falso(b: &bool) -> bool {
    !*b
}
fn zero(n: &u32) -> bool {
    *n == 0
}
fn zero_f(n: &f32) -> bool {
    *n == 0.0
}

impl Fonte {
    pub fn nuova(nome: &str, url: &str, sezione: &str, allerta: bool) -> Self {
        Fonte {
            nome: nome.into(),
            url: url.into(),
            sezione: sezione.into(),
            allerta,
            priorita: 2,
            tipo: if url.ends_with("known_exploited_vulnerabilities.json") { "kev".into() } else { "feed".into() },
            solo_se: vec![],
            escludi: vec![],
            attiva: true,
            nota: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Stato {
    pub avviato: bool,
    #[serde(default)]
    pub ultimo_giro: Option<i64>,
    pub voci: BTreeMap<String, Voce>,
    pub fonti: BTreeMap<String, Salute>,
    pub falle_viste: BTreeSet<String>,
    #[serde(default)]
    pub falle: Vec<Falla>,
    #[serde(default)]
    pub errori_dip: Vec<String>,
    /// L'ultimo invio al webhook non riuscito, da mostrare in Impostazioni.
    #[serde(default)]
    pub errore_webhook: Option<String>,
    /// Avvisi che il webhook non ha ancora accettato: si riprovano al giro dopo.
    #[serde(default)]
    pub da_mandare: Vec<Avviso>,
    /// Gli errori dei comandi delle mod all'ultimo controllo.
    #[serde(default)]
    pub errori_mod: Vec<String>,
    /// Giorno (AAAA-MM-GG, ora locale) dell'ultimo riassunto mandato.
    #[serde(default)]
    pub riassunto_del: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Voce {
    pub fonte: String,
    pub area: String, // la sezione della fonte
    pub titolo: String,
    pub link: String,
    pub data: Option<String>, // AAAA-MM-GG della fonte, se la dà
    pub visto: i64,           // quando l'abbiamo vista la prima volta (unix)
    pub prio: u8,
    pub tocca: Vec<String>,
    #[serde(default)]
    pub testo: String,
    #[serde(default)]
    pub letto: bool,
    /// Fonte con l'allerta ma nessuna delle parole: resta consultabile, fuori dalla prima pagina.
    #[serde(default)]
    pub rumore: bool,
    /// Perché pesa anche senza le tue parole: "sfruttata", "breaking", "fine supporto", "sicurezza", "disservizio".
    #[serde(default)]
    pub segnali: Vec<String>,
}

impl Voce {
    /// Data da mostrare e per ordinare: quella della fonte, altrimenti quando l'abbiamo vista.
    /// Le date future (manutenzioni programmate) contano dal giorno in cui le abbiamo viste.
    pub fn giorno(&self) -> String {
        match &self.data {
            Some(d) if *d <= giorno(adesso()) => d.clone(),
            _ => giorno(self.visto),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Salute {
    pub ok: Option<i64>,
    pub errore: Option<String>,
    pub voci: usize,
    /// Data del post più recente che il feed contiene: se è vecchia, la fonte risponde ma non pubblica più.
    #[serde(default)]
    pub ultima: Option<i64>,
}

/// Dopo quanti giorni senza post una fonte che risponde si considera ferma.
pub const GIORNI_FERMA: i64 = 60;

impl Salute {
    /// Giorni dall'ultimo post, se sono più di GIORNI_FERMA.
    pub fn ferma(&self) -> Option<i64> {
        let giorni = (adesso() - self.ultima?) / 86_400;
        (self.errore.is_none() && giorni > GIORNI_FERMA).then_some(giorni)
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Falla {
    pub repo: String,
    pub cartella: String,
    pub pacchetto: String,
    pub versione: String,
    pub id: String,
    pub alias: Vec<String>,
    pub gravita: String,
    pub fix: Option<String>,
    pub titolo: String,
}

struct Item {
    id: String,
    titolo: String,
    link: String,
    data: Option<DateTime<Utc>>,
    testo: String,
}

pub fn adesso() -> i64 {
    Utc::now().timestamp()
}

pub fn giorno(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// fonti.toml della cartella; se non c'è ancora, una configurazione vuota.
pub fn config(dir: &Path) -> Result<Config, String> {
    match fs::read_to_string(dir.join("fonti.toml")) {
        Ok(t) => toml::from_str(&t).map_err(|e| format!("fonti.toml: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("fonti.toml: {e}")),
    }
}

pub fn salva_config(dir: &Path, cfg: &Config) -> Result<(), String> {
    let testo = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(dir.join("fonti.toml"), format!("# {}\n\n{testo}", tr!("Fonti, parole e progetti di Radar. Si cambiano dalla finestra (Impostazioni) o qui a mano.")))
        .map_err(|e| format!("fonti.toml: {e}"))
}

pub fn carica(dir: &Path) -> Stato {
    fs::read_to_string(dir.join("stato.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn salva(dir: &Path, st: &Stato) -> Result<(), String> {
    // shortcut: niente lock tra finestra e attività pianificata; se girano insieme vince l'ultima scrittura
    fs::write(dir.join("stato.json"), serde_json::to_string(st).unwrap()).map_err(|e| format!("stato.json: {e}"))
}

pub fn grave(g: &str) -> bool {
    matches!(g, "CRITICAL" | "HIGH" | "?")
}

/// Un giro completo: fonti, falle, avvisi. Parte dallo stato che riceve (così i "letto" restano) e lo salva.
pub fn giro(dir: &Path, mut st: Stato) -> Result<Stato, String> {
    let cfg = config(dir)?;
    crate::moduli::imposta(dir, &cfg.mod_accese);
    riclassifica(&cfg, &mut st);
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(40))).build().into();
    let ora = adesso();
    // Al primo giro, e alla prima lettura di una fonte nuova, quello che c'è è arretrato: già letto e niente avvisi.
    let primo = !st.avviato;
    let soglia = cfg.soglia();
    let mut avvisi: Vec<Avviso> = vec![];

    for f in cfg.fonte.iter().filter(|f| f.attiva) {
        let nuova = primo || st.fonti.get(&f.nome).and_then(|s| s.ok).is_none();
        let salute = st.fonti.entry(f.nome.clone()).or_default();
        match leggi(&agent, f) {
            Ok(items) => {
                salute.ok = Some(ora);
                salute.errore = None;
                salute.voci = items.len();
                salute.ultima = items.iter().filter_map(|i| i.data).map(|d| d.timestamp()).max();
                for it in items {
                    let testo = format!("{} {}", it.titolo, it.testo);
                    if (!f.solo_se.is_empty() && parole(&f.solo_se, &testo).is_empty()) || !parole(&f.escludi, &testo).is_empty() {
                        continue;
                    }
                    // un articolo di più di 30 giorni fa (feed con tutto l'archivio) non si salva e non dà avvisi:
                    // tieni_recenti lo toglierebbe comunque, e al giro dopo tornerebbe "nuovo" a ogni controllo
                    if it.data.is_some_and(|d| ora - d.timestamp() > GIORNI_MEMORIA * 86_400) {
                        continue;
                    }
                    let chiave = format!("{}|{}", f.nome, it.id);
                    if st.voci.contains_key(&chiave) {
                        continue;
                    }
                    let (tocca, segnali, prio) = classifica(&cfg, f, &testo);
                    if !nuova && prio <= soglia {
                        avvisi.push(Avviso {
                            livello: prio,
                            titolo: it.titolo.clone(),
                            link: it.link.clone(),
                            fonte: f.nome.clone(),
                            perche: tocca.iter().cloned().chain(segnali.iter().map(|s| tr_segnale(s))).collect(),
                            testo: it.testo.clone(),
                        });
                    }
                    st.voci.insert(chiave, Voce {
                        fonte: f.nome.clone(),
                        area: f.sezione.clone(),
                        titolo: it.titolo,
                        link: it.link,
                        data: it.data.map(|d| d.format("%Y-%m-%d").to_string()),
                        visto: ora,
                        prio,
                        rumore: f.allerta && tocca.is_empty(),
                        tocca,
                        segnali,
                        testo: it.testo,
                        letto: nuova,
                    });
                }
            }
            Err(e) => salute.errore = Some(e),
        }
    }

    let (falle, errori_dip) = dipendenze(&agent, &cfg, crate::github::token(dir).as_deref());
    for f in &falle {
        let chiave = format!("{}|{}|{}", f.repo, f.pacchetto, f.id);
        let livello = match f.gravita.as_str() {
            "CRITICAL" => 0,
            g if grave(g) => 1,
            _ => 2,
        };
        if st.falle_viste.insert(chiave) && !primo && livello <= soglia {
            let mut perche = vec![tr!("gravità {g}", g = f.gravita.to_lowercase())];
            perche.extend(f.fix.as_ref().map(|x| tr!("aggiorna a {v}", v = x)));
            avvisi.push(Avviso {
                livello,
                titolo: format!("{} {}: {}", f.pacchetto, f.versione, f.titolo),
                link: format!("https://osv.dev/vulnerability/{}", f.id),
                fonte: f.repo.clone(),
                perche,
                testo: String::new(),
            });
        }
    }
    st.falle = falle;
    st.errori_dip = errori_dip;
    st.avviato = true;
    st.ultimo_giro = Some(ora);
    tieni_recenti(&mut st, ora);
    // Le mod sentono gli stessi avvisi del webhook, poi un riepilogo del controllo.
    st.errori_mod.clear();
    if !avvisi.is_empty() {
        st.errori_mod.extend(crate::moduli::evento("notizie", crate::moduli::json_avvisi(&avvisi)));
    }
    let nuove = st.voci.values().filter(|v| v.visto == ora).count();
    let rotte = st.fonti.values().filter(|s| s.errore.is_some()).count();
    st.errori_mod.extend(crate::moduli::evento("giro", json!({ "nuove": nuove, "falle": st.falle.len(), "fonti_rotte": rotte })));
    // Gli avvisi restano in coda finché il webhook non li accetta: Discord giù per un'ora non fa perdere niente.
    // Se un invio a più messaggi si ferma a metà, al giro dopo i primi possono arrivare due volte: meglio di perderli.
    if let Some(url) = cfg.webhook() {
        st.da_mandare.extend(avvisi);
        let tolti = st.da_mandare.len().saturating_sub(MAX_CODA);
        st.da_mandare.drain(..tolti); // webhook rotto da giorni: si tengono i più recenti
        if !st.da_mandare.is_empty() {
            st.da_mandare.sort_by_key(|a| a.livello);
            // un webhook che non risponde non ferma il giro: l'errore si vede in Impostazioni
            let titolo = format!("Radar: {}", riepilogo(&st.da_mandare));
            st.errore_webhook = manda(&agent, &url, &titolo, &st.da_mandare).err();
            if st.errore_webhook.is_none() {
                st.da_mandare.clear();
            }
        }
    }
    if let Some(alle) = cfg.ora_riassunto() {
        let adesso_qui = chrono::Local::now();
        let oggi = adesso_qui.format("%Y-%m-%d").to_string();
        if !primo && adesso_qui.time() >= alle && st.riassunto_del.as_deref() != Some(&oggi) {
            let (titolo, lista) = riassunto(&st, ora);
            let mut dati = crate::moduli::json_avvisi(&lista);
            dati["titolo"] = json!(titolo);
            st.errori_mod.extend(crate::moduli::evento("riassunto", dati));
            match cfg.webhook().map(|url| manda(&agent, &url, &titolo, &lista)) {
                Some(Err(e)) => st.errore_webhook = Some(e), // si riprova al giro dopo
                _ => st.riassunto_del = Some(oggi),
            }
        }
    }
    salva(dir, &st)?;
    Ok(st)
}

/// Tiene le notizie viste negli ultimi 30 giorni e scritte negli ultimi 30 giorni: alcuni feed (ipSpace.net)
/// contengono tutto il loro archivio, e senza la data dell'articolo mille post vecchi sembrerebbero di oggi.
fn tieni_recenti(st: &mut Stato, ora: i64) {
    let da = giorno(ora - GIORNI_MEMORIA * 86_400);
    st.voci.retain(|_, v| ora - v.visto < GIORNI_MEMORIA * 86_400 && v.data.as_ref().is_none_or(|d| *d >= da));
}

/// Il riassunto delle ultime 24 ore: una frase con i numeri e le cose che pesano ancora da leggere (al massimo 5).
pub fn riassunto(st: &Stato, ora: i64) -> (String, Vec<Avviso>) {
    let recenti: Vec<&Voce> = st.voci.values().filter(|v| ora - v.visto < 86_400 && !v.rumore).collect();
    // solo quelle ancora da leggere: le arretrate di una fonte nuova sono già lette e non devono gonfiare i numeri
    let importanti = recenti.iter().filter(|v| v.prio <= 1 && !v.letto).count();
    let da_leggere = recenti.iter().filter(|v| !v.letto).count();
    let gravi = st.falle.iter().filter(|f| grave(&f.gravita)).count();
    let mut lista: Vec<&&Voce> = recenti.iter().filter(|v| v.prio <= 1 && !v.letto).collect();
    lista.sort_by_key(|v| (v.prio, std::cmp::Reverse(v.visto)));
    let lista: Vec<Avviso> = lista
        .into_iter()
        .take(5)
        .map(|v| Avviso { livello: v.prio, titolo: v.titolo.clone(), link: v.link.clone(), fonte: v.fonte.clone(), perche: v.tocca.iter().chain(&v.segnali).map(|s| tr_segnale(s)).collect(), testo: v.testo.clone() })
        .collect();
    let mut titolo = match importanti {
        0 => tr!("Riassunto di oggi: niente di importante, {n} notizie da leggere", n = da_leggere),
        1 => tr!("Riassunto di oggi: 1 notizia importante, {n} da leggere", n = da_leggere),
        i => tr!("Riassunto di oggi: {i} notizie importanti, {n} da leggere", i = i, n = da_leggere),
    };
    if gravi > 0 {
        titolo.push_str(&tr!(", {g} falle gravi nei progetti", g = gravi));
    }
    (titolo, lista)
}

/// Il nome di un segnale nella lingua scelta (i segnali si salvano in italiano).
pub fn tr_segnale(s: &str) -> String {
    match s {
        "sfruttata" => tr!("sfruttata").into(),
        "breaking" => tr!("breaking").into(),
        "fine supporto" => tr!("fine supporto").into(),
        "sicurezza" => tr!("sicurezza").into(),
        "disservizio" => tr!("disservizio").into(),
        altro => altro.into(),
    }
}

/// Il lockfile di un progetto sul computer: il file stesso, o quello dentro la cartella indicata.
pub fn lockfile_locale(percorso: &str) -> Option<String> {
    let p = Path::new(percorso.trim().trim_matches('"'));
    let ok = |f: &Path| f.is_file() && f.file_name().is_some_and(|n| n == "package-lock.json" || n == "pnpm-lock.yaml");
    if ok(p) {
        return Some(p.display().to_string());
    }
    ["pnpm-lock.yaml", "package-lock.json"].iter().map(|n| p.join(n)).find(|f| ok(f)).map(|f| f.display().to_string())
}

/// Aggiunge un progetto sul computer da una cartella o dal lockfile. Torna il nome, o perché non si può.
pub fn aggiungi_locale(cfg: &mut Config, percorso: &str) -> Result<String, String> {
    let file = lockfile_locale(percorso).ok_or_else(|| tr!("In {p} non c'è un package-lock.json o pnpm-lock.yaml", p = percorso.trim()))?;
    // "D:/x/pnpm-lock.yaml" e "D:\x\pnpm-lock.yaml" sono lo stesso file
    let uguale = |a: &str| a.replace('\\', "/").eq_ignore_ascii_case(&file.replace('\\', "/"));
    if cfg.dipendenze.iter().any(|d| d.github.is_empty() && uguale(&d.lockfile)) {
        return Err(tr!("Questo progetto c'è già").into());
    }
    let cartella = Path::new(&file).parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| file.clone());
    cfg.dipendenze.push(Dip { nome: cartella.clone(), lockfile: file, github: String::new(), ramo: String::new() });
    Ok(cartella)
}

/// Le tue parole trovate, i segnali e il livello di un testo di quella fonte.
fn classifica(cfg: &Config, f: &Fonte, testo: &str) -> (Vec<String>, Vec<String>, u8) {
    let tocca = parole(&cfg.parole, testo);
    let mut segnali = segnali(testo);
    if f.tipo == "kev" && !segnali.iter().any(|s| s == "sfruttata") {
        segnali.insert(0, "sfruttata".into()); // il catalogo KEV elenca solo falle già sfruttate
    }
    let dalle_mod = crate::moduli::segnali(testo);
    for s in &dalle_mod {
        if !segnali.contains(&s.nome) {
            segnali.push(s.nome.clone());
        }
    }
    let prio = alza_con_mod(priorita(f, !tocca.is_empty(), &segnali), !tocca.is_empty(), &dalle_mod);
    (tocca, segnali, prio)
}

/// Un segnale di una mod con un livello lo impone come minimo: sempre se la notizia ha una tua parola,
/// anche senza se la mod lo chiede (anche_senza_parole).
fn alza_con_mod(prio: u8, tocca: bool, segnali: &[crate::moduli::Segnale]) -> u8 {
    segnali.iter().filter(|s| tocca || s.anche_senza_parole).filter_map(|s| s.livello()).fold(prio, u8::min)
}

/// Rifà livello, parole e sezione delle notizie già salvate con la configurazione di adesso:
/// una parola aggiunta oggi vale anche per quello che è arrivato ieri. Non tocca "letto" e non manda avvisi.
pub fn riclassifica(cfg: &Config, st: &mut Stato) {
    for v in st.voci.values_mut() {
        let Some(f) = cfg.fonte.iter().find(|f| f.nome == v.fonte) else { continue };
        let (tocca, segnali, prio) = classifica(cfg, f, &format!("{} {}", v.titolo, v.testo));
        v.rumore = f.allerta && tocca.is_empty();
        v.area = f.sezione.clone();
        (v.tocca, v.segnali, v.prio) = (tocca, segnali, prio);
    }
}

/// Fonti e parole da passare a qualcun altro. Niente webhook (è un segreto) e niente progetti (sono percorsi di questo computer).
#[derive(Serialize, Deserialize)]
pub struct Pacco {
    pub radar: u32,
    #[serde(default)]
    pub parole: Vec<String>,
    #[serde(default)]
    pub fonti: Vec<Fonte>,
}

pub fn esporta(cfg: &Config) -> String {
    serde_json::to_string_pretty(&Pacco { radar: 1, parole: cfg.parole.clone(), fonti: cfg.fonte.clone() }).unwrap()
}

/// Aggiunge a cfg le fonti (per indirizzo) e le parole che non ha già. Accetta il JSON di esporta o un fonti.toml.
/// Torna quante fonti e quante parole ha aggiunto.
pub fn importa(cfg: &mut Config, testo: &str) -> Result<(usize, usize), String> {
    let pacco = match serde_json::from_str::<Pacco>(testo) {
        Ok(p) => p,
        Err(e_json) => match toml::from_str::<Config>(testo) {
            Ok(c) if !c.fonte.is_empty() || !c.parole.is_empty() => Pacco { radar: 1, parole: c.parole, fonti: c.fonte },
            _ => return Err(tr!("non è una configurazione di Radar ({e})", e = e_json)),
        },
    };
    Ok(unisci(cfg, pacco.fonti, pacco.parole))
}

/// Aggiunge le fonti (per indirizzo) e le parole che cfg non ha già. Torna quante fonti e quante parole.
pub fn unisci(cfg: &mut Config, nuove_fonti: Vec<Fonte>, nuove_parole: Vec<String>) -> (usize, usize) {
    let mut fonti = 0;
    for mut f in nuove_fonti {
        if f.url.trim().is_empty() || cfg.fonte.iter().any(|x| x.url == f.url) {
            continue;
        }
        while cfg.fonte.iter().any(|x| x.nome == f.nome) {
            f.nome.push_str(" (2)"); // il nome fa da chiave delle notizie: due fonti diverse non possono averlo uguale
        }
        cfg.fonte.push(f);
        fonti += 1;
    }
    let mut parole = 0;
    for p in nuove_parole {
        if !p.trim().is_empty() && !cfg.parole.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
            cfg.parole.push(p);
            parole += 1;
        }
    }
    (fonti, parole)
}

/// 0 urgente: una tua parola in una falla già sfruttata (KEV, zero-day).
/// 1 importante: una tua parola in una fonte con l'allerta, o insieme a un segnale (breaking, fine supporto, sicurezza...).
/// 3 in secondo piano: fonte con l'allerta senza le tue parole. Il resto vale la priorità della fonte (2, normale).
fn priorita(f: &Fonte, tocca: bool, segnali: &[String]) -> u8 {
    let sfruttata = segnali.iter().any(|s| s == "sfruttata");
    match (tocca, f.allerta) {
        (true, _) if sfruttata => 0,
        (true, true) => 1,
        (true, false) if !segnali.is_empty() => 1,
        (false, true) => 3,
        _ => f.priorita,
    }
}

/// Frasi che rendono una notizia più pesante anche se non le hai scelte tu. Parole intere, in inglese e in italiano.
const SEGNALI: [(&str, &[&str]); 5] = [
    ("sfruttata", &["actively exploited", "exploited in the wild", "zero-day", "0-day", "sfruttata attivamente"]),
    ("breaking", &["breaking change", "breaking changes"]),
    ("fine supporto", &["end of life", "end-of-life", "eol", "deprecated", "deprecation", "fine supporto"]),
    ("sicurezza", &["security", "vulnerability", "vulnerabilities", "cve", "sicurezza", "vulnerabilità"]),
    ("disservizio", &["outage", "incident", "degraded performance", "disservizio"]),
];

pub fn segnali(testo: &str) -> Vec<String> {
    SEGNALI.iter().filter(|(_, frasi)| !parole(frasi, testo).is_empty()).map(|(nome, _)| nome.to_string()).collect()
}

/// Parole della lista presenti nel testo come parole intere, senza badare alle maiuscole.
pub fn parole<S: AsRef<str>>(lista: &[S], testo: &str) -> Vec<String> {
    let t = testo.to_lowercase();
    let confine = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    lista
        .iter()
        .filter(|p| {
            let p = p.as_ref().to_lowercase();
            t.match_indices(&p).any(|(i, _)| confine(t[..i].chars().next_back()) && confine(t[i + p.len()..].chars().next()))
        })
        .map(|p| p.as_ref().to_string())
        .collect()
}

fn scarica(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let mut r = agent.get(url).header("User-Agent", UA).call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(30 << 20).read_to_vec().map_err(|e| e.to_string())
}

fn leggi(agent: &ureq::Agent, f: &Fonte) -> Result<Vec<Item>, String> {
    let corpo = scarica(agent, &f.url)?;
    if f.tipo == "kev" {
        return kev(&corpo);
    }
    let feed = feed_rs::parser::parse(&corpo[..]).map_err(|e| tr!("feed non leggibile: {e}", e = e))?;
    Ok(feed
        .entries
        .into_iter()
        .map(|e| Item {
            titolo: e.title.map(|t| pulisci(&t.content)).unwrap_or_default(),
            // Blogger mette per primo il link ai commenti: serve quello "alternate" (la pagina vera)
            link: e.links.iter().find(|l| l.rel.as_deref().is_none_or(|r| r == "alternate")).or(e.links.first()).map(|l| l.href.clone()).unwrap_or_default(),
            data: e.published.or(e.updated),
            testo: pulisci(&e.summary.map(|s| s.content).or(e.content.and_then(|c| c.body)).unwrap_or_default()),
            id: e.id,
        })
        .collect())
}

/// Catalogo CISA KEV: solo le voci aggiunte negli ultimi 30 giorni.
fn kev(corpo: &[u8]) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_slice(corpo).map_err(|e| tr!("KEV non leggibile: {e}", e = e))?;
    let da = (Utc::now() - chrono::Duration::days(GIORNI_MEMORIA)).format("%Y-%m-%d").to_string();
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    Ok(v["vulnerabilities"]
        .as_array()
        .ok_or(tr!("KEV senza vulnerabilities"))?
        .iter()
        .filter(|x| s(x, "dateAdded") >= da)
        .map(|x| Item {
            id: s(x, "cveID"),
            titolo: format!("{} {} {}: {}", s(x, "cveID"), s(x, "vendorProject"), s(x, "product"), s(x, "vulnerabilityName")),
            link: format!("https://nvd.nist.gov/vuln/detail/{}", s(x, "cveID")),
            data: DateTime::parse_from_rfc3339(&format!("{}T00:00:00Z", s(x, "dateAdded"))).ok().map(|d| d.to_utc()),
            testo: format!("{} {} {}", s(x, "shortDescription"), tr!("Azione:"), s(x, "requiredAction")),
        })
        .collect())
}

/// Toglie i tag HTML e gli spazi doppi, taglia a 400 caratteri.
fn pulisci(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    let out = entita(&out);
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect()
}

/// Entità HTML in caratteri: le più comuni per nome, tutte quelle numeriche (&#8217; &#x2019;). Le altre restano come sono.
fn entita(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('&') {
        out.push_str(&resto[..i]);
        resto = &resto[i..];
        // il ';' entro 12 caratteri (non byte: dopo '&' può esserci "日本", e tagliare a metà carattere manda in crash)
        let fine = resto.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let c = fine.and_then(|f| match &resto[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "hellip" => Some('…'),
            "ndash" | "mdash" => Some('-'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        });
        match (c, fine) {
            (Some(c), Some(f)) => {
                out.push(c);
                resto = &resto[f + 1..];
            }
            _ => {
                out.push('&');
                resto = &resto[1..];
            }
        }
    }
    out.push_str(resto);
    out
}

// ---------- dipendenze e OSV ----------

/// pnpm-lock.yaml (v9): le chiavi a due spazi sotto "packages:" sono nome@versione(peer...).
fn pnpm(t: &str) -> BTreeSet<(String, String)> {
    let mut dentro = false;
    let mut out = BTreeSet::new();
    for riga in t.lines() {
        if !riga.starts_with(' ') && !riga.is_empty() {
            dentro = riga == "packages:";
            continue;
        }
        if !dentro || !riga.starts_with("  ") || riga.starts_with("   ") {
            continue;
        }
        let k = riga.trim().trim_end_matches(':').trim_matches('\'');
        let k = k.split('(').next().unwrap_or(k);
        if let Some(at) = k.rfind('@').filter(|&i| i > 0) {
            let v = &k[at + 1..];
            if v.starts_with(|c: char| c.is_ascii_digit()) {
                out.insert((k[..at].to_string(), v.to_string()));
            }
        }
    }
    out
}

/// package-lock.json (v2/v3): "node_modules/a/node_modules/b": { "version": ... }
fn npm(t: &str) -> BTreeSet<(String, String)> {
    let v: Value = serde_json::from_str(t).unwrap_or_default();
    let mut out = BTreeSet::new();
    if let Some(p) = v["packages"].as_object() {
        for (k, x) in p {
            if let (Some(nome), Some(ver)) = (k.rsplit("node_modules/").next().filter(|_| k.contains("node_modules/")), x["version"].as_str()) {
                out.insert((nome.to_string(), ver.to_string()));
            }
        }
    }
    out
}

fn dipendenze(agent: &ureq::Agent, cfg: &Config, token: Option<&str>) -> (Vec<Falla>, Vec<String>) {
    let mut falle = vec![];
    let mut errori = vec![];
    let mut dettagli: HashMap<String, Value> = HashMap::new();
    for d in &cfg.dipendenze {
        let testo = match (d.github.is_empty(), token) {
            (false, Some(t)) => crate::github::leggi_lockfile(t, &d.github, &d.lockfile, &d.ramo),
            (false, None) => Err(tr!("GitHub non è collegato").to_string()),
            (true, _) if d.ramo.is_empty() => fs::read_to_string(&d.lockfile).map_err(|e| e.to_string()),
            (true, _) => da_git(&d.lockfile, &d.ramo),
        };
        let testo = match testo {
            Ok(t) => t,
            Err(e) => {
                errori.push(tr!("{nome}: {file} non leggibile ({e})", nome = d.nome, file = d.lockfile, e = e));
                continue;
            }
        };
        let pacchetti: Vec<_> = if d.lockfile.ends_with("pnpm-lock.yaml") { pnpm(&testo) } else { npm(&testo) }.into_iter().collect();
        if pacchetti.is_empty() {
            errori.push(tr!("{nome}: nessun pacchetto trovato in {file}", nome = d.nome, file = d.lockfile));
            continue;
        }
        let cartella = if d.github.is_empty() { Path::new(&d.lockfile).parent().map(|p| p.display().to_string()).unwrap_or_default() } else { format!("github.com/{}", d.github) };
        for blocco in pacchetti.chunks(500) {
            let q: Vec<Value> = blocco.iter().map(|(n, v)| json!({"package": {"name": n, "ecosystem": "npm"}, "version": v})).collect();
            let risposta: Result<Value, String> = agent
                .post("https://api.osv.dev/v1/querybatch")
                .header("User-Agent", UA)
                .send_json(json!({ "queries": q }))
                .and_then(|mut r| r.body_mut().read_json())
                .map_err(|e| e.to_string());
            let risposta = match risposta {
                Ok(r) => r,
                Err(e) => {
                    errori.push(tr!("{nome}: OSV non risponde ({e})", nome = d.nome, e = e));
                    break;
                }
            };
            for (i, r) in risposta["results"].as_array().into_iter().flatten().enumerate() {
                let (nome, ver) = &blocco[i];
                for v in r["vulns"].as_array().into_iter().flatten() {
                    let id = v["id"].as_str().unwrap_or_default().to_string();
                    if !dettagli.contains_key(&id) {
                        let det = agent
                            .get(&format!("https://api.osv.dev/v1/vulns/{id}"))
                            .header("User-Agent", UA)
                            .call()
                            .and_then(|mut r| r.body_mut().read_json::<Value>())
                            .unwrap_or_default();
                        dettagli.insert(id.clone(), det);
                    }
                    let det = &dettagli[&id];
                    if !det["withdrawn"].is_null() {
                        continue;
                    }
                    falle.push(Falla {
                        repo: d.nome.clone(),
                        cartella: cartella.clone(),
                        pacchetto: nome.clone(),
                        versione: ver.clone(),
                        alias: det["aliases"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect(),
                        gravita: det["database_specific"]["severity"].as_str().map(|s| s.to_uppercase()).unwrap_or("?".into()),
                        fix: correzione(det, nome, ver),
                        titolo: det["summary"].as_str().unwrap_or("senza titolo").to_string(),
                        id,
                    });
                }
            }
        }
    }
    let ordine = |g: &str| ["CRITICAL", "HIGH", "?", "MODERATE", "MEDIUM", "LOW"].iter().position(|x| *x == g).unwrap_or(9);
    falle.sort_by(|a, b| ordine(&a.gravita).cmp(&ordine(&b.gravita)).then(a.pacchetto.cmp(&b.pacchetto)));
    (falle, errori)
}

/// La versione più bassa che corregge la falla ed è più alta di quella installata.
fn correzione(det: &Value, nome: &str, attuale: &str) -> Option<String> {
    det["affected"]
        .as_array()?
        .iter()
        .filter(|a| a["package"]["name"] == nome)
        .flat_map(|a| a["ranges"].as_array().into_iter().flatten())
        .flat_map(|r| r["events"].as_array().into_iter().flatten())
        .filter_map(|e| e["fixed"].as_str())
        .filter(|f| versione(f) > versione(attuale))
        .min_by_key(|f| versione(f))
        .map(String::from)
}

/// "1.2.10-beta.1" -> [1, 2, 10]: basta per confrontare versioni npm normali.
pub fn versione(v: &str) -> Vec<u64> {
    v.split(['-', '+']).next().unwrap_or(v).split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Per ogni progetto con falle correggibili, il testo da incollare in Claude Code.
pub fn testi_correzione(falle: &[Falla]) -> Vec<(String, String)> {
    let mut per_repo: BTreeMap<&str, (String, BTreeMap<&str, &str>)> = BTreeMap::new();
    for f in falle.iter().filter(|f| f.fix.is_some()) {
        let e = per_repo.entry(&f.repo).or_insert((f.cartella.clone(), BTreeMap::new()));
        let fix = f.fix.as_deref().unwrap();
        let prima = e.1.entry(&f.pacchetto).or_insert(fix);
        if versione(fix) > versione(prima) {
            *prima = fix; // serve la più alta tra le correzioni dello stesso pacchetto
        }
    }
    per_repo
        .into_iter()
        .map(|(repo, (cartella, pacchetti))| {
            let elenco: Vec<String> = pacchetti.iter().map(|(p, v)| format!("{p} >= {v}")).collect();
            (
                repo.to_string(),
                tr!(
                    "Nel repo {cartella} porta questi pacchetti almeno alla versione indicata: {elenco}. Se sono dipendenze indirette usa overrides (pnpm.overrides o overrides di npm). Poi typecheck, test e build, e apri un PR. Non fare il merge.",
                    cartella = cartella,
                    elenco = elenco.join(", ")
                ),

            )
        })
        .collect()
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn parole_intere() {
        let l = vec!["nginx".to_string(), "react".to_string(), "linux kernel".to_string()];
        assert_eq!(parole(&l, "DSA-1 nginx - security update"), vec!["nginx"]);
        assert!(parole(&l, "reactive streams e nginxproxy").is_empty());
        assert_eq!(parole(&l, "Several bugs in the Linux kernel."), vec!["linux kernel"]);
    }

    #[test]
    fn lockfile_pnpm() {
        let t = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    x: 1\n\npackages:\n\n  '@babel/core@7.24.0':\n    resolution: {}\n\n  next@15.1.0(react@19.0.0):\n    resolution: {}\n\n  foo@link:../foo:\n    x: 1\n\nsnapshots:\n\n  bar@1.0.0:\n    x: 1\n";
        let p = pnpm(t);
        assert!(p.contains(&("@babel/core".into(), "7.24.0".into())));
        assert!(p.contains(&("next".into(), "15.1.0".into())));
        assert_eq!(p.len(), 2, "snapshots e link non devono entrare: {p:?}");
    }

    #[test]
    fn lockfile_npm() {
        let t = r#"{"packages":{"":{"version":"1.0.0"},"node_modules/next":{"version":"15.1.0"},"node_modules/a/node_modules/@x/y":{"version":"2.0.0"}}}"#;
        let p = npm(t);
        assert_eq!(p.len(), 2);
        assert!(p.contains(&("@x/y".into(), "2.0.0".into())));
    }

    #[test]
    fn config_vecchia_e_nuova() {
        let c: Config = toml::from_str("stack = [\"nginx\"]\n[[fonte]]\nnome = \"a\"\nurl = \"https://x\"\narea = \"Sicurezza\"\nallerta = true\n").unwrap();
        assert_eq!((c.parole.len(), c.fonte[0].sezione.as_str(), c.fonte[0].allerta), (1, "Sicurezza", true));
        let di_nuovo: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        assert_eq!(di_nuovo.fonte[0].nome, "a");
        assert!(toml::from_str::<Config>("").unwrap().fonte.is_empty());
        assert_eq!(priorita(&c.fonte[0], true, &[]), 1);
        assert_eq!(priorita(&c.fonte[0], false, &[]), 3);
        assert_eq!(priorita(&Fonte::nuova("b", "https://y", "AI", false), true, &[]), 2);
        assert_eq!((c.ogni(), c.soglia()), (3600, 1));
    }

    #[test]
    fn data_futura_conta_da_quando_la_vedi() {
        let v = Voce { fonte: "f".into(), area: "s".into(), titolo: "t".into(), link: String::new(), data: Some("2999-01-01".into()), visto: 0, prio: 2, tocca: vec![], testo: String::new(), letto: false, rumore: false, segnali: vec![] };
        assert_eq!(v.giorno(), "1970-01-01");
    }

    #[test]
    fn versione_corretta() {
        let det = json!({"affected":[{"package":{"name":"next"},"ranges":[{"events":[{"introduced":"0"},{"fixed":"14.2.30"},{"introduced":"15.0.0"},{"fixed":"15.1.8"}]}]}]});
        assert_eq!(correzione(&det, "next", "15.1.0").as_deref(), Some("15.1.8"));
        assert!(versione("1.2.10") > versione("1.2.9"));
    }

    #[test]
    fn testo_per_claude_prende_la_versione_piu_alta() {
        let f = |fix: &str| Falla {
            repo: "sito".into(),
            cartella: "D:/sito".into(),
            pacchetto: "postcss".into(),
            versione: "8.4.31".into(),
            id: "x".into(),
            alias: vec![],
            gravita: "HIGH".into(),
            fix: Some(fix.into()),
            titolo: "t".into(),
        };
        let t = testi_correzione(&[f("8.5.12"), f("8.5.23"), f("8.5.18")]);
        assert_eq!(t.len(), 1);
        assert!(t[0].1.contains("postcss >= 8.5.23"), "{}", t[0].1);
    }

    #[test]
    fn segnali_alzano_il_livello() {
        let s = segnali("nginx: Breaking changes in 2.0, and CVE-2026-1234 is actively exploited");
        assert_eq!(s, vec!["sfruttata", "breaking", "sicurezza"]);
        assert!(segnali("Il nuovo logo è bellissimo").is_empty());
        let normale = Fonte::nuova("b", "https://y", "Strumenti", false);
        assert_eq!(priorita(&normale, true, &s), 0, "tua parola + sfruttata = urgente");
        assert_eq!(priorita(&normale, true, &["breaking".into()]), 1, "tua parola + breaking = importante");
        assert_eq!(priorita(&normale, false, &s), 2, "senza le tue parole resta normale");
    }

    #[test]
    fn esporta_e_importa_senza_doppioni() {
        let mut a = Config { parole: vec!["nginx".into()], ..Default::default() };
        a.fonte.push(Fonte::nuova("Blog", "https://a/feed", "Notizie", false));
        a.webhook = "https://segreto".into();
        let json = esporta(&a);
        assert!(!json.contains("segreto"), "il webhook non deve uscire");
        let mut b = Config { parole: vec!["NGINX".into(), "redis".into()], ..Default::default() };
        b.fonte.push(Fonte::nuova("Blog", "https://b/feed", "Altro", false));
        assert_eq!(importa(&mut b, &json), Ok((1, 0)));
        assert_eq!(b.fonte[1].nome, "Blog (2)");
        assert_eq!(importa(&mut b, &json), Ok((0, 0)), "la seconda volta non aggiunge niente");
        assert_eq!(importa(&mut b, "parole = [\"caddy\"]
"), Ok((0, 1)), "va bene anche un fonti.toml");
        assert!(importa(&mut b, "ciao").is_err());
    }

    #[test]
    fn riclassifica_le_notizie_vecchie() {
        let mut cfg = Config { parole: vec!["nginx".into()], ..Default::default() };
        cfg.fonte.push(Fonte::nuova("f", "https://x", "Sicurezza", true));
        let mut st = Stato::default();
        st.voci.insert("f|1".into(), Voce { fonte: "f".into(), area: "vecchia".into(), titolo: "nginx security fix".into(), link: String::new(), data: None, visto: 0, prio: 2, tocca: vec![], testo: String::new(), letto: true, rumore: false, segnali: vec![] });
        riclassifica(&cfg, &mut st);
        let v = &st.voci["f|1"];
        assert_eq!((v.prio, v.area.as_str(), v.letto, v.tocca.len()), (1, "Sicurezza", true, 1));
    }

    #[test]
    fn avvisi_restano_in_coda_se_il_webhook_non_risponde() {
        let dir = env::temp_dir().join(format!("radar-test-coda-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("fonti.toml"), "webhook = \"http://127.0.0.1:9/chiuso\"\n").unwrap(); // porta 9: nessuno risponde
        let mut st = Stato { avviato: true, ..Default::default() };
        st.da_mandare.push(Avviso { livello: 0, titolo: "t".into(), link: String::new(), fonte: "f".into(), perche: vec![], testo: String::new() });
        let st = giro(&dir, st).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(st.errore_webhook.is_some());
        assert_eq!(st.da_mandare.len(), 1, "l'avviso non mandato si riprova al giro dopo");
    }

    #[test]
    fn riassunto_e_fonti_ferme() {
        let ora = adesso();
        let voce = |prio: u8, letto: bool, visto: i64| Voce { fonte: "f".into(), area: "s".into(), titolo: format!("t{prio}{letto}"), link: String::new(), data: None, visto, prio, tocca: vec![], testo: String::new(), letto, rumore: false, segnali: vec!["sicurezza".into()] };
        let mut st = Stato::default();
        st.voci.insert("a".into(), voce(1, false, ora - 3600));
        st.voci.insert("b".into(), voce(1, true, ora - 3600)); // importante ma già letta: conta, non va in lista
        st.voci.insert("c".into(), voce(2, false, ora - 3600));
        st.voci.insert("d".into(), voce(0, false, ora - 3 * 86_400)); // di tre giorni fa: fuori dal riassunto
        let (titolo, lista) = riassunto(&st, ora);
        assert_eq!(titolo, "Riassunto di oggi: 1 notizia importante, 2 da leggere");
        assert_eq!(lista.len(), 1);
        let ferma = Salute { ok: Some(ora), errore: None, voci: 3, ultima: Some(ora - 100 * 86_400) };
        assert_eq!(ferma.ferma(), Some(100));
        assert_eq!(Salute { ultima: Some(ora - 86_400), ..ferma.clone() }.ferma(), None);
        assert_eq!(Salute { errore: Some("x".into()), ..ferma }.ferma(), None, "una fonte rotta non è ferma: è rotta");
    }

    #[test]
    fn progetto_locale_da_cartella_o_file() {
        let dir = env::temp_dir().join(format!("radar-test-lock-{}", std::process::id()));
        fs::create_dir_all(dir.join("sito")).unwrap();
        fs::write(dir.join("sito").join("pnpm-lock.yaml"), "lockfileVersion: '9.0'").unwrap();
        let cartella = dir.join("sito").display().to_string();
        let file = lockfile_locale(&cartella).expect("dalla cartella trova il lockfile");
        assert!(file.ends_with("pnpm-lock.yaml"));
        assert_eq!(lockfile_locale(&file).as_deref(), Some(file.as_str()), "anche il file stesso va bene");
        assert_eq!(lockfile_locale(&format!("\"{cartella}\"")), Some(file.clone()), "le virgolette di Esplora risorse si tolgono");
        assert!(lockfile_locale(&dir.display().to_string()).is_none(), "una cartella senza lockfile non è un progetto");
        let mut cfg = Config::default();
        assert_eq!(aggiungi_locale(&mut cfg, &cartella).as_deref(), Ok("sito"));
        let con_barre = file.replace('\\', "/").to_uppercase();
        assert!(aggiungi_locale(&mut cfg, &con_barre).is_err(), "stesso file scritto con / e maiuscole: niente doppione");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn segnali_delle_mod() {
        let s = |livello: &str, senza: bool| crate::moduli::Segnale { nome: "ransomware".into(), frasi: vec![], livello: livello.into(), anche_senza_parole: senza };
        assert_eq!(alza_con_mod(2, true, &[s("urgente", false)]), 0, "con una tua parola il segnale urgente vale");
        assert_eq!(alza_con_mod(2, false, &[s("urgente", false)]), 2, "senza le tue parole no, se la mod non lo chiede");
        assert_eq!(alza_con_mod(3, false, &[s("importante", true)]), 1, "anche_senza_parole alza comunque");
        assert_eq!(alza_con_mod(0, true, &[s("importante", false)]), 0, "un segnale non abbassa mai il livello");
        assert_eq!(alza_con_mod(2, true, &[s("", false)]), 2, "senza livello è solo un'etichetta");
    }

    #[test]
    fn notizie_vecchie_di_un_archivio_non_restano() {
        let ora = adesso();
        let voce = |data: Option<String>, visto: i64| Voce { fonte: "f".into(), area: "s".into(), titolo: "t".into(), link: String::new(), data, visto, prio: 2, tocca: vec![], testo: String::new(), letto: true, rumore: false, segnali: vec![] };
        let mut st = Stato::default();
        st.voci.insert("vecchia".into(), voce(Some("2019-03-01".into()), ora)); // vista oggi, scritta nel 2019
        st.voci.insert("nuova".into(), voce(Some(giorno(ora - 86_400)), ora));
        st.voci.insert("senza data".into(), voce(None, ora));
        st.voci.insert("vista tempo fa".into(), voce(None, ora - 40 * 86_400));
        tieni_recenti(&mut st, ora);
        let mut rimaste: Vec<&str> = st.voci.keys().map(String::as_str).collect();
        rimaste.sort();
        assert_eq!(rimaste, vec!["nuova", "senza data"]);
    }

    #[test]
    fn html_pulito() {


        assert_eq!(pulisci("<p>Ciao &amp; <b>mondo</b></p>"), "Ciao & mondo");
        assert_eq!(entita("A &日本語のテキスト; & é&;"), "A &日本語のテキスト; & é&;", "caratteri di più byte dopo & non devono mandare in crash");
        assert_eq!(pulisci("Microsoft&#8217;s &#x2019;e&hellip; A&B &amp;amp; &unknown;"), "Microsoft’s ’e… A&B &amp; &unknown;");
    }
}
