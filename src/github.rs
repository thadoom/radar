//! Progetti da GitHub: l'elenco dei tuoi repository e i loro lockfile letti dall'API, senza clonarli.
//! Il token si prende da `gh auth token` (GitHub CLI già collegata) o si incolla; sta in github.token nella
//! cartella dei dati, separato da fonti.toml così non esce mai con l'esportazione. GITHUB_TOKEN vince sul file.

use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const API: &str = "https://api.github.com";
const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"));
/// Dove cercare il lockfile in un repository: prima la radice, poi le cartelle più comuni dei monorepo.
const CANDIDATI: [&str; 6] = ["pnpm-lock.yaml", "package-lock.json", "app/pnpm-lock.yaml", "app/package-lock.json", "web/pnpm-lock.yaml", "web/package-lock.json"];

#[derive(Clone)]
pub struct Repo {
    pub nome: String, // "utente/progetto"
    pub privato: bool,
    pub ramo: String,
    pub aggiornato: String, // AAAA-MM-GG dell'ultimo push
    pub linguaggio: String,  // quello principale secondo GitHub, vuoto se non c'è
    pub descrizione: String,
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(40))).build().into()
}

fn get(token: &str, url: &str, grezzo: bool) -> Result<ureq::http::Response<ureq::Body>, String> {
    agente()
        .get(url)
        .header("User-Agent", UA)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", if grezzo { "application/vnd.github.raw" } else { "application/vnd.github+json" })
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401) => tr!("GitHub rifiuta il token: è scaduto o sbagliato").to_string(),
            ureq::Error::StatusCode(403) => tr!("GitHub nega l'accesso: al token manca il permesso di leggere i contenuti").to_string(),
            ureq::Error::StatusCode(404) => tr!("non trovato su GitHub").to_string(),
            e => e.to_string(),
        })
}

/// Il token da usare: GITHUB_TOKEN, altrimenti quello salvato.
pub fn token(dir: &Path) -> Option<String> {
    std::env::var("GITHUB_TOKEN").ok().or_else(|| std::fs::read_to_string(dir.join("github.token")).ok()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn salva_token(dir: &Path, t: &str) -> Result<(), String> {
    std::fs::write(dir.join("github.token"), t.trim()).map_err(|e| e.to_string())
}

pub fn togli_token(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("github.token"));
}

/// Il token della GitHub CLI, se è installata e collegata.
pub fn da_cli() -> Option<String> {
    let mut c = std::process::Command::new("gh");
    c.args(["auth", "token"]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // niente finestra nera
    let out = c.output().ok()?;
    let t = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !t.is_empty()).then_some(t)
}

/// Il nome utente del token: serve a dire "Collegato come …" e a controllare che funzioni.
pub fn utente(token: &str) -> Result<String, String> {
    let v: Value = get(token, &format!("{API}/user"), false)?.body_mut().read_json().map_err(|e| e.to_string())?;
    v["login"].as_str().map(String::from).ok_or_else(|| tr!("risposta di GitHub senza nome utente").into())
}

/// I repository a cui hai accesso, dal più recente. Al massimo 300: oltre si cercano per nome.
pub fn repository(token: &str) -> Result<Vec<Repo>, String> {
    let mut out = vec![];
    for pagina in 1..=3 {
        let url = format!("{API}/user/repos?per_page=100&sort=pushed&affiliation=owner,collaborator,organization_member&page={pagina}");
        let v: Value = get(token, &url, false)?.body_mut().read_json().map_err(|e| e.to_string())?;
        let lista = v.as_array().cloned().unwrap_or_default();
        let fine = lista.len() < 100;
        out.extend(lista.iter().filter(|r| r["archived"] != true).map(|r| Repo {
            nome: r["full_name"].as_str().unwrap_or_default().to_string(),
            privato: r["private"] == true,
            ramo: r["default_branch"].as_str().unwrap_or("main").to_string(),
            aggiornato: r["pushed_at"].as_str().unwrap_or_default().chars().take(10).collect(),
            linguaggio: r["language"].as_str().unwrap_or_default().to_string(),
            descrizione: r["description"].as_str().unwrap_or_default().to_string(),
        }));
        if fine {
            break;
        }
    }
    Ok(out)
}

/// Il primo lockfile npm o pnpm che trova nel repository.
pub fn trova_lockfile(token: &str, repo: &str, ramo: &str) -> Result<String, String> {
    for c in CANDIDATI {
        match get(token, &format!("{API}/repos/{repo}/contents/{c}?ref={ramo}"), false) {
            Ok(_) => return Ok(c.to_string()),
            Err(e) if e == tr!("non trovato su GitHub") => continue,
            Err(e) => return Err(e),
        }
    }
    Err(tr!("in {repo} non c'è un package-lock.json o pnpm-lock.yaml (cercati nella radice, in app/ e in web/)", repo = repo))
}

/// Il testo del lockfile, dal ramo indicato (vuoto = quello predefinito del repository).
pub fn leggi_lockfile(token: &str, repo: &str, percorso: &str, ramo: &str) -> Result<String, String> {
    let rif = if ramo.is_empty() { String::new() } else { format!("?ref={ramo}") };
    get(token, &format!("{API}/repos/{repo}/contents/{percorso}{rif}"), true)?.body_mut().with_config().limit(100 << 20).read_to_string().map_err(|e| e.to_string())
}

#[cfg(test)]
mod test {
    /// Parla con il vero GitHub usando la GitHub CLI: `cargo test -- --ignored api_vera --nocapture`.
    #[test]
    #[ignore]
    fn api_vera() {
        let t = super::da_cli().expect("serve gh auth login");
        let u = super::utente(&t).unwrap();
        let r = super::repository(&t).unwrap();
        println!("utente {u}, {} repository", r.len());
        let mut trovati = 0;
        for x in r.iter().take(15) {
            if let Ok(f) = super::trova_lockfile(&t, &x.nome, &x.ramo) {
                let testo = super::leggi_lockfile(&t, &x.nome, &f, "").unwrap();
                println!("{}: {f}, {} byte", x.nome, testo.len());
                assert!(testo.len() > 100);
                trovati += 1;
            }
        }
        assert!(trovati > 0, "nessun lockfile nei primi 15 repository");
    }
}
