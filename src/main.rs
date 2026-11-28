//! Radar: un giornale personale per le novità che vuoi seguire e le falle nelle dipendenze dei tuoi progetti.
//! Doppio clic su radar.exe apre la finestra. `radar --giro` fa un controllo senza finestra (per un'attività pianificata).
//! Configurazione e stato stanno in %APPDATA%\Radar (Windows) o ~/.config/radar; RADAR_DIR o un argomento li spostano.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod motore;

use chrono::{DateTime, Datelike, Local, NaiveDate};
use eframe::egui::{self, Align, Color32, FontFamily, FontId, Layout, RichText, Sense, Stroke, TextStyle};
use motore::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{env, fs};

// Grigi appena caldi e un solo accento verde.
const CANVAS: Color32 = Color32::from_rgb(0x0f, 0x11, 0x10);
const SURFACE: Color32 = Color32::from_rgb(0x17, 0x1a, 0x18);
const RAISED: Color32 = Color32::from_rgb(0x21, 0x25, 0x22);
const FILO: Color32 = Color32::from_rgb(0x27, 0x2c, 0x29);
const TESTO: Color32 = Color32::from_rgb(0xe9, 0xec, 0xea);
const TESTO2: Color32 = Color32::from_rgb(0xb6, 0xbd, 0xb9);
const TESTO3: Color32 = Color32::from_rgb(0x8c, 0x94, 0x8f);
const VERDE: Color32 = Color32::from_rgb(0x52, 0xcc, 0x86);
const ROSSO: Color32 = Color32::from_rgb(0xe8, 0x6a, 0x5c);
const GIALLO: Color32 = Color32::from_rgb(0xe0, 0xb4, 0x4c);

const COLONNA: f32 = 820.0; // larghezza di lettura, come una pagina
const OGNI: i64 = 3600; // un controllo all'ora a finestra aperta
const MAX_POST: usize = 300;
const GIORNI: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];
const MESI: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];

fn main() -> eframe::Result<()> {
    let dir = cartella();
    if env::args().any(|a| a == "--giro") {
        if let Err(e) = giro(&dir, carica(&dir)) {
            let _ = fs::write(dir.join("errore.txt"), e);
            std::process::exit(1);
        }
        return Ok(());
    }
    let opzioni = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Radar").with_inner_size([1200.0, 880.0]).with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("Radar", opzioni, Box::new(|cc| Ok(Box::new(App::new(cc, dir)))))
}

fn cartella() -> PathBuf {
    let d: PathBuf = if let Some(a) = env::args().skip(1).find(|a| !a.starts_with("--")) {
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

#[derive(PartialEq, Clone, Debug)]
enum Vista {
    Prima,
    Sezione(String),
    Falle,
    Impostazioni,
}

enum Azione {
    Apri(String),
    Letto(String, bool),
}

/// Un pacchetto da aggiornare in un progetto, con tutte le sue falle.
struct Pacchetto<'a> {
    repo: String,
    nome: String,
    versione: String,
    fix: Option<String>,
    gravi: usize,
    falle: Vec<&'a Falla>,
}

struct App {
    dir: PathBuf,
    cfg: Result<Config, String>,
    st: Stato,
    vista: Vista,
    cerca: String,
    solo_non_letti: bool,
    mostra_rumore: bool,
    in_corso: Option<mpsc::Receiver<Result<Stato, String>>>,
    errore: Option<String>,
    copiato: Option<String>,
    // moduli delle impostazioni
    f_nome: String,
    f_url: String,
    f_sezione: String,
    f_allerta: bool,
    parole_txt: String,
    d_nome: String,
    d_file: String,
    msg: Option<(bool, String)>, // (ok, testo)
}

impl App {
    fn new(cc: &eframe::CreationContext, dir: PathBuf) -> Self {
        caratteri(&cc.egui_ctx);
        let mut v = egui::Visuals::dark();
        v.panel_fill = CANVAS;
        v.window_fill = SURFACE;
        v.extreme_bg_color = RAISED; // fondo dei campi di testo: si devono vedere su ogni superficie
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TESTO2);
        v.hyperlink_color = VERDE;
        v.selection.bg_fill = VERDE.gamma_multiply(0.35);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, FILO);
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x33, 0x39, 0x35));
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2b, 0x30, 0x2d);
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x33, 0x39, 0x35);
        cc.egui_ctx.set_visuals(v);
        cc.egui_ctx.style_mut(|s| {
            s.interaction.selectable_labels = false; // i titoli si cliccano, non si selezionano
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
            s.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
            s.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Name("semi".into())));
            s.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
            s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
        });
        let cfg = config(&dir);
        let parole_txt = cfg.as_ref().map(|c| c.parole.join(", ")).unwrap_or_default();
        Self {
            cfg,
            st: carica(&dir),
            dir,
            vista: Vista::Prima,
            cerca: String::new(),
            solo_non_letti: false,
            mostra_rumore: false,
            in_corso: None,
            errore: None,
            copiato: None,
            f_nome: String::new(),
            f_url: String::new(),
            f_sezione: String::new(),
            f_allerta: false,
            parole_txt,
            d_nome: String::new(),
            d_file: String::new(),
            msg: None,
        }
    }

    fn avvia(&mut self, ctx: &egui::Context) {
        if self.in_corso.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (dir, st, ctx) = (self.dir.clone(), self.st.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(giro(&dir, st));
            ctx.request_repaint();
        });
        self.in_corso = Some(rx);
    }

    fn salva(&mut self) {
        if let Err(e) = salva(&self.dir, &self.st) {
            self.errore = Some(e);
        }
    }

    fn sezioni(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for f in self.cfg.as_ref().map(|c| c.fonte.as_slice()).unwrap_or_default() {
            if !out.contains(&f.sezione) {
                out.push(f.sezione.clone());
            }
        }
        out
    }

    fn da7() -> String {
        giorno(adesso() - 7 * 86_400)
    }

    /// Avviso importante che non hai ancora guardato: sta in "Da sistemare", non nell'elenco.
    fn urgente_aperto(v: &Voce) -> bool {
        v.prio <= 1 && !v.letto && v.giorno() >= Self::da7()
    }

    /// Chiavi dei post da mostrare, dal più recente. Con una ricerca, cerca in tutte le notizie.
    fn voci(&self) -> Vec<String> {
        let cerca = self.cerca.trim().to_lowercase();
        let da7 = Self::da7();
        let mut k: Vec<(&String, &Voce)> = self
            .st
            .voci
            .iter()
            .filter(|(_, v)| {
                if !cerca.is_empty() {
                    return v.titolo.to_lowercase().contains(&cerca) || v.testo.to_lowercase().contains(&cerca) || v.fonte.to_lowercase().contains(&cerca);
                }
                match &self.vista {
                    Vista::Prima => !v.rumore && !Self::urgente_aperto(v) && v.giorno() >= da7,
                    Vista::Sezione(s) => v.area == *s && (!v.rumore || self.mostra_rumore),
                    _ => false,
                }
            })
            .filter(|(_, v)| !self.solo_non_letti || !v.letto)
            .collect();
        k.sort_by(|(_, a), (_, b)| b.giorno().cmp(&a.giorno()).then(b.visto.cmp(&a.visto)));
        k.into_iter().map(|(k, _)| k.clone()).collect()
    }

    fn non_letti(&self, f: impl Fn(&Voce) -> bool) -> usize {
        self.st.voci.values().filter(|v| !v.letto && !v.rumore && f(v)).count()
    }

    fn applica(&mut self, ctx: &egui::Context, azioni: Vec<Azione>) {
        if azioni.is_empty() {
            return;
        }
        for a in azioni {
            match a {
                Azione::Apri(k) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        ctx.open_url(egui::OpenUrl::new_tab(&v.link));
                        v.letto = true;
                    }
                }
                Azione::Letto(k, b) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        v.letto = b;
                    }
                }
            }
        }
        self.salva();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(Ok(r)) = self.in_corso.as_ref().map(|rx| rx.try_recv()) {
            self.in_corso = None;
            match r {
                Ok(mut nuovo) => {
                    // quello che hai letto mentre il controllo girava resta letto
                    for (k, v) in nuovo.voci.iter_mut() {
                        if self.st.voci.get(k).is_some_and(|o| o.letto) {
                            v.letto = true;
                        }
                    }
                    self.st = nuovo;
                    self.errore = None;
                    self.salva();
                }
                Err(e) => self.errore = Some(e),
            }
        }
        if self.in_corso.is_none() && self.st.ultimo_giro.is_none_or(|t| adesso() - t > OGNI) {
            self.avvia(ctx);
        }
        ctx.request_repaint_after(Duration::from_secs(30));
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("cerca")));
        }

        egui::TopBottomPanel::top("testata").frame(egui::Frame::default().fill(CANVAS)).show(ctx, |ui| self.testata(ui));
        egui::CentralPanel::default().frame(egui::Frame::default().fill(CANVAS)).show(ctx, |ui| {
            let id = if self.cerca.trim().is_empty() { format!("{:?}", self.vista) } else { "ricerca".into() };
            egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
                colonna(ui, |ui| {
                    ui.add_space(28.0);
                    let azioni = if !self.cerca.trim().is_empty() {
                        self.risultati(ui)
                    } else {
                        match self.vista.clone() {
                            Vista::Prima => self.prima(ui),
                            Vista::Sezione(s) => self.sezione(ui, &s),
                            Vista::Falle => {
                                self.falle(ui);
                                vec![]
                            }
                            Vista::Impostazioni => {
                                self.impostazioni(ui);
                                vec![]
                            }
                        }
                    };
                    ui.add_space(48.0);
                    self.applica(ui.ctx(), azioni);
                });
            });
        });
    }
}

impl App {
    fn testata(&mut self, ui: &mut egui::Ui) {
        let mut aggiorna = false;
        let mut vai: Option<Vista> = None;
        let gravi = self.st.falle.iter().filter(|f| grave(&f.gravita)).count();
        let rotte = self.st.fonti.iter().filter(|(n, s)| s.errore.is_some() && self.cfg.as_ref().is_ok_and(|c| c.fonte.iter().any(|f| &f.nome == *n))).count();
        let n_prima = self.non_letti(|v| v.giorno() >= Self::da7());
        let sezioni: Vec<(String, usize)> = self.sezioni().into_iter().map(|s| (s.clone(), self.non_letti(|v| v.area == s))).collect();
        let con_falle = !self.st.falle.is_empty() || self.cfg.as_ref().is_ok_and(|c| !c.dipendenze.is_empty());
        let cercando = !self.cerca.trim().is_empty();
        colonna(ui, |ui| {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.label(serif("Radar", 30.0, true).color(TESTO));
                ui.add_space(4.0);
                ui.label(RichText::new(data_lunga()).size(14.0).color(TESTO3));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.in_corso.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("leggo le fonti…").size(13.5).color(TESTO3));
                    } else {
                        aggiorna = ui.button("Aggiorna").clicked();
                        if let Some(t) = self.st.ultimo_giro {
                            ui.label(RichText::new(format!("aggiornato alle {}", ora(t))).size(13.5).color(TESTO3));
                        }
                    }
                    ui.add_space(10.0);
                    if cercando && ui.small_button("Cancella").on_hover_text("Oppure premi Esc").clicked() {
                        self.cerca.clear();
                    }
                    let r = ui.add(egui::TextEdit::singleline(&mut self.cerca).id(egui::Id::new("cerca")).hint_text("Cerca in tutte le notizie   Ctrl+F").desired_width(250.0));
                    if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.cerca.clear();
                    }
                });
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                let attiva = |v: &Vista| !cercando && self.vista == *v;
                if voce_nav(ui, attiva(&Vista::Prima), "Prima pagina", n_prima, VERDE) {
                    vai = Some(Vista::Prima);
                }
                for (s, n) in &sezioni {
                    let v = Vista::Sezione(s.clone());
                    if voce_nav(ui, attiva(&v), s, *n, TESTO3) {
                        vai = Some(v);
                    }
                }
                if con_falle && voce_nav(ui, attiva(&Vista::Falle), "Falle", gravi, ROSSO) {
                    vai = Some(Vista::Falle);
                }
                if voce_nav(ui, attiva(&Vista::Impostazioni), "Impostazioni", rotte, GIALLO) {
                    vai = Some(Vista::Impostazioni);
                }
            });
            ui.add_space(10.0);
        });
        ui.separator();
        if let Some(e) = self.errore.clone() {
            colonna(ui, |ui| ui.colored_label(ROSSO, format!("Ultimo controllo non riuscito: {e}")));
        }
        if let Err(e) = &self.cfg {
            let e = e.clone();
            colonna(ui, |ui| ui.colored_label(ROSSO, format!("fonti.toml non valido: {e}")));
        }
        if aggiorna {
            self.avvia(ui.ctx());
        }
        if let Some(v) = vai {
            self.vista = v;
            self.cerca.clear();
        }
    }

    /// Prima pagina: una frase su come va, poi le cose da sistemare, poi le novità della settimana per giorno.
    fn prima(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        if self.cfg.as_ref().is_ok_and(|c| c.fonte.is_empty() && c.dipendenze.is_empty()) {
            self.benvenuto(ui);
            return vec![];
        }
        let pacchetti_gravi = pacchetti(&self.st.falle).into_iter().filter(|p| p.gravi > 0).count();
        let mut avvisi: Vec<(String, Voce)> = self.st.voci.iter().filter(|(_, v)| Self::urgente_aperto(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        avvisi.sort_by(|a, b| b.1.giorno().cmp(&a.1.giorno()));
        let chiavi = self.voci();
        let da_leggere = chiavi.iter().filter(|k| !self.st.voci[*k].letto).count();
        let totale = pacchetti_gravi + avvisi.len();

        let titolo = match (totale, da_leggere) {
            (0, 0) => "Sei in pari.".to_string(),
            (0, _) => "Niente da sistemare.".to_string(),
            (1, _) => "Una cosa da sistemare.".to_string(),
            (n, _) => format!("{n} cose da sistemare."),
        };
        let mut parti = vec![];
        match pacchetti_gravi {
            0 => {}
            1 => parti.push("un pacchetto con falle gravi".to_string()),
            n => parti.push(format!("{n} pacchetti con falle gravi")),
        }
        match avvisi.len() {
            0 => {}
            1 => parti.push("un post con le tue parole".to_string()),
            n => parti.push(format!("{n} post con le tue parole")),
        }
        match da_leggere {
            0 => parti.push("nessuna novità da leggere".to_string()),
            1 => parti.push("una novità da leggere".to_string()),
            n => parti.push(format!("{n} novità da leggere")),
        }
        let mut sotto = parti.join(", ");
        sotto[..1].make_ascii_uppercase();
        if self.st.ultimo_giro.is_none() {
            sotto = "Sto leggendo le fonti per la prima volta, ci vuole circa mezzo minuto".into();
        }
        ui.label(serif(&titolo, 34.0, true).color(TESTO));
        ui.add_space(2.0);
        ui.label(RichText::new(format!("{sotto}.")).size(16.0).color(TESTO3));
        ui.add_space(24.0);

        let mut azioni = vec![];
        if totale > 0 {
            self.da_sistemare(ui, &avvisi, &mut azioni);
            ui.add_space(30.0);
        }
        azioni.extend(self.elenco(ui, chiavi, "Novità della settimana", true));
        azioni
    }

    fn benvenuto(&mut self, ui: &mut egui::Ui) {
        ui.label(serif("Il tuo giornale è vuoto.", 34.0, true).color(TESTO));
        ui.add_space(2.0);
        ui.label(RichText::new("Radar legge le fonti che scegli tu, una volta all'ora, e ti mostra le novità come un giornale.").size(16.0).color(TESTO3));
        ui.add_space(24.0);
        let passi = [
            ("Aggiungi le fonti.", "Qualsiasi feed RSS o Atom: blog, siti di notizie, avvisi di sicurezza, le release di un progetto GitHub (https://github.com/utente/progetto/releases.atom)."),
            ("Scrivi le parole che ti interessano.", "Nelle fonti con l'allerta accesa, i post che le contengono finiscono in cima alla prima pagina."),
            ("Se vuoi, indica i tuoi progetti.", "Per ogni package-lock.json o pnpm-lock.yaml Radar cerca le falle note nel database OSV e ti dice a che versione aggiornare."),
        ];
        for (i, (t, d)) in passi.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.label(serif(&format!("{}", i + 1), 20.0, true).color(VERDE));
                ui.vertical(|ui| {
                    ui.label(RichText::new(*t).size(16.0).color(TESTO).family(FontFamily::Name("semi".into())));
                    ui.label(RichText::new(*d).size(15.0).color(TESTO2));
                });
            });
            ui.add_space(12.0);
        }
        ui.add_space(8.0);
        if ui.button("Apri le impostazioni").clicked() {
            self.vista = Vista::Impostazioni;
        }
    }

    fn da_sistemare(&mut self, ui: &mut egui::Ui, avvisi: &[(String, Voce)], azioni: &mut Vec<Azione>) {
        let testi: BTreeMap<String, String> = testi_correzione(&self.st.falle).into_iter().collect();
        let gravi: Vec<(String, String, String, Option<String>, usize, usize)> = pacchetti(&self.st.falle)
            .into_iter()
            .filter(|p| p.gravi > 0)
            .map(|p| (p.repo, p.nome, p.versione, p.fix, p.gravi, p.falle.len()))
            .collect();
        egui::Frame::default().fill(SURFACE).stroke(Stroke::new(1.0, FILO)).corner_radius(10).inner_margin(egui::Margin::symmetric(22, 18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(occhiello("Da sistemare", ROSSO));
            ui.add_space(6.0);
            for (i, (repo, nome, versione, fix, n_gravi, n)) in gravi.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                riga(ui, ROSSO, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{nome} {versione}")).monospace().color(TESTO));
                        match fix {
                            Some(f) => ui.label(RichText::new(format!("da aggiornare almeno a {f}")).size(14.5).color(VERDE)),
                            None => ui.label(RichText::new("nessuna correzione pubblicata").size(14.5).color(GIALLO)),
                        };
                    });
                    let falle = if *n == 1 { "1 falla".to_string() } else { format!("{n} falle") };
                    ui.label(RichText::new(format!("{repo} · {falle}, {n_gravi} gravi")).size(13.5).color(TESTO3));
                }, |ui| {
                    if let Some(t) = testi.get(repo) {
                        if self.copiato.as_deref() == Some(repo.as_str()) {
                            ui.label(RichText::new("Copiato").size(13.0).color(VERDE));
                        } else if ui.button("Copia le istruzioni").on_hover_text(t).clicked() {
                            ui.ctx().copy_text(t.clone());
                            self.copiato = Some(repo.clone());
                        }
                    }
                });
            }
            for (i, (k, v)) in avvisi.iter().enumerate() {
                if i > 0 || !gravi.is_empty() {
                    ui.add_space(8.0);
                }
                let (mut apri, mut visto) = (false, false);
                riga(ui, if v.prio == 0 { ROSSO } else { GIALLO }, |ui| {
                    ui.label(RichText::new(testa(v, true)).size(12.0).color(TESTO3).extra_letter_spacing(0.3));
                    apri = ui.add(egui::Label::new(serif(&v.titolo, 18.0, true).color(TESTO)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                }, |ui| {
                    visto = ui.button("Visto").on_hover_text("Lo togli da qui, resta nelle novità").clicked();
                });
                if apri {
                    azioni.push(Azione::Apri(k.clone()));
                }
                if visto {
                    azioni.push(Azione::Letto(k.clone(), true));
                }
            }
        });
    }

    fn sezione(&mut self, ui: &mut egui::Ui, s: &str) -> Vec<Azione> {
        let fonti: Vec<String> = self.cfg.as_ref().map(|c| c.fonte.iter().filter(|f| f.sezione == s).map(|f| f.nome.clone()).collect()).unwrap_or_default();
        let rumore = self.st.voci.values().filter(|v| v.area == s && v.rumore).count();
        ui.label(serif(s, 34.0, true).color(TESTO));
        ui.add_space(2.0);
        ui.label(RichText::new(format!("Da {}.", fonti.join(", "))).size(16.0).color(TESTO3));
        if rumore > 0 {
            ui.add_space(6.0);
            ui.checkbox(&mut self.mostra_rumore, format!("Mostra anche i {rumore} post senza le tue parole"));
        }
        ui.add_space(20.0);
        let chiavi = self.voci();
        self.elenco(ui, chiavi, "Tutti i post", false)
    }

    fn risultati(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let chiavi = self.voci();
        ui.label(serif(&format!("Risultati per “{}”", self.cerca.trim()), 34.0, true).color(TESTO));
        ui.add_space(2.0);
        let n = match chiavi.len() {
            0 => "Nessun post".to_string(),
            1 => "Un post".to_string(),
            n => format!("{n} post"),
        };
        ui.label(RichText::new(format!("{n} in tutte le sezioni. Radar tiene i post dei suoi ultimi 30 giorni di letture.")).size(16.0).color(TESTO3));
        ui.add_space(20.0);
        self.elenco(ui, chiavi, "Risultati", true)
    }

    /// Elenco dei post raggruppati per giorno, con "solo non letti" e "segna tutto come letto".
    fn elenco(&mut self, ui: &mut egui::Ui, chiavi: Vec<String>, titolo: &str, mostra_sezione: bool) -> Vec<Azione> {
        let mut azioni = vec![];
        ui.horizontal(|ui| {
            ui.label(occhiello(titolo, TESTO3));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !chiavi.is_empty() && ui.button("Segna tutto come letto").clicked() {
                    azioni.extend(chiavi.iter().map(|k| Azione::Letto(k.clone(), true)));
                }
                ui.checkbox(&mut self.solo_non_letti, "Solo non letti");
            });
        });

        if chiavi.is_empty() {
            ui.add_space(24.0);
            let t = if self.st.ultimo_giro.is_none() {
                "Le fonti non sono ancora state lette."
            } else if !self.cerca.trim().is_empty() {
                "Prova con un'altra parola."
            } else if self.solo_non_letti {
                "Hai letto tutto."
            } else {
                "Niente qui."
            };
            ui.label(RichText::new(t).size(15.5).color(TESTO3));
            return azioni;
        }

        let mut giorno_corrente = String::new();
        for k in chiavi.iter().take(MAX_POST) {
            let v = &self.st.voci[k];
            let g = v.giorno();
            if g != giorno_corrente {
                ui.add_space(if giorno_corrente.is_empty() { 14.0 } else { 26.0 });
                let (nome, data) = giorno_bello(&g);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(nome.to_uppercase()).size(12.5).color(TESTO).extra_letter_spacing(1.2).family(FontFamily::Name("semi".into())));
                    ui.label(RichText::new(data).size(13.0).color(TESTO3));
                });
                ui.add_space(2.0);
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, TESTO3.gamma_multiply(0.5)));
                giorno_corrente = g;
            }
            if let Some(a) = articolo(ui, k, v, mostra_sezione) {
                azioni.push(a);
            }
        }
        if chiavi.len() > MAX_POST {
            ui.add_space(12.0);
            ui.label(RichText::new(format!("Altri {} post più vecchi: cercali con la ricerca.", chiavi.len() - MAX_POST)).color(TESTO3));
        }
        ui.add_space(18.0);
        ui.label(RichText::new("Clic su un titolo per aprirlo nel browser. Tasto destro per segnarlo come letto o non letto.").size(13.0).color(TESTO3));
        azioni
    }

    fn falle(&mut self, ui: &mut egui::Ui) {
        ui.label(serif("Falle nelle dipendenze", 34.0, true).color(TESTO));
        ui.add_space(2.0);
        ui.label(RichText::new("I lockfile dei tuoi progetti confrontati con il database OSV. Un pacchetto usato solo in sviluppo pesa meno della gravità indicata.").size(16.0).color(TESTO3));
        for e in &self.st.errori_dip {
            ui.add_space(8.0);
            ui.colored_label(GIALLO, format!("Controllo non riuscito: {e}"));
        }
        if self.st.falle.is_empty() {
            ui.add_space(24.0);
            let t = if self.cfg.as_ref().is_ok_and(|c| c.dipendenze.is_empty()) {
                "Nessun progetto da controllare. Aggiungine uno nelle impostazioni."
            } else if self.st.ultimo_giro.is_some() {
                "Nessuna falla nota. Bene così."
            } else {
                "Ancora nessun controllo fatto."
            };
            ui.label(RichText::new(t).size(16.0).color(TESTO2));
            return;
        }
        let testi: BTreeMap<String, String> = testi_correzione(&self.st.falle).into_iter().collect();
        let tutti = pacchetti(&self.st.falle);
        let mut repo: Vec<&str> = tutti.iter().map(|p| p.repo.as_str()).collect();
        repo.dedup();
        let mut copia: Option<String> = None;
        for r in repo {
            ui.add_space(30.0);
            ui.horizontal(|ui| {
                ui.label(serif(r, 24.0, true).color(TESTO));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(t) = testi.get(r) {
                        if self.copiato.as_deref() == Some(r) {
                            ui.label(RichText::new("Copiato: incollalo nel tuo assistente o in una issue").size(13.0).color(VERDE));
                        } else if ui.button("Copia le istruzioni per aggiornare").on_hover_text(t).clicked() {
                            ui.ctx().copy_text(t.clone());
                            copia = Some(r.to_string());
                        }
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
            for p in tutti.iter().filter(|p| p.repo == r) {
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} {}", p.nome, p.versione)).monospace().size(15.0).color(TESTO));
                    match &p.fix {
                        Some(f) => ui.label(RichText::new(format!("da aggiornare almeno a {f}")).size(15.0).color(VERDE)),
                        None => ui.label(RichText::new("nessuna correzione pubblicata").size(15.0).color(GIALLO)),
                    };
                });
                for f in &p.falle {
                    ui.horizontal_wrapped(|ui| {
                        etichetta(ui, &f.gravita.to_lowercase(), if grave(&f.gravita) { ROSSO } else { GIALLO });
                        ui.label(RichText::new(&f.titolo).size(14.0).color(TESTO2));
                        let cve: Vec<&str> = f.alias.iter().filter(|a| a.starts_with("CVE-")).map(String::as_str).collect();
                        ui.hyperlink_to(RichText::new(if cve.is_empty() { f.id.clone() } else { cve.join(", ") }).size(13.5), format!("https://osv.dev/vulnerability/{}", f.id));
                    });
                }
            }
        }
        if copia.is_some() {
            self.copiato = copia;
        }
    }

    fn impostazioni(&mut self, ui: &mut egui::Ui) {
        ui.label(serif("Impostazioni", 34.0, true).color(TESTO));
        ui.add_space(2.0);
        ui.label(RichText::new("Cosa legge Radar. Tutto resta su questo computer.").size(16.0).color(TESTO3));
        let Ok(mut cfg) = self.cfg.clone() else {
            ui.add_space(16.0);
            ui.label(RichText::new(format!("Correggi a mano {} e riapri Radar.", self.dir.join("fonti.toml").display())).color(TESTO2));
            return;
        };
        if let Some((ok, t)) = &self.msg {
            ui.add_space(12.0);
            ui.colored_label(if *ok { VERDE } else { GIALLO }, t);
        }
        let mut cambiato = false;
        let mut leggi_subito = false;

        // Fonti
        ui.add_space(30.0);
        ui.label(occhiello("Fonti", TESTO3));
        ui.add_space(4.0);
        if cfg.fonte.is_empty() {
            ui.label(RichText::new("Nessuna fonte ancora. Aggiungi la prima qui sotto.").color(TESTO2));
        }
        let mut togli = None;
        for (i, f) in cfg.fonte.iter().enumerate() {
            let s = self.st.fonti.get(&f.nome);
            let (colore, stato) = match s {
                Some(s) if s.errore.is_some() => (ROSSO, format!("non risponde: {}", s.errore.as_deref().unwrap_or_default())),
                Some(Salute { ok: Some(t), voci, .. }) => (VERDE, format!("letta alle {}, {voci} post", ora_e_giorno(*t))),
                _ => (TESTO3, "non ancora letta".to_string()),
            };
            ui.add_space(8.0);
            riga(ui, colore, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&f.nome).size(15.5).color(TESTO).family(FontFamily::Name("semi".into())));
                    ui.label(RichText::new(&f.sezione).size(14.0).color(TESTO3));
                    if f.allerta {
                        etichetta(ui, "allerta", GIALLO);
                    }
                });
                ui.label(RichText::new(&f.url).size(13.0).color(TESTO3));
                ui.label(RichText::new(stato).size(13.0).color(if colore == ROSSO { ROSSO } else { TESTO3 }));
            }, |ui| {
                if ui.button("Rimuovi").clicked() {
                    togli = Some(i);
                }
            });
        }
        if let Some(i) = togli {
            let f = cfg.fonte.remove(i);
            self.msg = Some((true, format!("Tolta \"{}\".", f.nome)));
            cambiato = true;
        }

        ui.add_space(18.0);
        let sezioni = self.sezioni();
        egui::Frame::default().fill(SURFACE).stroke(Stroke::new(1.0, FILO)).corner_radius(10).inner_margin(egui::Margin::symmetric(22, 18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Aggiungi una fonte").size(16.0).color(TESTO).family(FontFamily::Name("semi".into())));
            ui.add_space(6.0);
            egui::Grid::new("nuova-fonte").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label("Nome");
                ui.add(egui::TextEdit::singleline(&mut self.f_nome).hint_text("Il blog di Mario").desired_width(420.0));
                ui.end_row();
                ui.label("Indirizzo del feed");
                ui.add(egui::TextEdit::singleline(&mut self.f_url).hint_text("https://esempio.it/feed.xml").desired_width(420.0));
                ui.end_row();
                ui.label("Sezione");
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.f_sezione).hint_text("Sicurezza, Notizie, Strumenti…").desired_width(420.0));
                    if !sezioni.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for s in &sezioni {
                                if ui.small_button(s).clicked() {
                                    self.f_sezione = s.clone();
                                }
                            }
                        });
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut self.f_allerta, "Allerta: metti in cima i post che contengono le mie parole, il resto in secondo piano");
                ui.end_row();
            });
            ui.add_space(8.0);
            if ui.button("Aggiungi la fonte").clicked() {
                let (nome, url, sezione) = (self.f_nome.trim().to_string(), self.f_url.trim().to_string(), self.f_sezione.trim().to_string());
                self.msg = Some(if nome.is_empty() || url.is_empty() || sezione.is_empty() {
                    (false, "Servono nome, indirizzo e sezione.".into())
                } else if !(url.starts_with("https://") || url.starts_with("http://")) {
                    (false, "L'indirizzo deve iniziare con https://".into())
                } else if cfg.fonte.iter().any(|f| f.nome == nome) {
                    (false, format!("C'è già una fonte chiamata \"{nome}\"."))
                } else {
                    cfg.fonte.push(Fonte::nuova(&nome, &url, &sezione, self.f_allerta));
                    (self.f_nome.clear(), self.f_url.clear());
                    cambiato = true;
                    leggi_subito = true;
                    (true, format!("Aggiunta \"{nome}\". La leggo adesso: se l'indirizzo non è un feed, qui sopra la vedrai in rosso."))
                });
            }
        });

        // Parole
        ui.add_space(34.0);
        ui.label(occhiello("Parole da seguire", TESTO3));
        ui.add_space(4.0);
        ui.label(RichText::new("Nelle fonti con l'allerta, un post che contiene una di queste parole (intere, maiuscole o minuscole) va in \"Da sistemare\". Separale con una virgola.").color(TESTO2));
        ui.add_space(6.0);
        ui.add(egui::TextEdit::multiline(&mut self.parole_txt).hint_text("nginx, openssl, postgresql, il nome del tuo prodotto…").desired_rows(3).desired_width(f32::INFINITY));
        if ui.button("Salva le parole").clicked() {
            let mut p: Vec<String> = vec![];
            for w in self.parole_txt.split([',', '\n']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()) {
                if !p.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
                    p.push(w);
                }
            }
            self.parole_txt = p.join(", ");
            self.msg = Some((true, format!("{} parole salvate. Valgono per i post che arrivano da adesso.", p.len())));
            cfg.parole = p;
            cambiato = true;
        }

        // Progetti
        ui.add_space(34.0);
        ui.label(occhiello("Progetti da controllare", TESTO3));
        ui.add_space(4.0);
        ui.label(RichText::new("Radar confronta le dipendenze di un package-lock.json o pnpm-lock.yaml con il database pubblico OSV e ti dice quali pacchetti hanno falle note e a che versione aggiornarli.").color(TESTO2));
        let mut togli = None;
        for (i, d) in cfg.dipendenze.iter().enumerate() {
            ui.add_space(8.0);
            riga(ui, TESTO3, |ui| {
                ui.label(RichText::new(&d.nome).size(15.5).color(TESTO).family(FontFamily::Name("semi".into())));
                let dove = if d.ramo.is_empty() { d.lockfile.clone() } else { format!("{}  ·  dal ramo {}", d.lockfile, d.ramo) };
                ui.label(RichText::new(dove).size(13.0).color(TESTO3));
            }, |ui| {
                if ui.button("Rimuovi").clicked() {
                    togli = Some(i);
                }
            });
        }
        if let Some(i) = togli {
            cfg.dipendenze.remove(i);
            cambiato = true;
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.d_nome).hint_text("Nome").desired_width(160.0));
            ui.add(egui::TextEdit::singleline(&mut self.d_file).hint_text("C:\\progetti\\sito\\package-lock.json").desired_width(380.0));
            if ui.button("Aggiungi").clicked() {
                let (nome, file) = (self.d_nome.trim().to_string(), self.d_file.trim().trim_matches('"').to_string());
                self.msg = Some(if nome.is_empty() || file.is_empty() {
                    (false, "Servono un nome e il percorso del lockfile.".into())
                } else if !(file.ends_with("package-lock.json") || file.ends_with("pnpm-lock.yaml")) {
                    (false, "Il file deve essere un package-lock.json o un pnpm-lock.yaml.".into())
                } else if !Path::new(&file).exists() {
                    (false, format!("Non trovo {file}."))
                } else {
                    cfg.dipendenze.push(Dip { nome: nome.clone(), lockfile: file, ramo: String::new() });
                    (self.d_nome.clear(), self.d_file.clear());
                    cambiato = true;
                    leggi_subito = true;
                    (true, format!("Aggiunto \"{nome}\". Lo controllo adesso."))
                });
            }
        });

        // Avvisi e cartella
        ui.add_space(34.0);
        ui.label(occhiello("Avvisi su Discord", TESTO3));
        ui.add_space(4.0);
        ui.label(RichText::new("Per ricevere le cose urgenti anche a finestra chiusa, crea un webhook in un canale Discord e mettilo nella variabile d'ambiente RADAR_WEBHOOK.").color(TESTO2));
        ui.add_space(34.0);
        ui.label(occhiello("Dove stanno i dati", TESTO3));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.dir.display().to_string()).monospace().color(TESTO2));
            if ui.small_button("Apri la cartella").clicked() {
                let _ = std::process::Command::new(if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(&self.dir).spawn();
            }
        });

        if cambiato {
            match salva_config(&self.dir, &cfg) {
                Ok(()) => self.cfg = Ok(cfg),
                Err(e) => self.msg = Some((false, format!("Non riesco a salvare: {e}"))),
            }
            if leggi_subito {
                self.avvia(ui.ctx());
            }
        }
    }
}

/// Un post: occhiello, titolo, riassunto. Tutto il blocco è cliccabile; tasto destro per letto/non letto.
fn articolo(ui: &mut egui::Ui, chiave: &str, v: &Voce, mostra_sezione: bool) -> Option<Azione> {
    let sfondo = ui.painter().add(egui::Shape::Noop);
    let alto = ui.cursor().top();
    let dentro = ui.vertical(|ui| {
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !v.letto {
                ui.label(RichText::new("●").size(9.0).color(VERDE));
            }
            ui.label(RichText::new(testa(v, mostra_sezione)).size(12.0).color(TESTO3).extra_letter_spacing(0.3));
            match v.prio {
                0 => etichetta(ui, "urgente", ROSSO),
                1 => etichetta(ui, "importante", GIALLO),
                _ => {}
            }
            for t in &v.tocca {
                etichetta(ui, t, VERDE);
            }
        });
        ui.add_space(2.0);
        ui.label(serif(&v.titolo, 19.5, !v.letto).color(if v.letto { TESTO3 } else { TESTO }));
        if let Some(e) = estratto(v) {
            ui.add_space(2.0);
            ui.label(RichText::new(e).size(14.5).color(if v.letto { TESTO3 } else { TESTO2 }));
        }
        ui.add_space(14.0);
    });
    let rect = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), alto..=dentro.response.rect.bottom());
    let r = ui.interact(rect, ui.id().with(chiave), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() {
        ui.painter().set(sfondo, egui::Shape::rect_filled(rect.expand2(egui::vec2(14.0, 0.0)), 8, SURFACE));
    } else {
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, FILO));
    }
    let mut azione = r.clicked().then(|| Azione::Apri(chiave.to_string()));
    r.context_menu(|ui| {
        if ui.button(if v.letto { "Segna come non letto" } else { "Segna come letto" }).clicked() {
            azione = Some(Azione::Letto(chiave.to_string(), !v.letto));
            ui.close_menu();
        }
        if ui.button("Copia il link").clicked() {
            ui.ctx().copy_text(v.link.clone());
            ui.close_menu();
        }
    });
    azione
}

/// Una riga con spia colorata, testo a sinistra e azione a destra.
fn riga(ui: &mut egui::Ui, colore: Color32, testo: impl FnOnce(&mut egui::Ui), azione: impl FnOnce(&mut egui::Ui)) {
    let largo = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.label(RichText::new("●").size(11.0).color(colore));
        ui.allocate_ui_with_layout(egui::vec2(largo - 210.0, 0.0), Layout::top_down(Align::Min), testo);
        ui.with_layout(Layout::right_to_left(Align::Min), azione);
    });
}

/// Colonna di lettura centrata, larga al massimo COLONNA.
fn colonna<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = ui.available_width().min(COLONNA);
    let margine = ((ui.available_width() - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(margine);
        ui.vertical(|ui| {
            ui.set_width(w);
            f(ui)
        })
        .inner
    })
    .inner
}

/// Voce della barra delle sezioni, sottolineata in verde quando è attiva.
fn voce_nav(ui: &mut egui::Ui, attiva: bool, nome: &str, n: usize, colore_n: Color32) -> bool {
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(RichText::new(nome).size(15.0).family(FontFamily::Name("semi".into())).color(if attiva { TESTO } else { TESTO3 }));
            if n > 0 {
                ui.label(RichText::new(n.to_string()).size(12.5).color(colore_n));
            }
        })
        .response;
    let r = ui.interact(r.rect, ui.id().with(("nav", nome)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if attiva || r.hovered() {
        ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 5.0, Stroke::new(2.0, if attiva { VERDE } else { TESTO3 }));
    }
    r.clicked()
}

fn pacchetti(falle: &[Falla]) -> Vec<Pacchetto<'_>> {
    let mut m: BTreeMap<(String, String, String), Pacchetto> = BTreeMap::new();
    for f in falle {
        let p = m.entry((f.repo.clone(), f.pacchetto.clone(), f.versione.clone())).or_insert_with(|| Pacchetto {
            repo: f.repo.clone(),
            nome: f.pacchetto.clone(),
            versione: f.versione.clone(),
            fix: None,
            gravi: 0,
            falle: vec![],
        });
        if grave(&f.gravita) {
            p.gravi += 1;
        }
        if let Some(x) = &f.fix {
            if p.fix.as_ref().is_none_or(|y| versione(x) > versione(y)) {
                p.fix = Some(x.clone()); // serve la più alta tra le correzioni
            }
        }
        p.falle.push(f);
    }
    let mut v: Vec<Pacchetto> = m.into_values().collect();
    v.sort_by(|a, b| a.repo.cmp(&b.repo).then(b.gravi.cmp(&a.gravi)));
    v
}

fn caratteri(ctx: &egui::Context) {
    // Caratteri di sistema letti al volo: l'eseguibile resta piccolo. Se mancano, egui usa i suoi.
    fn carica(f: &mut egui::FontDefinitions, nome: &str, file: &str) -> bool {
        fs::read(format!("C:/Windows/Fonts/{file}")).map(|b| f.font_data.insert(nome.into(), Arc::new(egui::FontData::from_owned(b)))).is_ok()
    }
    let mut f = egui::FontDefinitions::default();
    let base = f.families[&FontFamily::Proportional].clone();
    let ui = carica(&mut f, "ui", "segoeui.ttf");
    let semi = carica(&mut f, "ui-semi", "seguisb.ttf");
    let serif = carica(&mut f, "serif", "georgia.ttf");
    let serif_b = carica(&mut f, "serif-b", "georgiab.ttf");
    let mono = carica(&mut f, "mono", "CascadiaMono.ttf");
    let catena = |prima: &[(&str, bool)]| -> Vec<String> { prima.iter().filter(|(_, ok)| *ok).map(|(n, _)| n.to_string()).chain(base.iter().cloned()).collect() };
    f.families.insert(FontFamily::Proportional, catena(&[("ui", ui)]));
    f.families.insert(FontFamily::Name("semi".into()), catena(&[("ui-semi", semi), ("ui", ui)]));
    f.families.insert(FontFamily::Name("titolo".into()), catena(&[("serif", serif)]));
    f.families.insert(FontFamily::Name("titolo-b".into()), catena(&[("serif-b", serif_b), ("serif", serif)]));
    if mono {
        f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into());
    }
    ctx.set_fonts(f);
}

fn serif(t: &str, size: f32, grassetto: bool) -> RichText {
    RichText::new(t).size(size).family(FontFamily::Name(if grassetto { "titolo-b" } else { "titolo" }.into()))
}

fn occhiello(t: &str, colore: Color32) -> RichText {
    RichText::new(t.to_uppercase()).size(12.0).color(colore).extra_letter_spacing(1.2).family(FontFamily::Name("semi".into()))
}

fn etichetta(ui: &mut egui::Ui, testo: &str, colore: Color32) {
    ui.label(RichText::new(format!(" {testo} ")).size(11.5).color(colore).background_color(colore.gamma_multiply(0.14)));
}

/// Occhiello del post: sezione (in prima pagina e nella ricerca) e fonte.
fn testa(v: &Voce, sezione: bool) -> String {
    if sezione { format!("{}  ·  {}", v.area.to_uppercase(), v.fonte) } else { v.fonte.clone() }
}

/// Riassunto di due righe circa, tagliato su uno spazio. Niente se è solo un link o ripete il titolo.
fn estratto(v: &Voce) -> Option<String> {
    let t = v.testo.trim();
    if t.is_empty() || t.starts_with("http") || t == v.titolo {
        return None;
    }
    if t.chars().count() <= 230 {
        return Some(t.to_string());
    }
    let corto: String = t.chars().take(230).collect();
    Some(format!("{}…", corto.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&corto)))
}

/// "2026-11-26" -> ("mercoledì", "26 novembre"); oggi e ieri per nome.
fn giorno_bello(g: &str) -> (String, String) {
    let Ok(d) = NaiveDate::parse_from_str(g, "%Y-%m-%d") else { return ("senza data".into(), String::new()) };
    let oggi = Local::now().date_naive();
    let settimana = GIORNI[d.weekday().num_days_from_monday() as usize];
    let data = format!("{} {}", d.day(), MESI[d.month0() as usize]);
    if d == oggi {
        ("Oggi".into(), format!("{settimana} {data}"))
    } else if Some(d) == oggi.pred_opt() {
        ("Ieri".into(), format!("{settimana} {data}"))
    } else {
        (settimana.into(), data)
    }
}

fn data_lunga() -> String {
    let d = Local::now().date_naive();
    format!("{} {} {} {}", GIORNI[d.weekday().num_days_from_monday() as usize], d.day(), MESI[d.month0() as usize], d.year())
}

fn ora(t: i64) -> String {
    DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default()
}

fn ora_e_giorno(t: i64) -> String {
    DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&Local).format("%d/%m %H:%M").to_string()).unwrap_or_default()
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn estratto_taglia_su_parola() {
        let mut v = Voce { fonte: "f".into(), area: "AI".into(), titolo: "t".into(), link: String::new(), data: None, visto: 0, prio: 2, tocca: vec![], testo: "parola ".repeat(60), letto: false, rumore: false };
        let e = estratto(&v).unwrap();
        assert!(e.ends_with("parola…") && e.chars().count() <= 231, "{e}");
        v.testo = "https://tracker".into();
        assert!(estratto(&v).is_none());
    }

    #[test]
    fn pacchetti_uniti_con_correzione_piu_alta() {
        let f = |fix: &str, g: &str| Falla { repo: "sito".into(), cartella: String::new(), pacchetto: "postcss".into(), versione: "8.4.31".into(), id: fix.into(), alias: vec![], gravita: g.into(), fix: Some(fix.into()), titolo: String::new() };
        let falle = [f("8.5.12", "HIGH"), f("8.5.23", "MODERATE"), f("8.5.18", "HIGH")];
        let p = pacchetti(&falle);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].fix.as_deref(), p[0].gravi, p[0].falle.len()), (Some("8.5.23"), 2, 3));
    }
}
