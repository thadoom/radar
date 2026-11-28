//! Motore del radar: legge le fonti di fonti.toml, controlla i lockfile contro OSV, tiene lo stato in stato.json.
//! Nessuna interfaccia qui: la finestra sta in main.rs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;
use std::{env, fs};

const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"), " (lettore di feed personale, poche richieste all'ora)");
pub const GIORNI_MEMORIA: i64 = 30;

/// Quello che l'utente sceglie di seguire. Parte vuoto: si riempie dalla finestra o a mano in fonti.toml.
#[derive(Deserialize, Serialize, Default, Clone)]
pub struct Config {
    /// Parole che rendono importante un post di una fonte con l'allerta accesa.
    #[serde(default, alias = "stack")]
    pub parole: Vec<String>,
    #[serde(default)]
    pub dipendenze: Vec<Dip>,
    #[serde(default)]
    pub fonte: Vec<Fonte>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Dip {
    pub nome: String,
    pub lockfile: String,
    /// Se c'è (es. "origin/main"), il lockfile si legge da quel ramo con git invece che dalla cartella di lavoro:
    /// conta quello che è in produzione, non il ramo su cui stai lavorando.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ramo: String,
}

/// Il lockfile come sta nel ramo indicato. Prima aggiorna il ramo remoto (fetch non tocca i file di lavoro).
fn da_git(lockfile: &str, ramo: &str) -> Result<String, String> {
    let p = Path::new(lockfile);
    let dir = p.parent().ok_or("percorso senza cartella")?;
    let file = p.file_name().and_then(|f| f.to_str()).ok_or("percorso senza file")?;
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
    let out = git(&["show", &format!("{ramo}:./{file}")]).map_err(|e| format!("git non trovato ({e})"))?;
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
    fs::write(dir.join("fonti.toml"), format!("# Fonti, parole e progetti di Radar. Si cambiano dalla finestra (Impostazioni) o qui a mano.\n\n{testo}"))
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
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(40))).build().into();
    let ora = adesso();
    // Al primo giro, e alla prima lettura di una fonte nuova, quello che c'è è arretrato: già letto e niente avvisi.
    let primo = !st.avviato;
    let mut urgenti: Vec<String> = vec![];

    for f in cfg.fonte.iter().filter(|f| f.attiva) {
        let nuova = primo || st.fonti.get(&f.nome).and_then(|s| s.ok).is_none();
        let salute = st.fonti.entry(f.nome.clone()).or_default();
        match leggi(&agent, f) {
            Ok(items) => {
                salute.ok = Some(ora);
                salute.errore = None;
                salute.voci = items.len();
                for it in items {
                    let testo = format!("{} {}", it.titolo, it.testo);
                    if (!f.solo_se.is_empty() && parole(&f.solo_se, &testo).is_empty()) || !parole(&f.escludi, &testo).is_empty() {
                        continue;
                    }
                    let chiave = format!("{}|{}", f.nome, it.id);
                    if st.voci.contains_key(&chiave) {
                        continue;
                    }
                    let tocca = parole(&cfg.parole, &testo);
                    let prio = priorita(f, !tocca.is_empty());
                    if !nuova && prio <= 1 {
                        urgenti.push(format!("[{}] {} {}", f.nome, it.titolo, it.link));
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
                        testo: it.testo,
                        letto: nuova,
                    });
                }
            }
            Err(e) => salute.errore = Some(e),
        }
    }

    let (falle, errori_dip) = dipendenze(&agent, &cfg);
    for f in &falle {
        let chiave = format!("{}|{}|{}", f.repo, f.pacchetto, f.id);
        if st.falle_viste.insert(chiave) && !primo && grave(&f.gravita) {
            urgenti.push(format!("[{}] {} {}: {} ({})", f.repo, f.pacchetto, f.versione, f.titolo, f.id));
        }
    }
    st.falle = falle;
    st.errori_dip = errori_dip;
    st.avviato = true;
    st.ultimo_giro = Some(ora);
    st.voci.retain(|_, v| ora - v.visto < GIORNI_MEMORIA * 86_400);
    salva(dir, &st)?;

    if let (false, Ok(url)) = (urgenti.is_empty(), env::var("RADAR_WEBHOOK")) {
        let mut testo = format!("Radar, da guardare subito ({}):\n{}", urgenti.len(), urgenti.join("\n"));
        testo.truncate(1900);
        let _ = agent.post(&url).send_json(json!({ "content": testo })); // un webhook che non risponde non deve fermare il giro
    }
    Ok(st)
}

/// KEV con una parola = urgente; allerta con una parola = importante; allerta senza = in secondo piano.
fn priorita(f: &Fonte, tocca: bool) -> u8 {
    match (f.allerta, f.tipo == "kev", tocca) {
        (true, true, true) => 0,
        (true, _, true) => 1,
        (true, _, false) => 3,
        _ => f.priorita,
    }
}

/// Parole della lista presenti nel testo come parole intere, senza badare alle maiuscole.
pub fn parole(lista: &[String], testo: &str) -> Vec<String> {
    let t = testo.to_lowercase();
    let confine = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    lista
        .iter()
        .filter(|p| {
            let p = p.to_lowercase();
            t.match_indices(&p).any(|(i, _)| confine(t[..i].chars().next_back()) && confine(t[i + p.len()..].chars().next()))
        })
        .cloned()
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
    let feed = feed_rs::parser::parse(&corpo[..]).map_err(|e| format!("feed non leggibile: {e}"))?;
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
    let v: Value = serde_json::from_slice(corpo).map_err(|e| format!("KEV non leggibile: {e}"))?;
    let da = (Utc::now() - chrono::Duration::days(GIORNI_MEMORIA)).format("%Y-%m-%d").to_string();
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    Ok(v["vulnerabilities"]
        .as_array()
        .ok_or("KEV senza vulnerabilities")?
        .iter()
        .filter(|x| s(x, "dateAdded") >= da)
        .map(|x| Item {
            id: s(x, "cveID"),
            titolo: format!("{} {} {}: {}", s(x, "cveID"), s(x, "vendorProject"), s(x, "product"), s(x, "vulnerabilityName")),
            link: format!("https://nvd.nist.gov/vuln/detail/{}", s(x, "cveID")),
            data: DateTime::parse_from_rfc3339(&format!("{}T00:00:00Z", s(x, "dateAdded"))).ok().map(|d| d.to_utc()),
            testo: format!("{} Azione: {}", s(x, "shortDescription"), s(x, "requiredAction")),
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
    let out = out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect()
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

fn dipendenze(agent: &ureq::Agent, cfg: &Config) -> (Vec<Falla>, Vec<String>) {
    let mut falle = vec![];
    let mut errori = vec![];
    let mut dettagli: HashMap<String, Value> = HashMap::new();
    for d in &cfg.dipendenze {
        let testo = if d.ramo.is_empty() { fs::read_to_string(&d.lockfile).map_err(|e| e.to_string()) } else { da_git(&d.lockfile, &d.ramo) };
        let testo = match testo {
            Ok(t) => t,
            Err(e) => {
                errori.push(format!("{}: {} non leggibile ({e})", d.nome, d.lockfile));
                continue;
            }
        };
        let pacchetti: Vec<_> = if d.lockfile.ends_with("pnpm-lock.yaml") { pnpm(&testo) } else { npm(&testo) }.into_iter().collect();
        if pacchetti.is_empty() {
            errori.push(format!("{}: nessun pacchetto trovato in {}", d.nome, d.lockfile));
            continue;
        }
        let cartella = Path::new(&d.lockfile).parent().map(|p| p.display().to_string()).unwrap_or_default();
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
                    errori.push(format!("{}: OSV non risponde ({e})", d.nome));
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
                format!(
                    "Nel repo {cartella} porta questi pacchetti almeno alla versione indicata: {}. Se sono dipendenze indirette usa overrides (pnpm.overrides o overrides di npm). Poi typecheck, test e build, e apri un PR. Non fare il merge.",
                    elenco.join(", ")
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
        assert_eq!(priorita(&c.fonte[0], true), 1);
        assert_eq!(priorita(&c.fonte[0], false), 3);
        assert_eq!(priorita(&Fonte::nuova("b", "https://y", "AI", false), true), 2);
    }

    #[test]
    fn data_futura_conta_da_quando_la_vedi() {
        let v = Voce { fonte: "f".into(), area: "s".into(), titolo: "t".into(), link: String::new(), data: Some("2999-01-01".into()), visto: 0, prio: 2, tocca: vec![], testo: String::new(), letto: false, rumore: false };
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
    fn html_pulito() {
        assert_eq!(pulisci("<p>Ciao &amp; <b>mondo</b></p>"), "Ciao & mondo");
    }
}
