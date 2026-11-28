//! Avvisi al webhook, impaginati per chi li riceve: Discord (riquadri colorati), Slack, ntfy (notifica sul telefono)
//! o JSON semplice con un campo "text" per tutto il resto (Mattermost, Google Chat, script tuoi).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const UA: &str = concat!("radar/", env!("CARGO_PKG_VERSION"));
// Discord V2: al massimo 40 componenti e 4000 caratteri di testo a messaggio. Una notizia ne usa 4 e circa 550 caratteri.
const PER_MESSAGGIO: usize = 6;
const COMPONENTI_V2: u32 = 1 << 15;
const MASSIMO: usize = 24; // oltre, un rimando a Radar invece di riempire il canale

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

pub fn etichetta(livello: u8) -> (&'static str, &'static str, u32) {
    match livello {
        0 => ("🔴", "Urgente", 0xf8_51_49),
        1 => ("🟠", "Importante", 0xd2_99_22),
        _ => ("⚪", "Da leggere", 0x91_98_a1),
    }
}

/// "1 urgente, 3 importanti"
pub fn riepilogo(avvisi: &[Avviso]) -> String {
    let mut parti = vec![];
    for (l, uno, tanti) in [(0, "urgente", "urgenti"), (1, "importante", "importanti"), (2, "da leggere", "da leggere")] {
        match avvisi.iter().filter(|a| a.livello == l).count() {
            0 => {}
            1 => parti.push(format!("1 {uno}")),
            n => parti.push(format!("{n} {tanti}")),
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
    if a.perche.is_empty() { String::new() } else { format!("perché: {}", a.perche.join(" · ")) }
}

/// I messaggi da mandare, già nel formato del servizio. ntfy vuole testo semplice, gli altri JSON.
pub fn messaggi(url: &str, avvisi: &[Avviso]) -> Vec<Value> {
    let resto = avvisi.len().saturating_sub(MASSIMO);
    let avvisi = &avvisi[..avvisi.len().min(MASSIMO)];
    let altre = if resto > 0 { format!("\nE altre {resto}: le trovi in Radar.") } else { String::new() };
    let intestazione = format!("Radar: {}", riepilogo(avvisi));

    if discord(url) {
        // Components V2: un riquadro (container) colorato per notizia, con il bottone "Apri" a destra.
        return avvisi
            .chunks(PER_MESSAGGIO)
            .enumerate()
            .map(|(i, blocco)| {
                let mut parti = vec![];
                if i == 0 {
                    parti.push(json!({ "type": 10, "content": format!("## {intestazione}") }));
                }
                for a in blocco {
                    let (pallino, nome, colore) = etichetta(a.livello);
                    let mut t = format!("{pallino} **{}** · {}
### {}", nome.to_uppercase(), md(&corto(&a.fonte, 60)), md(&corto(&a.titolo, 150)));
                    if !a.testo.is_empty() {
                        t.push_str(&format!("
{}", md(&corto(&a.testo, 200))));
                    }
                    if !a.perche.is_empty() {
                        t.push_str(&format!("
-# {}", md(&corto(&perche(a), 100))));
                    }
                    let testo = json!({ "type": 10, "content": t });
                    let dentro = match link(a) {
                        Some(l) => json!({ "type": 9, "components": [testo], "accessory": { "type": 2, "style": 5, "label": "Apri", "url": l } }),
                        None => testo,
                    };
                    parti.push(json!({ "type": 17, "accent_color": colore, "components": [dentro] }));
                }
                if (i + 1) * PER_MESSAGGIO >= avvisi.len() && resto > 0 {
                    parti.push(json!({ "type": 10, "content": format!("-# {}", altre.trim()) }));
                }
                json!({ "username": "Radar", "flags": COMPONENTI_V2, "components": parti })
            })
            .collect();
    }

    if url.contains("hooks.slack.com") {
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut blocchi = vec![json!({ "type": "header", "text": { "type": "plain_text", "text": corto(&intestazione, 150) } })];
        for a in avvisi {
            let (pallino, nome, _) = etichetta(a.livello);
            let titolo = match link(a) {
                Some(l) => format!("<{l}|{}>", esc(&corto(&a.titolo, 200))),
                None => esc(&corto(&a.titolo, 200)),
            };
            let mut t = format!("{pallino} *{nome}* · {}\n*{titolo}*", esc(&a.fonte));
            if !a.perche.is_empty() {
                t.push_str(&format!("\n_{}_", esc(&perche(a))));
            }
            blocchi.push(json!({ "type": "section", "text": { "type": "mrkdwn", "text": corto(&t, 2900) } }));
        }
        if resto > 0 {
            blocchi.push(json!({ "type": "context", "elements": [{ "type": "mrkdwn", "text": altre.trim() }] }));
        }
        return vec![json!({ "text": intestazione, "blocks": blocchi })];
    }

    // Markdown semplice: va bene per ntfy, Mattermost, Rocket.Chat e per chi legge il JSON a mano.
    let righe: Vec<String> = avvisi
        .iter()
        .map(|a| {
            let (pallino, nome, _) = etichetta(a.livello);
            let titolo = match link(a) {
                Some(l) => format!("[{}]({l})", corto(&a.titolo, 200)),
                None => corto(&a.titolo, 200),
            };
            let p = perche(a);
            format!("{pallino} **{nome}** · {}: {titolo}{}", a.fonte, if p.is_empty() { String::new() } else { format!("\n   _{p}_") })
        })
        .collect();
    let testo = format!("{}{altre}", righe.join("\n"));
    let dati: Vec<Value> = avvisi
        .iter()
        .map(|a| json!({ "livello": etichetta(a.livello).1.to_lowercase(), "titolo": a.titolo, "link": a.link, "fonte": a.fonte, "perche": a.perche, "testo": a.testo }))
        .collect();
    vec![json!({ "title": intestazione, "text": format!("**{intestazione}**\n{testo}"), "avvisi": dati })]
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

/// Manda gli avvisi. Il primo errore ferma l'invio e torna indietro per essere mostrato.
pub fn manda(agent: &ureq::Agent, url: &str, avvisi: &[Avviso]) -> Result<(), String> {
    let url = url.trim();
    for m in messaggi(url, avvisi) {
        let r = if ntfy(url) {
            // ntfy: il corpo è il testo, il resto va nelle intestazioni. Priorità 5 = suona anche col telefono in silenzioso.
            let priorita = match avvisi.iter().map(|a| a.livello).min() {
                Some(0) => "5",
                Some(1) => "4",
                _ => "3",
            };
            let mut req = agent.post(url).header("User-Agent", UA).header("Title", m["title"].as_str().unwrap_or("Radar")).header("Priority", priorita).header("Markdown", "yes");
            if let Some(l) = avvisi.first().filter(|_| avvisi.len() == 1).and_then(link) {
                req = req.header("Click", l);
            }
            req.send(m["text"].as_str().unwrap_or_default().split_once('\n').map_or("", |(_, corpo)| corpo)) // senza la prima riga: è già il titolo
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
        fonte: "Prova di Radar".into(),
        perche: perche.iter().map(|s| s.to_string()).collect(),
        testo: testo.into(),
    };
    manda(
        &agent,
        url,
        &[
            a(0, "Così arriva una cosa urgente", &["nginx", "sfruttata"], "Una tua parola in una falla già sfruttata: da guardare adesso."),
            a(1, "Così arriva una cosa importante", &["react", "breaking"], "Una tua parola insieme a un cambio che rompe qualcosa: da guardare oggi."),
            a(2, "Così arriva una notizia normale", &[], "Arriva qui solo se scegli \"tutto\"."),
        ],
    )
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
        let m = messaggi("https://discord.com/api/webhooks/1/abc", &avvisi);
        assert_eq!(m.len(), 4, "24 avvisi in blocchi da 6");
        assert_eq!(m[0]["flags"], 1 << 15);
        let c = m[0]["components"].as_array().unwrap();
        assert!(c[0]["content"].as_str().unwrap().starts_with("## Radar: 8 urgenti"));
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
    }

    #[test]
    fn slack_escape_e_generico() {
        let m = messaggi("https://hooks.slack.com/services/x", &[av(1)]);
        let t = m[0]["blocks"][1]["text"]["text"].as_str().unwrap();
        assert!(t.contains("<https://x.it/a|Fix &lt;script&gt; &amp; co>"), "{t}");
        let g = messaggi("https://ntfy.sh/mio", &[av(0)]);
        assert_eq!(g[0]["title"], "Radar: 1 urgente");
        assert!(g[0]["text"].as_str().unwrap().lines().nth(1).unwrap().starts_with("🔴 **Urgente** · Blog: [Fix"));
    }
}
