//! Radar: le notizie che vuoi seguire e le falle nelle dipendenze dei tuoi progetti, in una casella da smistare.
//! Doppio clic su radar.exe apre la finestra. `radar --giro` fa un controllo senza finestra (per un'attività pianificata).
//! Configurazione e stato stanno in %APPDATA%\Radar (Windows) o ~/.config/radar; RADAR_DIR o un argomento li spostano.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod motore;

use chrono::{DateTime, Datelike, Local, NaiveDate};
use eframe::egui::{self, Align, Align2, Color32, FontFamily, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, TextStyle, pos2, vec2};
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use motore::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{env, fs};

// Palette del tema scuro di GitHub (Primer): stessi ruoli, stessi valori.
const INSET: Color32 = Color32::from_rgb(0x01, 0x04, 0x09); // testata
const CANVAS: Color32 = Color32::from_rgb(0x0d, 0x11, 0x17);
const SUBTLE: Color32 = Color32::from_rgb(0x15, 0x1b, 0x23); // intestazioni dei riquadri, hover
const OVERLAY: Color32 = Color32::from_rgb(0x21, 0x28, 0x30); // voce attiva, bottoni
const BORDO: Color32 = Color32::from_rgb(0x3d, 0x44, 0x4d);
const FILO: Color32 = Color32::from_rgb(0x2a, 0x31, 0x3c); // divisori tra le righe
const FG: Color32 = Color32::from_rgb(0xf0, 0xf6, 0xfc);
const MUTED: Color32 = Color32::from_rgb(0x91, 0x98, 0xa1);
const SPENTO: Color32 = Color32::from_rgb(0x65, 0x6c, 0x76);
const ACCENT: Color32 = Color32::from_rgb(0x44, 0x93, 0xf8);
const SUCCESS: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);
const DANGER: Color32 = Color32::from_rgb(0xf8, 0x51, 0x49);
const ATTENTION: Color32 = Color32::from_rgb(0xd2, 0x99, 0x22);
const VERDE_BOTTONE: Color32 = Color32::from_rgb(0x23, 0x86, 0x36);

const OGNI: i64 = 3600; // un controllo all'ora a finestra aperta
const ALTEZZA: f32 = 56.0; // riga di una notizia
const PER_FONTE: usize = 3; // notizie per fonte in un gruppo prima di "Altre N da …"
const MAX_POST: usize = 300;
const MESI: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
const MESI_LUNGHI: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const GIORNI: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];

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
        viewport: egui::ViewportBuilder::default().with_title("Radar").with_inner_size([1280.0, 860.0]).with_min_inner_size([860.0, 520.0]),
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
    DaLeggere,
    DaSistemare,
    Tutte,
    Sezione(String),
    Falle,
    Impostazioni,
}

enum Azione {
    Apri(String),
    Letto(String, bool),
    Vai(Vista),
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
    aperti: HashSet<String>, // gruppo|fonte aperti con "Altre N da …"
    f_nome: String,
    f_url: String,
    f_sezione: String,
    f_allerta: bool,
    parole_txt: String,
    d_nome: String,
    d_file: String,
    msg: Option<(bool, String)>,
}

impl App {
    fn new(cc: &eframe::CreationContext, dir: PathBuf) -> Self {
        caratteri(&cc.egui_ctx);
        let mut v = egui::Visuals::dark();
        v.panel_fill = CANVAS;
        v.window_fill = SUBTLE;
        v.window_stroke = Stroke::new(1.0, BORDO);
        v.extreme_bg_color = CANVAS; // campi di testo
        v.faint_bg_color = SUBTLE;
        v.override_text_color = Some(FG);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = Color32::from_rgb(0x1f, 0x6f, 0xeb).gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDO);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, FG);
        for (w, fondo, bordo) in [
            (&mut v.widgets.inactive, OVERLAY, BORDO),
            (&mut v.widgets.hovered, Color32::from_rgb(0x26, 0x2c, 0x36), Color32::from_rgb(0x65, 0x6c, 0x76)),
            (&mut v.widgets.active, Color32::from_rgb(0x2a, 0x31, 0x3c), Color32::from_rgb(0x65, 0x6c, 0x76)),
        ] {
            w.weak_bg_fill = fondo;
            w.bg_fill = fondo;
            w.bg_stroke = Stroke::new(1.0, bordo);
            w.fg_stroke = Stroke::new(1.0, FG);
            w.corner_radius = egui::CornerRadius::same(6);
            w.expansion = 0.0;
        }
        v.widgets.open = v.widgets.active;
        cc.egui_ctx.set_visuals(v);
        cc.egui_ctx.style_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.spacing.button_padding = vec2(12.0, 5.0);
            s.spacing.interact_size.y = 30.0;
            s.text_styles.insert(TextStyle::Body, f(14.5));
            s.text_styles.insert(TextStyle::Button, fs(14.0));
            s.text_styles.insert(TextStyle::Small, f(12.5));
            s.text_styles.insert(TextStyle::Monospace, fm(13.5));
        });
        let cfg = config(&dir);
        let parole_txt = cfg.as_ref().map(|c| c.parole.join(", ")).unwrap_or_default();
        Self {
            cfg,
            st: carica(&dir),
            dir,
            vista: Vista::DaLeggere,
            cerca: String::new(),
            solo_non_letti: false,
            mostra_rumore: false,
            in_corso: None,
            errore: None,
            copiato: None,
            aperti: HashSet::new(),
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

    /// Sezioni nell'ordine delle fonti; in coda quelle rimaste solo nei post vecchi.
    fn sezioni(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for s in self.cfg.as_ref().map(|c| c.fonte.iter().map(|f| f.sezione.clone()).collect::<Vec<_>>()).unwrap_or_default().into_iter().chain(self.st.voci.values().map(|v| v.area.clone())) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    fn da_sistemare(v: &Voce) -> bool {
        v.prio <= 1 && !v.rumore
    }

    /// Chiavi dei post della vista, dal più recente. Con una ricerca, cerca in tutte le notizie.
    fn voci(&self) -> Vec<String> {
        let cerca = self.cerca.trim().to_lowercase();
        let mut k: Vec<(&String, &Voce)> = self
            .st
            .voci
            .iter()
            .filter(|(_, v)| {
                if !cerca.is_empty() {
                    return v.titolo.to_lowercase().contains(&cerca) || v.testo.to_lowercase().contains(&cerca) || v.fonte.to_lowercase().contains(&cerca) || v.tocca.iter().any(|t| t.contains(&cerca));
                }
                match &self.vista {
                    Vista::DaLeggere => !v.letto && !v.rumore,
                    Vista::DaSistemare => Self::da_sistemare(v) && (!self.solo_non_letti || !v.letto),
                    Vista::Tutte => !v.rumore && (!self.solo_non_letti || !v.letto),
                    Vista::Sezione(s) => v.area == *s && (!v.rumore || self.mostra_rumore) && (!self.solo_non_letti || !v.letto),
                    _ => false,
                }
            })
            .collect();
        k.sort_by(|(_, a), (_, b)| b.giorno().cmp(&a.giorno()).then(b.visto.cmp(&a.visto)));
        k.into_iter().map(|(k, _)| k.clone()).collect()
    }

    fn conta(&self, f: impl Fn(&Voce) -> bool) -> usize {
        self.st.voci.values().filter(|v| f(v)).count()
    }

    fn applica(&mut self, ctx: &egui::Context, azioni: Vec<Azione>) {
        let mut salvare = false;
        for a in azioni {
            match a {
                Azione::Apri(k) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        ctx.open_url(egui::OpenUrl::new_tab(&v.link));
                        v.letto = true;
                        salvare = true;
                    }
                }
                Azione::Letto(k, b) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        v.letto = b;
                        salvare = true;
                    }
                }
                Azione::Vai(v) => {
                    self.vista = v;
                    self.cerca.clear();
                }
            }
        }
        if salvare {
            self.salva();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(Ok(r)) = self.in_corso.as_ref().map(|rx| rx.try_recv()) {
            self.in_corso = None;
            match r {
                Ok(mut nuovo) => {
                    for (k, v) in nuovo.voci.iter_mut() {
                        if self.st.voci.get(k).is_some_and(|o| o.letto) {
                            v.letto = true; // letto mentre il controllo girava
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

        egui::TopBottomPanel::top("testata").exact_height(60.0).frame(egui::Frame::default().fill(INSET).stroke(Stroke::new(1.0, BORDO)).inner_margin(egui::Margin::symmetric(20, 0))).show(ctx, |ui| self.testata(ui));
        let mut azioni = vec![];
        egui::SidePanel::left("menu").exact_width(260.0).resizable(false).frame(egui::Frame::default().fill(CANVAS).stroke(Stroke::new(1.0, FILO)).inner_margin(egui::Margin { left: 16, right: 16, top: 20, bottom: 16 })).show(ctx, |ui| {
            azioni.extend(self.menu(ui));
        });
        egui::CentralPanel::default().frame(egui::Frame::default().fill(CANVAS)).show(ctx, |ui| {
            let id = if self.cerca.trim().is_empty() { format!("{:?}", self.vista) } else { "ricerca".into() };
            egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
                egui::Frame::default().inner_margin(egui::Margin { left: 32, right: 32, top: 24, bottom: 48 }).show(ui, |ui| {
                    ui.set_max_width(1040.0);
                    let a = if !self.cerca.trim().is_empty() {
                        self.risultati(ui)
                    } else {
                        match self.vista.clone() {
                            Vista::DaLeggere => self.pagina_da_leggere(ui),
                            Vista::DaSistemare => self.pagina_da_sistemare(ui),
                            Vista::Tutte => self.pagina_elenco(ui, "Tutte le notizie", None),
                            Vista::Sezione(s) => self.pagina_elenco(ui, &s.clone(), Some(s)),
                            Vista::Falle => self.pagina_falle(ui),
                            Vista::Impostazioni => {
                                self.impostazioni(ui);
                                vec![]
                            }
                        }
                    };
                    azioni.extend(a);
                });
            });
        });
        self.applica(ctx, azioni);
    }
}

impl App {
    fn testata(&mut self, ui: &mut egui::Ui) {
        let mut aggiorna = false;
        let rotte = self.st.fonti.iter().filter(|(n, s)| s.errore.is_some() && self.cfg.as_ref().is_ok_and(|c| c.fonte.iter().any(|f| &f.nome == *n))).count();
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("Radar").font(fs(17.0)).color(FG));
            ui.add_space(28.0);
            let r = ui.add(egui::TextEdit::singleline(&mut self.cerca).id(egui::Id::new("cerca")).hint_text("Cerca nelle notizie   Ctrl+F").desired_width(360.0).margin(egui::Margin::symmetric(10, 6)));
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.cerca.clear();
            }
            if !self.cerca.trim().is_empty() && ui.button("Cancella").clicked() {
                self.cerca.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.in_corso.is_some() {
                    ui.spinner();
                    ui.label(RichText::new("Leggo le fonti").font(f(13.0)).color(MUTED));
                } else {
                    aggiorna = ui.button("Aggiorna").clicked();
                    if let Some(t) = self.st.ultimo_giro {
                        ui.label(RichText::new(format!("Aggiornato alle {}", ora(t))).font(f(13.0)).color(MUTED));
                    }
                }
                if rotte > 0 {
                    let t = if rotte == 1 { "1 fonte non risponde".to_string() } else { format!("{rotte} fonti non rispondono") };
                    if ui.add(egui::Label::new(RichText::new(t).font(f(13.0)).color(ATTENTION)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.vista = Vista::Impostazioni;
                        self.cerca.clear();
                    }
                    ui.add_space(8.0);
                }
            });
        });
        if aggiorna {
            self.avvia(ui.ctx());
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let mut azioni = vec![];
        ui.spacing_mut().item_spacing.y = 2.0;
        let cercando = !self.cerca.trim().is_empty();
        let attiva = |v: &Vista| !cercando && self.vista == *v;
        let gravi = pacchetti(&self.st.falle).iter().filter(|p| p.gravi > 0).count();
        let da_leggere = self.conta(|v| !v.letto && !v.rumore);
        let da_sistemare = self.conta(|v| Self::da_sistemare(v) && !v.letto) + gravi;
        let con_falle = !self.st.falle.is_empty() || self.cfg.as_ref().is_ok_and(|c| !c.dipendenze.is_empty());

        let voci = [
            (Vista::DaLeggere, "Da leggere", da_leggere, false),
            (Vista::DaSistemare, "Da sistemare", da_sistemare, true),
            (Vista::Tutte, "Tutte le notizie", 0, false),
        ];
        for (v, t, n, rosso) in voci {
            if voce_menu(ui, attiva(&v), t, n, rosso) {
                azioni.push(Azione::Vai(v));
            }
        }
        let sezioni = self.sezioni();
        if !sezioni.is_empty() {
            ui.add_space(18.0);
            ui.label(RichText::new("Sezioni").font(fs(12.5)).color(MUTED));
            ui.add_space(4.0);
            for s in sezioni {
                let n = self.conta(|v| v.area == s && !v.letto && !v.rumore);
                let v = Vista::Sezione(s.clone());
                if voce_menu(ui, attiva(&v), &s, n, false) {
                    azioni.push(Azione::Vai(v));
                }
            }
        }
        ui.add_space(18.0);
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, FILO));
        ui.add_space(14.0);
        if con_falle && voce_menu(ui, attiva(&Vista::Falle), "Falle nelle dipendenze", self.st.falle.len(), gravi > 0) {
            azioni.push(Azione::Vai(Vista::Falle));
        }
        if voce_menu(ui, attiva(&Vista::Impostazioni), "Fonti e impostazioni", 0, false) {
            azioni.push(Azione::Vai(Vista::Impostazioni));
        }
        azioni
    }

    fn titolo_pagina(&mut self, ui: &mut egui::Ui, titolo: &str, sotto: &str, filtro: bool, chiavi: &[String]) -> Vec<Azione> {
        let mut azioni = vec![];
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(titolo).font(fs(22.0)).color(FG));
                if !sotto.is_empty() {
                    ui.label(RichText::new(sotto).font(f(14.0)).color(MUTED));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let non_lette: Vec<&String> = chiavi.iter().filter(|k| !self.st.voci[*k].letto).collect();
                if !non_lette.is_empty() && ui.button("Segna tutte come lette").clicked() {
                    azioni.extend(non_lette.iter().map(|k| Azione::Letto((*k).clone(), true)));
                }
                if filtro {
                    ui.add_space(6.0);
                    segmento(ui, &mut self.solo_non_letti, ["Da leggere", "Tutte"]);
                }
            });
        });
        ui.add_space(18.0);
        azioni
    }

    fn pagina_da_leggere(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        if self.cfg.as_ref().is_ok_and(|c| c.fonte.is_empty() && c.dipendenze.is_empty()) {
            return self.benvenuto(ui);
        }
        let chiavi = self.voci();
        let sotto = match chiavi.len() {
            0 => String::new(),
            1 => "Una notizia nuova dall'ultima volta che hai guardato.".into(),
            n => format!("{n} notizie nuove, raggruppate per sezione."),
        };
        let mut azioni = self.titolo_pagina(ui, "Da leggere", &sotto, false, &chiavi);

        let gravi = pacchetti(&self.st.falle).iter().filter(|p| p.gravi > 0).count();
        let avvisi = self.conta(|v| Self::da_sistemare(v) && !v.letto);
        if gravi + avvisi > 0 {
            let mut parti = vec![];
            if gravi > 0 {
                parti.push(if gravi == 1 { "un pacchetto con falle gravi".to_string() } else { format!("{gravi} pacchetti con falle gravi") });
            }
            if avvisi > 0 {
                parti.push(if avvisi == 1 { "una notizia con le tue parole".to_string() } else { format!("{avvisi} notizie con le tue parole") });
            }
            let n = gravi + avvisi;
            let testo = format!("{} da sistemare: {}.", if n == 1 { "Una cosa".to_string() } else { format!("{n} cose") }, parti.join(" e "));
            egui::Frame::default().fill(DANGER.gamma_multiply(0.10)).stroke(Stroke::new(1.0, DANGER.gamma_multiply(0.45))).corner_radius(6).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                    icona(ui.painter(), r.center(), DANGER, true);
                    ui.label(RichText::new(testo).font(f(14.5)).color(FG));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Vedi").clicked() {
                            azioni.push(Azione::Vai(Vista::DaSistemare));
                        }
                    });
                });
            });
            ui.add_space(20.0);
        }

        if chiavi.is_empty() {
            vuoto(ui, "Hai letto tutto.", "Le novità arrivano da sole: Radar controlla le fonti ogni ora.");
            return azioni;
        }
        azioni.extend(self.gruppi_per_sezione(ui, &chiavi));
        azioni
    }

    fn pagina_da_sistemare(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let chiavi = self.voci();
        let mut azioni = self.titolo_pagina(ui, "Da sistemare", "Falle gravi nei tuoi progetti e notizie che contengono le tue parole.", true, &chiavi);
        let gravi: Vec<(String, String, String, Option<String>, usize, usize)> = pacchetti(&self.st.falle).into_iter().filter(|p| p.gravi > 0).map(|p| (p.repo, p.nome, p.versione, p.fix, p.gravi, p.falle.len())).collect();
        if gravi.is_empty() && chiavi.is_empty() {
            vuoto(ui, "Niente da sistemare.", "Qui finiscono le falle gravi nelle dipendenze e le notizie delle fonti con l'allerta che contengono le tue parole.");
            return azioni;
        }
        if !gravi.is_empty() {
            gruppo(ui, "Falle gravi nelle dipendenze", gravi.len(), None, |ui| {
                for (repo, nome, versione, fix, n_gravi, n) in &gravi {
                    let dove = match fix {
                        Some(x) => format!("da aggiornare almeno a {x}"),
                        None => "nessuna correzione pubblicata".into(),
                    };
                    let meta = format!("{repo}  ·  {n_gravi} gravi su {n}");
                    if riga(ui, &meta, &[], &format!("{nome} {versione}"), false, DANGER, true, true, &dove, "Vedi le falle").0.clicked() {
                        azioni.push(Azione::Vai(Vista::Falle));
                    }
                }
            });
            ui.add_space(20.0);
        }
        if !chiavi.is_empty() {
            gruppo(ui, "Notizie con le tue parole", chiavi.len(), None, |ui| {
                for k in chiavi.iter().take(MAX_POST) {
                    if let Some(a) = riga_post(ui, k, &self.st.voci[k], true) {
                        azioni.push(a);
                    }
                }
            });
        }
        azioni
    }

    fn pagina_elenco(&mut self, ui: &mut egui::Ui, titolo: &str, sezione: Option<String>) -> Vec<Azione> {
        let chiavi = self.voci();
        let sotto = match &sezione {
            Some(s) => {
                let fonti: Vec<String> = self.cfg.as_ref().map(|c| c.fonte.iter().filter(|f| &f.sezione == s).map(|f| f.nome.clone()).collect()).unwrap_or_default();
                if fonti.is_empty() { String::new() } else { format!("Da {}.", fonti.join(", ")) }
            }
            None => "Gli ultimi 30 giorni di tutte le fonti, per sezione.".into(),
        };
        let mut azioni = self.titolo_pagina(ui, titolo, &sotto, true, &chiavi);
        if let Some(s) = &sezione {
            let rumore = self.conta(|v| &v.area == s && v.rumore);
            if rumore > 0 {
                ui.checkbox(&mut self.mostra_rumore, format!("Mostra anche le {rumore} notizie senza le tue parole"));
                ui.add_space(12.0);
            }
        }
        if chiavi.is_empty() {
            vuoto(ui, if self.solo_non_letti { "Hai letto tutto qui." } else { "Ancora niente qui." }, "Le notizie arrivano a ogni controllo, una volta all'ora.");
            return azioni;
        }
        match sezione {
            Some(_) => azioni.extend(self.gruppi_per_giorno(ui, &chiavi)),
            None => azioni.extend(self.gruppi_per_sezione(ui, &chiavi)),
        }
        azioni
    }

    fn risultati(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let chiavi = self.voci();
        let n = match chiavi.len() {
            0 => "Nessuna notizia".to_string(),
            1 => "Una notizia".to_string(),
            n => format!("{n} notizie"),
        };
        let mut azioni = self.titolo_pagina(ui, &format!("Risultati per “{}”", self.cerca.trim()), &format!("{n} in tutte le sezioni. Esc per tornare indietro."), false, &chiavi);
        if chiavi.is_empty() {
            vuoto(ui, "Niente con questa parola.", "La ricerca guarda titolo, riassunto e nome della fonte degli ultimi 30 giorni.");
            return azioni;
        }
        azioni.extend(self.gruppi_per_sezione(ui, &chiavi));
        azioni
    }

    fn gruppi_per_sezione(&mut self, ui: &mut egui::Ui, chiavi: &[String]) -> Vec<Azione> {
        let mut azioni = vec![];
        let mut per: BTreeMap<usize, (String, Vec<&String>)> = BTreeMap::new();
        let ordine = self.sezioni();
        for k in chiavi {
            let s = &self.st.voci[k].area;
            let i = ordine.iter().position(|x| x == s).unwrap_or(usize::MAX);
            per.entry(i).or_insert_with(|| (s.clone(), vec![])).1.push(k);
        }
        let mut apri = None;
        for (_, (s, ks)) in per {
            let segna = ks.iter().any(|k| !self.st.voci[*k].letto);
            let ks: Vec<&String> = ks.into_iter().take(MAX_POST).collect();
            let cliccato = gruppo(ui, &s, ks.len(), segna.then_some("Segna come lette"), |ui| {
                let (a, x) = righe(ui, &self.st.voci, &ks, &s, &self.aperti, false);
                azioni.extend(a);
                apri = apri.take().or(x);
            });
            if cliccato {
                azioni.extend(ks.iter().map(|k| Azione::Letto((*k).clone(), true)));
            }
            ui.add_space(20.0);
        }
        self.apri_chiudi(apri);
        azioni
    }

    fn apri_chiudi(&mut self, chiave: Option<String>) {
        if let Some(k) = chiave {
            if !self.aperti.remove(&k) {
                self.aperti.insert(k);
            }
        }
    }

    fn gruppi_per_giorno(&mut self, ui: &mut egui::Ui, chiavi: &[String]) -> Vec<Azione> {
        let mut azioni = vec![];
        let mut gruppi: Vec<(String, Vec<&String>)> = vec![];
        for k in chiavi.iter().take(MAX_POST) {
            let g = self.st.voci[k].giorno();
            match gruppi.last_mut() {
                Some((x, v)) if *x == g => v.push(k),
                _ => gruppi.push((g, vec![k])),
            }
        }
        let mut apri = None;
        for (g, ks) in gruppi {
            let cliccato = gruppo(ui, &giorno_lungo(&g), ks.len(), ks.iter().any(|k| !self.st.voci[*k].letto).then_some("Segna come lette"), |ui| {
                let (a, x) = righe(ui, &self.st.voci, &ks, &g, &self.aperti, false);
                azioni.extend(a);
                apri = apri.take().or(x);
            });
            if cliccato {
                azioni.extend(ks.iter().map(|k| Azione::Letto((*k).clone(), true)));
            }
            ui.add_space(20.0);
        }
        self.apri_chiudi(apri);
        if chiavi.len() > MAX_POST {
            ui.label(RichText::new(format!("Altre {} più vecchie: cercale con la ricerca.", chiavi.len() - MAX_POST)).color(MUTED));
        }
        azioni
    }

    fn pagina_falle(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let azioni = self.titolo_pagina(ui, "Falle nelle dipendenze", "I lockfile dei tuoi progetti confrontati con il database pubblico OSV.", false, &[]);
        for e in &self.st.errori_dip {
            ui.colored_label(ATTENTION, format!("Controllo non riuscito: {e}"));
            ui.add_space(8.0);
        }
        if self.st.falle.is_empty() {
            let (t, d) = if self.cfg.as_ref().is_ok_and(|c| c.dipendenze.is_empty()) {
                ("Nessun progetto da controllare.", "Aggiungi un package-lock.json o un pnpm-lock.yaml in Fonti e impostazioni.")
            } else if self.st.ultimo_giro.is_some() {
                ("Nessuna falla nota.", "Le dipendenze dei tuoi progetti non hanno falle pubblicate su OSV.")
            } else {
                ("Ancora nessun controllo.", "Il primo parte da solo tra pochi secondi.")
            };
            vuoto(ui, t, d);
            return azioni;
        }
        let testi: BTreeMap<String, String> = testi_correzione(&self.st.falle).into_iter().collect();
        let tutti = pacchetti(&self.st.falle);
        let mut repo: Vec<String> = tutti.iter().map(|p| p.repo.clone()).collect();
        repo.dedup();
        for r in repo {
            let n = self.st.falle.iter().filter(|f| f.repo == r).count();
            let etichetta = if self.copiato.as_deref() == Some(r.as_str()) { "Copiate negli appunti" } else { "Copia le istruzioni per aggiornare" };
            let copia = gruppo(ui, &r, n, testi.contains_key(&r).then_some(etichetta), |ui| {
                for p in tutti.iter().filter(|p| p.repo == r) {
                    for fa in &p.falle {
                        let cve: Vec<&str> = fa.alias.iter().filter(|a| a.starts_with("CVE-")).map(String::as_str).collect();
                        let codice = if cve.is_empty() { fa.id.clone() } else { cve.join(", ") };
                        let meta = format!("{} {}  ·  gravità {}  ·  {codice}", p.nome, p.versione, gravita(&fa.gravita));
                        let destra = match &p.fix {
                            Some(x) => format!("aggiorna a {x}"),
                            None => "nessuna correzione".into(),
                        };
                        let colore = if grave(&fa.gravita) { DANGER } else { ATTENTION };
                        if riga(ui, &meta, &[], &fa.titolo, false, colore, true, false, &destra, "Apri su OSV").0.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://osv.dev/vulnerability/{}", fa.id)));
                        }
                    }
                }
            });
            if copia {
                if let Some(t) = testi.get(&r) {
                    ui.ctx().copy_text(t.clone());
                    self.copiato = Some(r.clone());
                }
            }
            ui.add_space(20.0);
        }
        ui.label(RichText::new("Contano anche i pacchetti usati solo in sviluppo: per quelli la gravità reale è più bassa.").font(f(13.0)).color(MUTED));
        azioni
    }

    fn benvenuto(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let mut azioni = vec![];
        egui::Frame::default().stroke(Stroke::new(1.0, BORDO)).corner_radius(6).inner_margin(egui::Margin::symmetric(40, 36)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Aggiungi la prima fonte").font(fs(22.0)).color(FG));
            ui.add_space(4.0);
            ui.label(RichText::new("Radar legge una volta all'ora i feed che scegli e ti mostra le novità come una casella da smistare.").font(f(15.0)).color(MUTED));
            ui.add_space(20.0);
            for (i, (t, d)) in [
                ("Fonti", "Qualsiasi feed RSS o Atom: blog, notizie, bollettini di sicurezza, le release di un progetto GitHub."),
                ("Parole", "Nelle fonti con l'allerta, le notizie che contengono le tue parole finiscono in Da sistemare."),
                ("Progetti", "Indica un package-lock.json o pnpm-lock.yaml: Radar cerca le falle note nelle dipendenze."),
            ]
            .iter()
            .enumerate()
            {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(format!("{}", i + 1)).font(fm(14.0)).color(MUTED));
                    ui.label(RichText::new(*t).font(fs(14.5)).color(FG));
                    ui.label(RichText::new(*d).font(f(14.5)).color(MUTED));
                });
            }
            ui.add_space(20.0);
            if ui.add(bottone_primario("Aggiungi una fonte")).clicked() {
                azioni.push(Azione::Vai(Vista::Impostazioni));
            }
        });
        azioni
    }

    fn impostazioni(&mut self, ui: &mut egui::Ui) {
        self.titolo_pagina(ui, "Fonti e impostazioni", "Cosa legge Radar. Tutto resta su questo computer.", false, &[]);
        let Ok(mut cfg) = self.cfg.clone() else {
            ui.label(RichText::new(format!("Il file {} non è valido: correggilo a mano e riapri Radar.", self.dir.join("fonti.toml").display())).color(DANGER));
            return;
        };
        if let Some((ok, t)) = &self.msg {
            ui.colored_label(if *ok { SUCCESS } else { ATTENTION }, t);
            ui.add_space(12.0);
        }
        let mut cambiato = false;
        let mut leggi_subito = false;

        let mut togli = None;
        gruppo(ui, "Fonti", cfg.fonte.len(), None, |ui| {
            if cfg.fonte.is_empty() {
                riga_altro_testo(ui, "Nessuna fonte. Aggiungi la prima qui sotto.");
            }
            for (i, fo) in cfg.fonte.iter().enumerate() {
                let s = self.st.fonti.get(&fo.nome);
                let (colore, stato) = match s {
                    Some(s) if s.errore.is_some() => (DANGER, "non risponde".to_string()),
                    Some(Salute { ok: Some(t), voci, .. }) => (SUCCESS, format!("{voci} post · {}", ora(*t))),
                    _ => (SPENTO, "non ancora letta".to_string()),
                };
                let mut parole = vec![];
                if fo.allerta {
                    parole.push("allerta".to_string());
                }
                let meta = format!("{}  ·  {}", fo.sezione, fo.url);
                let (r_riga, destra) = riga(ui, &meta, &parole, &fo.nome, false, colore, false, false, &stato, "Rimuovi");
                if r_riga.clicked() && destra {
                    togli = Some(i);
                }
            }
        });
        if let Some(i) = togli {
            let fo = cfg.fonte.remove(i);
            self.msg = Some((true, format!("Tolta la fonte \"{}\".", fo.nome)));
            cambiato = true;
        }
        let errori: Vec<(String, String)> = cfg.fonte.iter().filter_map(|fo| self.st.fonti.get(&fo.nome).and_then(|s| s.errore.clone()).map(|e| (fo.nome.clone(), e))).collect();
        for (n, e) in errori {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{n}: {e}")).font(f(13.0)).color(DANGER));
        }

        ui.add_space(16.0);
        let sezioni = self.sezioni();
        egui::Frame::default().fill(SUBTLE).stroke(Stroke::new(1.0, BORDO)).corner_radius(6).inner_margin(egui::Margin::symmetric(20, 18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Aggiungi una fonte").font(fs(15.0)).color(FG));
            ui.add_space(8.0);
            egui::Grid::new("nuova-fonte").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(RichText::new("Nome").color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.f_nome).hint_text("Il blog di Mario").desired_width(460.0).margin(egui::Margin::symmetric(10, 6)));
                ui.end_row();
                ui.label(RichText::new("Indirizzo del feed").color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.f_url).hint_text("https://esempio.it/feed.xml").desired_width(460.0).margin(egui::Margin::symmetric(10, 6)));
                ui.end_row();
                ui.label(RichText::new("Sezione").color(MUTED));
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.f_sezione).hint_text("Sicurezza").desired_width(460.0).margin(egui::Margin::symmetric(10, 6)));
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
                ui.checkbox(&mut self.f_allerta, "Allerta: le notizie con le mie parole vanno in Da sistemare, le altre in secondo piano");
                ui.end_row();
            });
            ui.add_space(10.0);
            if ui.add(bottone_primario("Aggiungi la fonte")).clicked() {
                let (nome, url, sezione) = (self.f_nome.trim().to_string(), self.f_url.trim().to_string(), self.f_sezione.trim().to_string());
                self.msg = Some(if nome.is_empty() || url.is_empty() || sezione.is_empty() {
                    (false, "Servono nome, indirizzo e sezione.".into())
                } else if !(url.starts_with("https://") || url.starts_with("http://")) {
                    (false, "L'indirizzo deve iniziare con https://".into())
                } else if cfg.fonte.iter().any(|x| x.nome == nome) {
                    (false, format!("C'è già una fonte chiamata \"{nome}\"."))
                } else {
                    cfg.fonte.push(Fonte::nuova(&nome, &url, &sezione, self.f_allerta));
                    (self.f_nome.clear(), self.f_url.clear());
                    cambiato = true;
                    leggi_subito = true;
                    (true, format!("Aggiunta \"{nome}\". La leggo adesso: se non è un feed la vedrai in rosso nell'elenco."))
                });
            }
        });

        ui.add_space(32.0);
        ui.label(RichText::new("Parole da seguire").font(fs(16.0)).color(FG));
        ui.label(RichText::new("Nelle fonti con l'allerta, una notizia che contiene una di queste parole va in Da sistemare. Parole intere, maiuscole o minuscole, separate da virgole.").color(MUTED));
        ui.add_space(6.0);
        ui.add(egui::TextEdit::multiline(&mut self.parole_txt).font(fm(13.5)).hint_text("nginx, openssl, postgresql").desired_rows(3).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 8)));
        ui.add_space(4.0);
        if ui.button("Salva le parole").clicked() {
            let mut p: Vec<String> = vec![];
            for w in self.parole_txt.split([',', '\n']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()) {
                if !p.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
                    p.push(w);
                }
            }
            self.parole_txt = p.join(", ");
            self.msg = Some((true, format!("{} parole salvate. Valgono per le notizie che arrivano da adesso.", p.len())));
            cfg.parole = p;
            cambiato = true;
        }

        ui.add_space(32.0);
        let mut togli = None;
        gruppo(ui, "Progetti da controllare", cfg.dipendenze.len(), None, |ui| {
            if cfg.dipendenze.is_empty() {
                riga_altro_testo(ui, "Nessun progetto. Radar confronta un package-lock.json o pnpm-lock.yaml con il database OSV.");
            }
            for (i, d) in cfg.dipendenze.iter().enumerate() {
                let meta = if d.ramo.is_empty() { d.lockfile.clone() } else { format!("{}  ·  dal ramo {}", d.lockfile, d.ramo) };
                let (r_riga, destra) = riga(ui, &meta, &[], &d.nome, false, SPENTO, false, false, "", "Rimuovi");
                if r_riga.clicked() && destra {
                    togli = Some(i);
                }
            }
        });
        if let Some(i) = togli {
            cfg.dipendenze.remove(i);
            cambiato = true;
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.d_nome).hint_text("Nome").desired_width(170.0).margin(egui::Margin::symmetric(10, 6)));
            ui.add(egui::TextEdit::singleline(&mut self.d_file).hint_text("C:\\progetti\\sito\\package-lock.json").desired_width(400.0).margin(egui::Margin::symmetric(10, 6)));
            if ui.button("Aggiungi il progetto").clicked() {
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

        ui.add_space(32.0);
        ui.label(RichText::new("Avvisi su Discord").font(fs(16.0)).color(FG));
        ui.label(RichText::new("Per ricevere le cose urgenti anche a finestra chiusa, crea un webhook in un canale Discord e mettilo nella variabile d'ambiente RADAR_WEBHOOK.").color(MUTED));
        ui.add_space(24.0);
        ui.label(RichText::new("Dove stanno i dati").font(fs(16.0)).color(FG));
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.dir.display().to_string()).font(fm(13.0)).color(MUTED));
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

// ---------- componenti ----------

fn f(s: f32) -> FontId {
    FontId::proportional(s)
}
fn fs(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("semi".into()))
}
fn fm(s: f32) -> FontId {
    FontId::monospace(s)
}
fn tf(font: FontId, c: Color32) -> TextFormat {
    TextFormat { font_id: font, color: c, ..Default::default() }
}

/// Testo su una riga sola, con i puntini se non ci sta.
fn una_riga(ui: &egui::Ui, mut job: LayoutJob, largo: f32) -> Arc<egui::Galley> {
    job.wrap = TextWrapping { max_width: largo.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts(|fo| fo.layout_job(job))
}

/// Icona di stato disegnata, come quelle di GitHub: anello con il punto = da sistemare, anello vuoto = normale.
fn icona(p: &egui::Painter, c: Pos2, colore: Color32, punto: bool) {
    p.circle_stroke(c, 6.5, Stroke::new(1.6, colore));
    if punto {
        p.circle_filled(c, 2.2, colore);
    }
}

/// Voce del menu a sinistra: barra blu sulla voce attiva, contatore a destra.
fn voce_menu(ui: &mut egui::Ui, attiva: bool, testo: &str, n: usize, rosso: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter();
    if attiva {
        p.rect_filled(rect, 6, OVERLAY);
        p.rect_filled(Rect::from_center_size(pos2(rect.left() - 8.0, rect.center().y), vec2(4.0, 22.0)), 2, ACCENT);
    } else if r.hovered() {
        p.rect_filled(rect, 6, SUBTLE);
    }
    let largo = rect.width() - 64.0;
    let g = una_riga(ui, LayoutJob::single_section(testo.to_string(), tf(if attiva { fs(14.5) } else { f(14.5) }, FG)), largo);
    p.galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, FG);
    if n > 0 {
        let (fondo, colore) = if rosso { (DANGER.gamma_multiply(0.18), DANGER) } else { (Color32::from_rgb(0x2f, 0x37, 0x42), FG) };
        let t = ui.fonts(|fo| fo.layout_no_wrap(conta_breve(n), fs(12.0), colore));
        let pill = Rect::from_min_size(pos2(rect.right() - 10.0 - t.size().x - 14.0, rect.center().y - 10.0), vec2(t.size().x + 14.0, 20.0));
        p.rect_filled(pill, 10, fondo);
        p.galley(pos2(pill.left() + 7.0, pill.center().y - t.size().y / 2.0), t, colore);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn conta_breve(n: usize) -> String {
    if n >= 1000 { format!("{},{}k", n / 1000, (n % 1000) / 100) } else { n.to_string() }
}

/// Interruttore a due posizioni, come i filtri di GitHub. `true` = prima voce.
fn segmento(ui: &mut egui::Ui, valore: &mut bool, voci: [&str; 2]) {
    egui::Frame::default().stroke(Stroke::new(1.0, BORDO)).corner_radius(6).fill(CANVAS).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            for (i, t) in voci.iter().enumerate() {
                let sel = *valore == (i == 0);
                let g = ui.fonts(|fo| fo.layout_no_wrap(t.to_string(), if sel { fs(13.5) } else { f(13.5) }, if sel { FG } else { MUTED }));
                let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 30.0), Sense::click());
                if sel {
                    ui.painter().rect_filled(rect.shrink(2.0), 5, OVERLAY);
                } else if r.hovered() {
                    ui.painter().rect_filled(rect.shrink(2.0), 5, SUBTLE);
                }
                ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, FG);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *valore = i == 0;
                }
            }
        });
    });
}

/// Riquadro con intestazione, come i gruppi delle notifiche di GitHub. Torna true se si clicca l'azione a destra.
fn gruppo(ui: &mut egui::Ui, titolo: &str, n: usize, azione: Option<&str>, contenuto: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut cliccato = false;
    egui::Frame::default().stroke(Stroke::new(1.0, BORDO)).corner_radius(6).fill(CANVAS).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, SUBTLE);
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BORDO));
        let mut job = LayoutJob::default();
        job.append(titolo, 0.0, tf(fs(14.5), FG));
        job.append(&format!("  {}", conta_breve(n)), 0.0, tf(f(13.5), MUTED));
        let g = una_riga(ui, job, rect.width() - 260.0);
        p.galley(pos2(rect.left() + 16.0, rect.center().y - g.size().y / 2.0), g, FG);
        if let Some(a) = azione {
            let g = ui.fonts(|fo| fo.layout_no_wrap(a.to_string(), f(13.5), ACCENT));
            let zona = Rect::from_min_max(pos2(rect.right() - g.size().x - 32.0, rect.top()), rect.max);
            let r = ui.interact(zona, ui.id().with(("azione", titolo)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let pos = pos2(zona.left() + 16.0, rect.center().y - g.size().y / 2.0);
            if r.hovered() {
                p.hline(pos.x..=pos.x + g.size().x, pos.y + g.size().y, Stroke::new(1.0, ACCENT));
            }
            p.galley(pos, g, ACCENT);
            cliccato = r.clicked();
        }
        contenuto(ui);
    });
    cliccato
}

/// Riga da 56 px: pallino blu se nuova, icona, fonte e parole sopra, titolo sotto, testo a destra.
/// Al passaggio del mouse a destra compare `azione_hover`. Torna la risposta e se il puntatore è sulla zona di destra.
#[allow(clippy::too_many_arguments)]
fn riga(ui: &mut egui::Ui, meta: &str, parole: &[String], titolo: &str, letta: bool, colore: Color32, punto: bool, nuova: bool, destra: &str, azione_hover: &str) -> (egui::Response, bool) {
    let largo = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(vec2(largo, ALTEZZA), Sense::click());
    let p = ui.painter_at(rect);
    let hover = r.hovered();
    if hover {
        p.rect_filled(rect, 0, SUBTLE);
    }
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    let cy = rect.center().y;
    if nuova {
        p.circle_filled(pos2(rect.left() + 14.0, cy), 3.5, ACCENT);
    }
    icona(&p, pos2(rect.left() + 34.0, cy), colore, punto);
    let x = rect.left() + 54.0;
    let zona_destra = 170.0;
    let largo_testo = rect.right() - zona_destra - x;

    let mut job = LayoutJob::default();
    job.append(meta, 0.0, tf(f(12.5), MUTED));
    for w in parole {
        job.append("   ", 0.0, tf(f(12.5), MUTED));
        job.append(w, 0.0, tf(fm(12.0), ACCENT));
    }
    let g = una_riga(ui, job, largo_testo);
    p.galley(pos2(x, rect.top() + 9.0), g, MUTED);
    let g = una_riga(ui, LayoutJob::single_section(titolo.to_string(), tf(if letta { f(15.0) } else { fs(15.0) }, if letta { MUTED } else { FG })), largo_testo);
    p.galley(pos2(x, rect.top() + 28.0), g, FG);

    let (t, c) = if hover && !azione_hover.is_empty() { (azione_hover, ACCENT) } else { (destra, MUTED) };
    p.text(pos2(rect.right() - 16.0, cy), Align2::RIGHT_CENTER, t, f(13.0), c);
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let sulla_destra = r.interact_pointer_pos().is_some_and(|q| q.x > rect.right() - zona_destra);
    (r, sulla_destra)
}

/// Una notizia: fonte e quando in alto, titolo, riassunto di due righe. Si legge senza aprirla.
/// Clic sulla riga: apre l'articolo e la segna letta. Clic su "Segna come letta" a destra: solo quello. Tasto destro: menu.
fn riga_post(ui: &mut egui::Ui, chiave: &str, v: &Voce, mostra_sezione: bool) -> Option<Azione> {
    let largo = ui.available_width();
    let x0 = 54.0;
    let testo_largo = largo - x0 - 32.0;
    let colore = match (v.prio, v.letto) {
        (0, _) => DANGER,
        (1, _) => ATTENTION,
        (_, false) => MUTED,
        _ => SPENTO,
    };

    let mut meta = LayoutJob::default();
    meta.append(&v.fonte, 0.0, tf(fs(12.5), if v.letto { SPENTO } else { MUTED }));
    if mostra_sezione {
        meta.append(&format!("  ·  {}", v.area), 0.0, tf(f(12.5), SPENTO));
    }
    for w in &v.tocca {
        meta.append("   ", 0.0, tf(f(12.5), MUTED));
        meta.append(w, 0.0, tf(fm(12.0), ACCENT));
    }
    let meta = una_riga(ui, meta, testo_largo - 150.0);
    let titolo = una_riga(ui, LayoutJob::single_section(v.titolo.clone(), tf(if v.letto { f(15.5) } else { fs(15.5) }, if v.letto { MUTED } else { FG })), testo_largo);
    let riassunto = estratto(v).map(|e| {
        let mut job = LayoutJob::single_section(e, tf(f(14.0), if v.letto { SPENTO } else { MUTED }));
        job.wrap = TextWrapping { max_width: testo_largo, max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
        ui.fonts(|fo| fo.layout_job(job))
    });

    let (y_meta, y_titolo) = (14.0, 34.0);
    let y_riassunto = y_titolo + titolo.size().y + 4.0;
    let alto = riassunto.as_ref().map_or(y_titolo + titolo.size().y, |g| y_riassunto + g.size().y) + 14.0;
    let (rect, r) = ui.allocate_exact_size(vec2(largo, alto), Sense::click());
    let p = ui.painter_at(rect);
    let hover = r.hovered();
    if hover {
        p.rect_filled(rect, 0, SUBTLE);
    }
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    let cy = rect.top() + y_titolo + titolo.size().y / 2.0;
    if !v.letto {
        p.circle_filled(pos2(rect.left() + 14.0, cy), 3.5, ACCENT);
    }
    icona(&p, pos2(rect.left() + 34.0, cy), colore, v.prio <= 1);
    p.galley(pos2(rect.left() + x0, rect.top() + y_meta), meta, MUTED);
    p.galley(pos2(rect.left() + x0, rect.top() + y_titolo), titolo, FG);
    if let Some(g) = riassunto {
        p.galley(pos2(rect.left() + x0, rect.top() + y_riassunto), g, MUTED);
    }

    // a destra, sulla riga della fonte: quando; al passaggio del mouse l'azione
    let azione_testo = if v.letto { "Segna da leggere" } else { "Segna come letta" };
    let angolo = pos2(rect.right() - 16.0, rect.top() + y_meta + 8.0);
    let g = ui.fonts(|fo| fo.layout_no_wrap(if hover { azione_testo.into() } else { quando(v) }, f(13.0), if hover { ACCENT } else { MUTED }));
    let zona_azione = Rect::from_min_max(pos2(angolo.x - g.size().x - 8.0, rect.top()), pos2(rect.right(), angolo.y + g.size().y / 2.0 + 6.0));
    p.galley(pos2(angolo.x - g.size().x, angolo.y - g.size().y / 2.0), g, MUTED);

    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text_at_pointer(&v.link);
    let su_azione = r.interact_pointer_pos().is_some_and(|q| zona_azione.contains(q));
    let mut azione = match (r.clicked(), su_azione) {
        (true, true) => Some(Azione::Letto(chiave.to_string(), !v.letto)),
        (true, false) => Some(Azione::Apri(chiave.to_string())),
        _ => None,
    };
    r.context_menu(|ui| {
        if ui.button(if v.letto { "Segna da leggere" } else { "Segna come letta" }).clicked() {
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

/// Riga che apre o chiude qualcosa sul posto ("Altre 20 da Cloudflare changelog").
fn riga_altro(ui: &mut egui::Ui, testo: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 0, SUBTLE);
    }
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    ui.painter().text(pos2(rect.left() + 54.0, rect.center().y), Align2::LEFT_CENTER, testo, f(13.5), ACCENT);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Le righe di un gruppo, con al massimo PER_FONTE notizie per fonte: le altre stanno dietro una riga
/// "Altre N da …" che le apre sul posto. Così una fonte molto attiva non copre tutte le altre.
/// Torna le azioni e, se cliccata, la chiave del gruppo+fonte da aprire o chiudere.
fn righe(ui: &mut egui::Ui, voci: &BTreeMap<String, Voce>, ks: &[&String], gruppo_id: &str, aperti: &HashSet<String>, mostra_sezione: bool) -> (Vec<Azione>, Option<String>) {
    let mut azioni = vec![];
    let mut viste: HashMap<&str, usize> = HashMap::new();
    let mut nascoste: Vec<(&str, usize)> = vec![];
    for k in ks {
        let v = &voci[*k];
        let n = viste.entry(v.fonte.as_str()).or_insert(0);
        *n += 1;
        if *n > PER_FONTE && !aperti.contains(&format!("{gruppo_id}|{}", v.fonte)) {
            match nascoste.iter_mut().find(|(fo, _)| *fo == v.fonte) {
                Some((_, c)) => *c += 1,
                None => nascoste.push((&v.fonte, 1)),
            }
            continue;
        }
        if let Some(a) = riga_post(ui, k, v, mostra_sezione) {
            azioni.push(a);
        }
    }
    let mut apri = None;
    for (fonte, n) in &nascoste {
        let testo = if *n == 1 { format!("Un'altra da {fonte}") } else { format!("Altre {n} da {fonte}") };
        if riga_altro(ui, &testo) {
            apri = Some(format!("{gruppo_id}|{fonte}"));
        }
    }
    for fonte in viste.keys().filter(|fo| aperti.contains(&format!("{gruppo_id}|{fo}"))) {
        if riga_altro(ui, &format!("Mostra meno da {fonte}")) {
            apri = Some(format!("{gruppo_id}|{fonte}"));
        }
    }
    (azioni, apri)
}

fn riga_altro_testo(ui: &mut egui::Ui, testo: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    ui.painter().text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, testo, f(14.0), MUTED);
}

fn vuoto(ui: &mut egui::Ui, titolo: &str, testo: &str) {
    egui::Frame::default().stroke(Stroke::new(1.0, BORDO)).corner_radius(6).inner_margin(egui::Margin::symmetric(32, 40)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(titolo).font(fs(18.0)).color(FG));
            ui.add_space(4.0);
            ui.label(RichText::new(testo).font(f(14.5)).color(MUTED));
        });
    });
}

fn bottone_primario(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t.to_string()).font(fs(14.0)).color(Color32::WHITE)).fill(VERDE_BOTTONE).stroke(Stroke::new(1.0, Color32::from_rgb(0x2e, 0xa0, 0x43)))
}

fn pacchetti(falle: &[Falla]) -> Vec<Pacchetto<'_>> {
    let mut m: BTreeMap<(String, String, String), Pacchetto> = BTreeMap::new();
    for fa in falle {
        let p = m.entry((fa.repo.clone(), fa.pacchetto.clone(), fa.versione.clone())).or_insert_with(|| Pacchetto {
            repo: fa.repo.clone(),
            nome: fa.pacchetto.clone(),
            versione: fa.versione.clone(),
            fix: None,
            gravi: 0,
            falle: vec![],
        });
        if grave(&fa.gravita) {
            p.gravi += 1;
        }
        if let Some(x) = &fa.fix {
            if p.fix.as_ref().is_none_or(|y| versione(x) > versione(y)) {
                p.fix = Some(x.clone()); // serve la più alta tra le correzioni
            }
        }
        p.falle.push(fa);
    }
    let mut v: Vec<Pacchetto> = m.into_values().collect();
    v.sort_by(|a, b| a.repo.cmp(&b.repo).then(b.gravi.cmp(&a.gravi)));
    v
}

fn gravita(g: &str) -> &'static str {
    match g {
        "CRITICAL" => "critica",
        "HIGH" => "alta",
        "MODERATE" | "MEDIUM" => "media",
        "LOW" => "bassa",
        _ => "non indicata",
    }
}

fn caratteri(ctx: &egui::Context) {
    // Segoe UI e Cascadia Mono di Windows, letti al volo: sono quelli che usa GitHub su Windows. Se mancano, egui usa i suoi.
    fn carica(fd: &mut egui::FontDefinitions, nome: &str, file: &str) -> bool {
        fs::read(format!("C:/Windows/Fonts/{file}")).map(|b| fd.font_data.insert(nome.into(), Arc::new(egui::FontData::from_owned(b)))).is_ok()
    }
    let mut fd = egui::FontDefinitions::default();
    let base = fd.families[&FontFamily::Proportional].clone();
    let ui = carica(&mut fd, "ui", "segoeui.ttf");
    let semi = carica(&mut fd, "ui-semi", "seguisb.ttf");
    let mono = carica(&mut fd, "mono", "CascadiaMono.ttf");
    let catena = |prima: &[(&str, bool)]| -> Vec<String> { prima.iter().filter(|(_, ok)| *ok).map(|(n, _)| n.to_string()).chain(base.iter().cloned()).collect() };
    fd.families.insert(FontFamily::Proportional, catena(&[("ui", ui)]));
    fd.families.insert(FontFamily::Name("semi".into()), catena(&[("ui-semi", semi), ("ui", ui)]));
    if mono {
        fd.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into());
    }
    ctx.set_fonts(fd);
}

/// Riassunto per il suggerimento al passaggio del mouse. Niente se è solo un link o ripete il titolo.
fn estratto(v: &Voce) -> Option<String> {
    let t = v.testo.trim();
    if t.is_empty() || t.starts_with("http") || t == v.titolo {
        return None;
    }
    if t.chars().count() <= 320 {
        return Some(t.to_string());
    }
    let corto: String = t.chars().take(320).collect();
    Some(format!("{}…", corto.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&corto)))
}

/// "oggi", "ieri", "3 giorni fa", poi la data corta.
fn quando(v: &Voce) -> String {
    let Ok(d) = NaiveDate::parse_from_str(&v.giorno(), "%Y-%m-%d") else { return String::new() };
    match (Local::now().date_naive() - d).num_days() {
        ..=0 => "oggi".into(),
        1 => "ieri".into(),
        n @ 2..=6 => format!("{n} giorni fa"),
        _ => format!("{} {}", d.day(), MESI[d.month0() as usize]),
    }
}

/// "Oggi, sabato 28 novembre" / "mercoledì 26 novembre"
fn giorno_lungo(g: &str) -> String {
    let Ok(d) = NaiveDate::parse_from_str(g, "%Y-%m-%d") else { return "Senza data".into() };
    let data = format!("{} {} {}", GIORNI[d.weekday().num_days_from_monday() as usize], d.day(), MESI_LUNGHI[d.month0() as usize]);
    match (Local::now().date_naive() - d).num_days() {
        0 => format!("Oggi, {data}"),
        1 => format!("Ieri, {data}"),
        _ => {
            let mut c = data.chars();
            c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

fn ora(t: i64) -> String {
    DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default()
}

#[cfg(test)]
mod test {
    use super::*;

    fn voce(testo: &str) -> Voce {
        Voce { fonte: "f".into(), area: "AI".into(), titolo: "t".into(), link: String::new(), data: None, visto: 0, prio: 2, tocca: vec![], testo: testo.into(), letto: false, rumore: false }
    }

    #[test]
    fn estratto_taglia_su_parola() {
        let e = estratto(&voce(&"parola ".repeat(80))).unwrap();
        assert!(e.ends_with("parola…") && e.chars().count() <= 321, "{e}");
        assert!(estratto(&voce("https://tracker")).is_none());
    }

    #[test]
    fn pacchetti_uniti_con_correzione_piu_alta() {
        let fa = |fix: &str, g: &str| Falla { repo: "sito".into(), cartella: String::new(), pacchetto: "postcss".into(), versione: "8.4.31".into(), id: fix.into(), alias: vec![], gravita: g.into(), fix: Some(fix.into()), titolo: String::new() };
        let falle = [fa("8.5.12", "HIGH"), fa("8.5.23", "MODERATE"), fa("8.5.18", "HIGH")];
        let p = pacchetti(&falle);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].fix.as_deref(), p[0].gravi, p[0].falle.len()), (Some("8.5.23"), 2, 3));
    }

    #[test]
    fn contatori_brevi() {
        assert_eq!((conta_breve(14), conta_breve(1619)), ("14".to_string(), "1,6k".to_string()));
    }
}
