//! Avvisi al webhook, impaginati per chi li riceve: Discord (riquadri colorati), Slack, ntfy (notifica sul telefono)
//! o JSON semplice con un campo "text" per tutto il resto (Mattermost, Google Chat, script tuoi).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"));
// Discord V2: al massimo 40 componenti e 4000 caratteri di testo a messaggio. Una notizia ne usa 4 e circa 550 caratteri.
const PER_MESSAGGIO: usize = 6;
const COMPONENTI_V2: u32 = 1 << 15;
const MASSIMO: usize = 24; // oltre, un rimando a Radar invece di riempire il canale
const LIVELLI: [&str; 3] = ["urgente", "importante", "da leggere"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Avviso {
    /// 0 urgente, 1 importante, 2 normale.
    pub livello: u8,
    pub titolo: String,
    pub link: String,
    pub fonte: String,
    /// Le tue parole e i segnali trovati: il motivo per cui ti arriva.
    pub perche: Vec<String>,
    pub testo: String,
}

/// Pallino, nome nella lingua scelta, colore.
pub fn etichetta(livello: u8) -> (&'static str, &'static str, u32) {
    match livello {
        0 => ("🔴", tr!("Urgente"), 0xf8_51_49),
        1 => ("🟠", tr!("Importante"), 0xd2_99_22),
        _ => ("⚪", tr!("Da leggere"), 0x91_98_a1),
    }
}

/// "1 urgente, 3 importanti"
pub fn riepilogo(avvisi: &[Avviso]) -> String {
    let mut parti = vec![];
    for (l, uno, tanti) in [(0, tr!("1 urgente"), tr!("{n} urgenti")), (1, tr!("1 importante"), tr!("{n} importanti")), (2, tr!("1 da leggere"), tr!("{n} da leggere"))] {
        match avvisi.iter().filter(|a| a.livello == l).count() {
            0 => {}
            1 => parti.push(uno.to_string()),
            n => parti.push(tanti.replace("{n}", &n.to_string())),
        }
    }
    parti.join(", ")
}

fn corto(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end()) }
}

fn link(a: &Avviso) -> Option<&str> {
    Some(a.link.as_str()).filter(|l| l.starts_with("http"))
}

fn perche(a: &Avviso) -> String {
    if a.perche.is_empty() { String::new() } else { tr!("perché: {motivi}", motivi = a.perche.join(" · ")) }
}

/// I messaggi da mandare, già nel formato del servizio, con `titolo` in testa.
pub fn messaggi(url: &str, titolo: &str, avvisi: &[Avviso]) -> Vec<Value> {
    let resto = avvisi.len().saturating_sub(MASSIMO);
    let avvisi = &avvisi[..avvisi.len().min(MASSIMO)];
    let altre = if resto > 0 { tr!("E altre {n}: le trovi in Radar.", n = resto) } else { String::new() };

    if discord(url) {
        // Components V2: un riquadro (container) colorato per notizia, con il bottone "Apri" a destra.
        // Un riassunto senza notizie è un messaggio con il solo titolo.
        let blocchi: Vec<&[Avviso]> = if avvisi.is_empty() { vec![&[]] } else { avvisi.chunks(PER_MESSAGGIO).collect() };
        let n = blocchi.len();
        return blocchi
            .into_iter()
            .enumerate()
            .map(|(i, blocco)| {
                let mut parti = vec![];
                if i == 0 {
                    parti.push(json!({ "type": 10, "content": format!("## {titolo}") }));
                }
                for a in blocco {
                    let (pallino, nome, colore) = etichetta(a.livello);
                    let mut t = format!("{pallino} **{}** · {}\n### {}", nome.to_uppercase(), md(&corto(&a.fonte, 60)), md(&corto(&a.titolo, 150)));
                    if !a.testo.is_empty() {
                        t.push_str(&format!("\n{}", md(&corto(&a.testo, 200))));
                    }
                    if !a.perche.is_empty() {
                        t.push_str(&format!("\n-# {}", md(&corto(&perche(a), 100))));
                    }
                    let testo = json!({ "type": 10, "content": t });
                    let dentro = match link(a) {
                        Some(l) => json!({ "type": 9, "components": [testo], "accessory": { "type": 2, "style": 5, "label": tr!("Apri"), "url": l } }),
                        None => testo,
                    };
                    parti.push(json!({ "type": 17, "accent_color": colore, "components": [dentro] }));
                }
                if i + 1 == n && resto > 0 {
                    parti.push(json!({ "type": 10, "content": format!("-# {altre}") }));
                }
                json!({ "username": "Radar", "flags": COMPONENTI_V2, "components": parti })
            })
            .collect();
    }

    if url.contains("hooks.slack.com") {
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut blocchi = vec![json!({ "type": "header", "text": { "type": "plain_text", "text": corto(titolo, 150) } })];
        for a in avvisi {
            let (pallino, nome, _) = etichetta(a.livello);
            let t_link = match link(a) {
                Some(l) => format!("<{l}|{}>", esc(&corto(&a.titolo, 200))),
                None => esc(&corto(&a.titolo, 200)),
            };
            let mut t = format!("{pallino} *{nome}* · {}\n*{t_link}*", esc(&a.fonte));
            if !a.perche.is_empty() {
                t.push_str(&format!("\n_{}_", esc(&perche(a))));
            }
            blocchi.push(json!({ "type": "section", "text": { "type": "mrkdwn", "text": corto(&t, 2900) } }));
        }
        if resto > 0 {
            blocchi.push(json!({ "type": "context", "elements": [{ "type": "mrkdwn", "text": altre }] }));
        }
        return vec![json!({ "text": titolo, "blocks": blocchi })];
    }

    // Markdown semplice: va bene per ntfy, Mattermost, Rocket.Chat e per chi legge il JSON a mano.
    let mut righe: Vec<String> = avvisi
        .iter()
        .map(|a| {
            let (pallino, nome, _) = etichetta(a.livello);
            let t_link = match link(a) {
                Some(l) => format!("[{}]({l})", corto(&a.titolo, 200)),
                None => corto(&a.titolo, 200),
            };
            let p = perche(a);
            format!("{pallino} **{nome}** · {}: {t_link}{}", a.fonte, if p.is_empty() { String::new() } else { format!("\n   _{p}_") })
        })
        .collect();
    if resto > 0 {
        righe.push(altre);
    }
    vec![json!({ "title": titolo, "text": format!("**{titolo}**\n{}", righe.join("\n")), "avvisi": dati(avvisi) })]
}

/// Gli avvisi come dati per gli script: webhook JSON generico e comandi delle mod.
/// "livello" resta in italiano in ogni lingua: è un valore per gli script, non un testo da leggere.
pub fn dati(avvisi: &[Avviso]) -> Vec<Value> {
    avvisi
        .iter()
        .map(|a| json!({ "livello": LIVELLI[a.livello.min(2) as usize], "titolo": a.titolo, "link": a.link, "fonte": a.fonte, "perche": a.perche, "testo": a.testo }))
        .collect()
}

fn discord(url: &str) -> bool {
    url.contains("discord.com/api/webhooks") || url.contains("discordapp.com/api/webhooks")
}

/// Toglie al testo dei feed il potere di cambiare la formattazione di Discord.
fn md(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if r"\*_~`|[]<>#".contains(c) {
            o.push('\\');
        }
        o.push(c);
        o
    })
}

fn ntfy(url: &str) -> bool {
    url.contains("ntfy")
}

/// Manda gli avvisi con `titolo` in testa. Il primo errore ferma l'invio e torna indietro per essere mostrato.
pub fn manda(agent: &ureq::Agent, url: &str, titolo: &str, avvisi: &[Avviso]) -> Result<(), String> {
    let url = url.trim();
    for m in messaggi(url, titolo, avvisi) {
        let r = if ntfy(url) {
            // ntfy: il corpo è il testo, il resto va nelle intestazioni. Priorità 5 = suona anche col telefono in silenzioso.
            let priorita = match avvisi.iter().map(|a| a.livello).min() {
                Some(0) => "5",
                Some(1) => "4",
                _ => "3",
            };
            // le intestazioni HTTP vogliono ASCII: un titolo tradotto con accenti diventa "Radar"
            let t = m["title"].as_str().filter(|t| t.is_ascii()).unwrap_or("Radar");
            let mut req = agent.post(url).header("User-Agent", UA).header("Title", t).header("Priority", priorita).header("Markdown", "yes");
            if let Some(l) = avvisi.first().filter(|_| avvisi.len() == 1).and_then(link) {
                req = req.header("Click", l);
            }
            let corpo = m["text"].as_str().unwrap_or_default().split_once('\n').map_or("", |(_, c)| c); // senza la prima riga: è già il titolo
            req.send(if corpo.is_empty() { m["title"].as_str().unwrap_or_default() } else { corpo })
        } else if discord(url) {
            // senza with_components Discord scarta i componenti dei webhook non di un'app
            let url = format!("{url}{}with_components=true", if url.contains('?') { '&' } else { '?' });
            agent.post(&url).header("User-Agent", UA).send_json(&m)
        } else {
            agent.post(url).header("User-Agent", UA).send_json(&m)
        };
        r.map_err(|e| format!("webhook: {e}"))?;
    }
    Ok(())
}

/// Tre avvisi finti, uno per livello, per vedere come arrivano.
pub fn prova(url: &str) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(20))).build().into();
    let a = |livello: u8, titolo: &str, perche: &[&str], testo: &str| Avviso {
        livello,
        titolo: titolo.into(),
        link: format!("https://github.com/thadoom/radar#prova-{livello}"), // link diversi: Discord unisce i riquadri con lo stesso link
        fonte: tr!("Prova di Radar").into(),
        perche: perche.iter().map(|s| s.to_string()).collect(),
        testo: testo.into(),
    };
    let avvisi = [
        a(0, tr!("Così arriva una cosa urgente"), &["nginx", tr!("sfruttata")], tr!("Una tua parola in una falla già sfruttata: da guardare adesso.")),
        a(1, tr!("Così arriva una cosa importante"), &["react", tr!("breaking")], tr!("Una tua parola insieme a un cambio che rompe qualcosa: da guardare oggi.")),
        a(2, tr!("Così arriva una notizia normale"), &[], tr!("Arriva qui solo se scegli \"tutto\".")),
    ];
    manda(&agent, url, &format!("Radar: {}", riepilogo(&avvisi)), &avvisi)
}

#[cfg(test)]
mod test {
    use super::*;

    fn av(livello: u8) -> Avviso {
        Avviso { livello, titolo: "Fix <script> & co".into(), link: "https://x.it/a".into(), fonte: "Blog".into(), perche: vec!["nginx".into()], testo: "t".into() }
    }

    #[test]
    fn discord_v2_a_blocchi_con_colore() {
        let avvisi: Vec<Avviso> = (0..30).map(|i| av((i % 3) as u8)).collect();
        let m = messaggi("https://discord.com/api/webhooks/1/abc", "Radar: prova", &avvisi);
        assert_eq!(m.len(), 4, "24 avvisi in blocchi da 6");
        assert_eq!(m[0]["flags"], 1 << 15);
        let c = m[0]["components"].as_array().unwrap();
        assert_eq!(c[0]["content"], "## Radar: prova");
        assert_eq!((c[1]["type"].as_u64(), c[1]["accent_color"].as_u64()), (Some(17), Some(0xf85149)));
        let t = c[1]["components"][0]["components"][0]["content"].as_str().unwrap();
        assert!(t.contains(r"### Fix \<script\> & co") && t.ends_with("-# perché: nginx"), "{t}");
        assert_eq!(c[1]["components"][0]["accessory"]["url"], "https://x.it/a");
        let ultimo = m[3]["components"].as_array().unwrap();
        assert!(ultimo.last().unwrap()["content"].as_str().unwrap().contains("altre 6"));
        for x in &m {
            let n = x.to_string().matches("\"type\"").count();
            assert!(n <= 40, "troppi componenti: {n}");
        }
        let vuoto = messaggi("https://discord.com/api/webhooks/1/abc", "Riassunto: niente", &[]);
        assert_eq!(vuoto.len(), 1, "un riassunto senza notizie manda comunque il titolo");
    }

    #[test]
    fn slack_escape_e_generico() {
        let m = messaggi("https://hooks.slack.com/services/x", "T", &[av(1)]);
        let t = m[0]["blocks"][1]["text"]["text"].as_str().unwrap();
        assert!(t.contains("<https://x.it/a|Fix &lt;script&gt; &amp; co>"), "{t}");
        let g = messaggi("https://ntfy.sh/mio", "Radar: 1 urgente", &[av(0)]);
        assert_eq!(riepilogo(&[av(0)]), "1 urgente");
        assert!(g[0]["text"].as_str().unwrap().lines().nth(1).unwrap().starts_with("🔴 **Urgente** · Blog: [Fix"));
    }
}
