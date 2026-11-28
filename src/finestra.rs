//! La finestra di Radar (egui). Il lavoro vero sta in motore.rs, gli avvisi in avvisi.rs.

use crate::{aggiorna, avvisi, github, lingua, moduli};


use crate::motore::*;
use chrono::{DateTime, Datelike, Local, NaiveDate};
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, ViewportCommand, pos2, vec2};
use egui_phosphor::regular as ic;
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

const ALTEZZA: f32 = 56.0; // riga di una notizia
const PER_FONTE: usize = 3; // notizie per fonte in un gruppo prima di "Altre N da …"
const MAX_POST: usize = 300;


/// Nomi di mesi e giorni nella lingua scelta, da una riga di parole separate da spazi.
fn mesi() -> Vec<&'static str> {
    tr!("gen feb mar apr mag giu lug ago set ott nov dic").split(' ').collect()
}
fn mesi_lunghi() -> Vec<&'static str> {
    tr!("gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre").split(' ').collect()
}
fn giorni() -> Vec<&'static str> {
    tr!("lunedì martedì mercoledì giovedì venerdì sabato domenica").split(' ').collect()
}

pub fn apri(dir: PathBuf) -> eframe::Result<()> {
    let opzioni = eframe::NativeOptions {
        // Niente cornice di Windows: barra, trascinamento e bordi li disegna Radar (barra() e bordi()).
        viewport: egui::ViewportBuilder::default().with_title("Radar").with_inner_size([1440.0, 960.0])
.with_min_inner_size([900.0, 560.0]).with_decorations(false).with_resizable(true),
        ..Default::default()
    };
    eframe::run_native("Radar", opzioni, Box::new(|cc| Ok(Box::new(App::new(cc, dir)))))
}

/// Intervalli proposti in Impostazioni, in minuti.
fn intervalli() -> [(u32, &'static str); 4] {
    [(15, tr!("15 minuti")), (30, tr!("30 minuti")), (60, tr!("1 ora")), (180, tr!("3 ore"))]
}
/// Nello stesso ordine di Config::soglia: 0, 1, 2.
fn soglie() -> [(&'static str, &'static str); 3] {
    [("urgente", tr!("Solo urgenti")), ("importante", tr!("Urgenti e importanti")), ("tutto", tr!("Tutto"))]
}

/// "ogni ora", "ogni 30 minuti", "ogni 3 ore"
fn ogni_testo(secondi: i64) -> String {
    match secondi / 60 {
        60 => tr!("ogni ora").into(),
        m if m % 60 == 0 => tr!("ogni {n} ore", n = m / 60),
        m => tr!("ogni {m} minuti", m = m),
    }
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
    /// Testo da copiare e messaggio da mostrare.
    Copia(String, String),
    /// Solo il messaggio in basso.
    Fatto(String),
    /// "Meno notizie così": togli una parola, tieni da una fonte solo le notizie con le tue parole, metti in pausa una fonte.
    TogliParola(String),
    SoloParole(String),
    Pausa(String),
}

/// Durate del movimento, in secondi: passaggio del mouse, cambi di stato, cambio pagina.
const HOVER: f32 = 0.12;
const CAMBIO: f32 = 0.22;
const PAGINA: f64 = 0.18;
const TOAST: f64 = 2.4;
/// Ingrandimento dell'interfaccia: quello di partenza e le scelte in Impostazioni.
const ZOOM: f32 = 1.15;
const ZOOM_SCELTE: [f32; 4] = [1.0, 1.15, 1.3, 1.5];
/// Repository per pagina nell'elenco di GitHub.
const REPO_PAGINA: usize = 12;
const MENU: f32 = 232.0;
const BARRA: f32 = 44.0;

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
    riprova_dopo: i64,
    aperti: HashSet<String>, // gruppo|fonte aperti con "Altre N da …"
    f_nome: String,
    f_url: String,
    f_sezione: String,
    f_allerta: bool,
    parole_txt: String,
    d_file: String,
    w_url: String,
    importa_txt: String,
    gh_token_txt: String,
    gh_filtro: String,
    gh_utente: Option<String>,
    gh_repo: Vec<github::Repo>,
    /// Filtro dell'elenco: 0 tutti, 1 seguiti, 2 privati, 3 pubblici.
    gh_vista: u8,
    /// Quante righe dell'elenco mostrare prima di "Mostra altri".
    gh_mostra: usize,
    /// Il repository di cui si sta cercando il lockfile, per la rotellina sulla sua riga.
    gh_in_prova: Option<String>,
    /// Le mod nella cartella mod/ e gli errori di lettura, lette entrando in Impostazioni.
    mod_trovate: Option<(Vec<moduli::Mod>, Vec<String>)>,
    gh_lavoro: Option<mpsc::Receiver<EsitoGithub>>,
    prova: Option<mpsc::Receiver<Result<(), String>>>,
    /// Versione nuova trovata su GitHub, e i lavori in corso per cercarla e installarla.
    nuova: Option<aggiorna::Nuova>,
    cerca_versione: Option<mpsc::Receiver<Result<Option<aggiorna::Nuova>, String>>>,
    installa: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    prossima_versione: i64,
    /// Notizia scelta con la tastiera, e la sua posizione per ripartire se sparisce dall'elenco.
    sel: Option<String>,
    sel_pos: usize,
    scorri: bool,
    /// Le notizie nell'ordine in cui le ha disegnate l'ultimo fotogramma: serve a J e K.
    ordine: Vec<String>,
    /// Messaggio in basso: testo, quando, se è andato bene.
    toast: Option<(String, f64, bool)>,
    aiuto: bool,
    pagina: String,
    cambio: f64,
}

impl App {
    fn new(cc: &eframe::CreationContext, dir: PathBuf) -> Self {
        caratteri(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx); // per i loghi SVG dei linguaggi

        let mut v = egui::Visuals::dark();
        v.panel_fill = INSET; // barra e menu fanno una L scura attorno al contenuto, che sta un gradino più in luce
        v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) };
        v.window_shadow = v.popup_shadow;
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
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
            s.animation_time = HOVER;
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
        let w_url = cfg.as_ref().map(|c| c.webhook.clone()).unwrap_or_default();
        let mut st = carica(&dir);
        if let Ok(c) = &cfg {
            riclassifica(c, &mut st);
        }
        cc.egui_ctx.set_zoom_factor(cfg.as_ref().map(|c| c.zoom()).unwrap_or(ZOOM));
        let token = github::token(&dir);
        let mut app = Self {
            cfg,
            st,
            dir,
            vista: Vista::DaLeggere,
            cerca: String::new(),
            solo_non_letti: false,
            mostra_rumore: false,
            in_corso: None,
            errore: None,
            riprova_dopo: 0,
            aperti: HashSet::new(),
            f_nome: String::new(),
            f_url: String::new(),
            f_sezione: String::new(),
            f_allerta: false,
            parole_txt,
            d_file: String::new(),
            w_url,
            importa_txt: String::new(),
            gh_token_txt: String::new(),
            gh_filtro: String::new(),
            gh_utente: None,
            gh_repo: vec![],
            gh_vista: 0,
            gh_mostra: REPO_PAGINA,
            gh_in_prova: None,
            mod_trovate: None,
            gh_lavoro: None,
            prova: None,
            nuova: None,
            cerca_versione: None,
            installa: None,
            prossima_versione: 0,
            sel: None,
            sel_pos: 0,
            scorri: false,
            ordine: vec![],
            toast: None,
            aiuto: false,
            pagina: String::new(),
            cambio: 0.0,
        };
        // Con un token salvato si chiede subito a GitHub chi sei, per mostrare "Collegato come …".
        if let Some(t) = token {
            app.lavora_github(&cc.egui_ctx, move || match github::utente(&t) {
                Ok(u) => EsitoGithub::Utente(u),
                Err(e) => EsitoGithub::Errore(tr!("GitHub: {e}", e = e)),
            });
        }
        app
    }

    /// Un lavoro con GitHub in un thread, perché la rete non blocchi la finestra.
    fn lavora_github(&mut self, ctx: &egui::Context, f: impl FnOnce() -> EsitoGithub + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            c.request_repaint();
        });
        self.gh_lavoro = Some(rx);
    }

    fn esiti_github(&mut self, ctx: &egui::Context) {
        let Some(Ok(e)) = self.gh_lavoro.as_ref().map(|rx| rx.try_recv()) else { return };
        self.gh_lavoro = None;
        self.gh_in_prova = None;
        match e {
            EsitoGithub::Collegato(token, utente) => match github::salva_token(&self.dir, &token) {
                Ok(()) => {
                    self.avvisa(ctx, tr!("Collegato a GitHub come {u}", u = utente));
                    self.gh_utente = Some(utente);
                }
                Err(e) => self.sbaglio(ctx, tr!("Non riesco a salvare: {e}", e = e)),
            },
            EsitoGithub::Utente(u) => self.gh_utente = Some(u),
            EsitoGithub::Repo(r) => self.gh_repo = r,
            EsitoGithub::Aggiunto(d) => {
                let nome = d.nome.clone();
                self.cambia_config(ctx, |c| {
                    c.dipendenze.push(d);
                    tr!("Aggiunto \"{nome}\": lo controllo adesso", nome = nome)
                });
                self.avvia(ctx);
            }
            EsitoGithub::Errore(e) => self.sbaglio(ctx, e),
        }
    }

    fn avvisa(&mut self, ctx: &egui::Context, testo: impl Into<String>) {
        self.toast = Some((testo.into(), ctx.input(|i| i.time), true));
    }

    fn sbaglio(&mut self, ctx: &egui::Context, testo: impl Into<String>) {
        self.toast = Some((testo.into(), ctx.input(|i| i.time), false));
    }

    fn vai(&mut self, v: Vista) {
        if v == Vista::Impostazioni {
            self.mod_trovate = None;
        }
        self.vista = v;
        self.cerca.clear();
        self.sel = None;
        self.sel_pos = 0;
    }

    fn ogni(&self) -> i64 {
        self.cfg.as_ref().map(|c| c.ogni()).unwrap_or(3600)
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
        let pausa = self.in_pausa();
        let mut k: Vec<(&String, &Voce)> = self
            .st
            .voci
            .iter()
            .filter(|(_, v)| !pausa.contains(&v.fonte))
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
        let pausa = self.in_pausa();
        self.st.voci.values().filter(|v| !pausa.contains(&v.fonte) && f(v)).count()
    }

    /// Le fonti messe in pausa: le loro notizie restano salvate ma non si vedono.
    fn in_pausa(&self) -> HashSet<String> {
        self.cfg.as_ref().map(|c| c.fonte.iter().filter(|f| !f.attiva).map(|f| f.nome.clone()).collect()).unwrap_or_default()
    }

    /// Cambia la configurazione da un'azione sulla notizia, la salva e ricalcola i livelli. `f` torna il messaggio.
    fn cambia_config(&mut self, ctx: &egui::Context, f: impl FnOnce(&mut Config) -> String) {
        let Ok(mut cfg) = self.cfg.clone() else { return };
        let msg = f(&mut cfg);
        match salva_config(&self.dir, &cfg) {
            Ok(()) => {
                riclassifica(&cfg, &mut self.st);
                self.parole_txt = cfg.parole.join(", ");
                self.cfg = Ok(cfg);
                self.salva();
                self.avvisa(ctx, msg);
            }
            Err(e) => self.sbaglio(ctx, tr!("Non riesco a salvare: {e}", e = e)),
        }
    }

    fn applica(&mut self, ctx: &egui::Context, azioni: Vec<Azione>) {
        let mut salvare = false;
        for a in azioni {
            match a {
                Azione::Apri(k) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        // il link viene dal feed: solo pagine web, mai file o programmi del computer
                        if v.link.starts_with("https://") || v.link.starts_with("http://") {
                            ctx.open_url(egui::OpenUrl::new_tab(&v.link));
                            v.letto = true;
                            salvare = true;
                        } else {
                            let l = v.link.clone();
                            self.sbaglio(ctx, tr!("Link non aperto, non è una pagina web: {l}", l = l));
                        }
                    }
                }
                Azione::Letto(k, b) => {
                    if let Some(v) = self.st.voci.get_mut(&k) {
                        v.letto = b;
                        salvare = true;
                    }
                }
                Azione::Vai(v) => self.vai(v),
                Azione::Copia(testo, msg) => {
                    ctx.copy_text(testo);
                    self.avvisa(ctx, msg);
                }
                Azione::Fatto(msg) => self.avvisa(ctx, msg),
                Azione::TogliParola(p) => self.cambia_config(ctx, |c| {
                    c.parole.retain(|x| !x.eq_ignore_ascii_case(&p));
                    tr!("Tolta la parola \"{p}\": le notizie che la contenevano scendono di livello", p = p)
                }),
                Azione::SoloParole(fonte) => self.cambia_config(ctx, |c| {
                    if let Some(f) = c.fonte.iter_mut().find(|f| f.nome == fonte) {
                        f.allerta = true;
                    }
                    tr!("Da {f} in prima pagina solo le notizie con le tue parole", f = fonte)
                }),
                Azione::Pausa(fonte) => self.cambia_config(ctx, |c| {
                    if let Some(f) = c.fonte.iter_mut().find(|f| f.nome == fonte) {
                        f.attiva = false;
                    }
                    tr!("{f} in pausa: la riprendi da Fonti e impostazioni", f = fonte)
                }),
            }
        }
        if salvare {
            self.salva();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let esito = match self.in_corso.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(r)) => Some(r),
            // il controllo è morto senza rispondere (un crash): si dice, e non si resta fermi su "Leggo le fonti"
            Some(Err(mpsc::TryRecvError::Disconnected)) => Some(Err(tr!("il controllo si è interrotto per un errore interno").into())),
            _ => None,
        };
        if let Some(r) = esito {
            self.in_corso = None;
            if r.is_err() {
                self.riprova_dopo = adesso() + 300; // niente tentativi a raffica: si riprova tra 5 minuti
            }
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
        if self.in_corso.is_none() && adesso() >= self.riprova_dopo && self.st.ultimo_giro.is_none_or(|t| adesso() - t > self.ogni()) {
            self.avvia(ctx);
        }
        if let Some(Ok(r)) = self.prova.as_ref().map(|rx| rx.try_recv()) {
            self.prova = None;
            match r {
                Ok(()) => self.avvisa(ctx, tr!("Mandati tre avvisi di prova: controlla che siano arrivati")),
                Err(e) => self.sbaglio(ctx, tr!("La prova non è partita. {e}", e = e)),
            }
        }
        ctx.request_repaint_after(Duration::from_secs(30));
        let mut azioni = self.tasti(ctx);
        self.file_trascinati(ctx);

        egui::TopBottomPanel::top("barra").exact_height(BARRA).show_separator_line(false).frame(egui::Frame::new().fill(INSET)).show(ctx, |ui| self.barra(ui));
        egui::SidePanel::left("menu").exact_width(MENU).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(INSET).inner_margin(Margin { left: 10, right: 10, top: 6, bottom: 10 })).show(ctx, |ui| {
            azioni.extend(self.menu(ui));
        });
        self.versioni(ctx);
        self.esiti_github(ctx);
        let ora_ui = ctx.input(|i| i.time);
        let id = if self.cerca.trim().is_empty() { format!("{:?}", self.vista) } else { "ricerca".into() };
        if id != self.pagina {
            self.pagina = id.clone();
            self.cambio = ora_ui;
        }
        // Cambio pagina: il contenuto sale di 6 px e si accende in 180 ms, curva che rallenta alla fine.
        let t = ease(((ora_ui - self.cambio) / PAGINA).clamp(0.0, 1.0) as f32);
        if t < 1.0 {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| {
            d.insert_temp(Id::new("ordine"), Vec::<String>::new());
            d.insert_temp(Id::new("sel"), self.sel.clone());
            d.insert_temp(Id::new("scorri"), self.scorri);
        });
        let contenuto = egui::Frame::new().fill(CANVAS).stroke(Stroke::new(1.0, FILO)).corner_radius(10).outer_margin(Margin { left: 0, top: 0, right: 8, bottom: 8 });
        egui::CentralPanel::default().frame(contenuto).show(ctx, |ui| {
            egui::ScrollArea::vertical().id_salt(&id).auto_shrink(false).show(ui, |ui| {
                ui.multiply_opacity(t);
                egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 26 + ((1.0 - t) * 6.0) as i8, bottom: 48 }).show(ui, |ui| {
                    let largo = if self.vista == Vista::Impostazioni && self.cerca.trim().is_empty() { 760.0 } else { 1080.0 };
                    ui.set_max_width(ui.available_width().min(largo)); // set_max_width da solo allarga oltre il pannello
                    let a = if !self.cerca.trim().is_empty() {
                        self.risultati(ui)
                    } else {
                        match self.vista.clone() {
                            Vista::DaLeggere => self.pagina_da_leggere(ui),
                            Vista::DaSistemare => self.pagina_da_sistemare(ui),
                            Vista::Tutte => self.pagina_elenco(ui, tr!("Tutte le notizie"), None),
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
        self.ordine = ctx.data(|d| d.get_temp(Id::new("ordine")).unwrap_or_default());
        self.scorri = false;
        self.applica(ctx, azioni);
        self.toast(ctx);
        self.scorciatoie(ctx);
        bordi(ctx);
    }
}

impl App {
    /// Barra del titolo: logo che fa da spia, ricerca allineata al contenuto, stato, aggiorna e i tre controlli della finestra.
    /// Il fondo si trascina per spostare la finestra; doppio clic la allarga o la rimpicciolisce.
    fn barra(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let pieno = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let fondo = ui.interact(rect, Id::new("barra"), Sense::click_and_drag());
        if fondo.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!pieno));
        } else if fondo.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let p = ui.painter().clone();
        let cy = rect.center().y;

        // Logo: un radar. Mentre legge le fonti la lancetta gira; da fermo l'arco esterno si riempie fino al prossimo controllo.
        let legge = self.in_corso.is_some();
        let centro = pos2(rect.left() + 26.0, cy);
        let fatto = self.st.ultimo_giro.map(|t| ((adesso() - t) as f32 / self.ogni() as f32).clamp(0.0, 1.0));
        logo(&p, centro, legge.then(|| ctx.input(|i| i.time) as f32 * 4.0), fatto);
        if legge {
            ctx.request_repaint();
        }
        let aiuto_logo = match (legge, self.st.ultimo_giro) {
            (true, _) => tr!("Sto leggendo le fonti").to_string(),
            (false, Some(t)) => tr!("Prossimo controllo alle {ora}", ora = ora(t + self.ogni())),
            _ => tr!("Primo controllo tra poco").into(),
        };
        ui.interact(Rect::from_center_size(centro, vec2(28.0, 28.0)), Id::new("logo"), Sense::hover()).on_hover_text(aiuto_logo);
        p.text(pos2(rect.left() + 46.0, cy), Align2::LEFT_CENTER, "Radar", fs(14.5), FG);

        // Destra: chiudi, allarga, riduci (come in Windows: 46 px l'uno, a filo del bordo).
        let mut x = rect.right();
        for (quale, aiuto) in [(2u8, tr!("Chiudi")), (1, if pieno { tr!("Ripristina") } else { tr!("Ingrandisci") }), (0, tr!("Riduci a icona"))] {
            let r = Rect::from_min_max(pos2(x - 46.0, rect.top()), pos2(x, rect.bottom()));
            if controllo(ui, r, quale, pieno, aiuto) {
                ctx.send_viewport_cmd(match quale {
                    0 => ViewportCommand::Minimized(true),
                    1 => ViewportCommand::Maximized(!pieno),
                    _ => ViewportCommand::Close,
                });
            }
            x -= 46.0;
        }
        x -= 10.0;

        // Aggiorna, poi lo stato in parole
        let r = Rect::from_center_size(pos2(x - 16.0, cy), vec2(30.0, 30.0));
        let aiuto = if legge { tr!("Sto leggendo le fonti").to_string() } else { tr!("Aggiorna adesso  (R)").to_string() };
        if bottone_icona(ui, Id::new("aggiorna"), r, ic::ARROWS_CLOCKWISE, if legge { SPENTO } else { MUTED }, &aiuto).clicked() && !legge {
            self.avvia(&ctx);
        }
        x -= 40.0;
        let (stato, colore) = match (legge, &self.errore, self.st.ultimo_giro) {
            (true, ..) => (tr!("Leggo le fonti…").to_string(), MUTED),
            (false, Some(_), _) => (tr!("{i}  Controllo non riuscito", i = ic::WARNING_CIRCLE), DANGER),
            (false, None, Some(t)) => (tr!("Aggiornato alle {ora}", ora = ora(t)), MUTED),
            _ => (String::new(), MUTED),
        };
        let g = ui.fonts(|fo| fo.layout_no_wrap(stato, f(12.5), colore));
        x -= g.size().x;
        let zona = Rect::from_min_size(pos2(x, cy - 10.0), vec2(g.size().x, 20.0));
        p.galley(pos2(x, cy - g.size().y / 2.0), g, colore);
        if let Some(e) = &self.errore {
            ui.interact(zona, Id::new("errore-giro"), Sense::hover()).on_hover_text(tr!("{e}\nRiprovo da solo tra qualche minuto, o premi Aggiorna.", e = e));
        }


        // Una versione nuova: un clic la installa e riavvia (o apre la pagina, se per questo sistema non c'è il file).
        if let Some(n) = &self.nuova {
            let t = if self.installa.is_some() { tr!("{i}  Scarico la {v}…", i = ic::DOWNLOAD_SIMPLE, v = n.numero) } else { tr!("{i}  Versione {v} disponibile", i = ic::ARROW_CIRCLE_UP, v = n.numero) };
            let g = ui.fonts(|fo| fo.layout_no_wrap(t, f(12.5), ACCENT));
            let r = Rect::from_min_size(pos2(x - 20.0 - g.size().x - 16.0, cy - 13.0), vec2(g.size().x + 16.0, 26.0));
            let aiuto = if n.file.is_some() { tr!("Scarica, installa e riavvia Radar") } else { tr!("Apri la pagina della versione") };
            let resp = ui.interact(r, Id::new("nuova"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(aiuto);
            let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), HOVER);
            p.rect_filled(r, 6, ACCENT.gamma_multiply(0.12 + 0.08 * h));
            p.galley(pos2(r.left() + 8.0, cy - g.size().y / 2.0), g, ACCENT);
            if resp.clicked() && self.installa.is_none() {
                if n.file.is_some() {
                    let (tx, rx) = mpsc::channel();
                    let (numero, pagina, file, c) = (n.numero.clone(), n.pagina.clone(), n.file.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(aggiorna::installa(&aggiorna::Nuova { numero, pagina, file }));
                        c.request_repaint();
                    });
                    self.installa = Some(rx);
                } else {
                    ctx.open_url(egui::OpenUrl::new_tab(&n.pagina));
                }
            }
            x = r.left();
        }

        let rotte = self.st.fonti.iter().filter(|(n, s)| s.errore.is_some() && self.cfg.as_ref().is_ok_and(|c| c.fonte.iter().any(|f| &f.nome == *n && f.attiva))).count();
        let ferme = self.st.fonti.iter().filter(|(n, s)| s.ferma().is_some() && self.cfg.as_ref().is_ok_and(|c| c.fonte.iter().any(|f| &f.nome == *n && f.attiva))).count();
        if rotte + ferme > 0 {
            let t = match (rotte, ferme) {
                (1, _) => tr!("{i}  1 fonte non risponde", i = ic::WARNING),
                (r, _) if r > 1 => tr!("{i}  {n} fonti non rispondono", i = ic::WARNING, n = r),
                (_, 1) => tr!("{i}  1 fonte ferma da mesi", i = ic::WARNING),
                (_, n) => tr!("{i}  {n} fonti ferme da mesi", i = ic::WARNING, n = n),
            };
            let g = ui.fonts(|fo| fo.layout_no_wrap(t, f(12.5), ATTENTION));
            let r = Rect::from_min_size(pos2(x - 20.0 - g.size().x - 16.0, cy - 13.0), vec2(g.size().x + 16.0, 26.0));
            let resp = ui.interact(r, Id::new("rotte"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr!("Vedi quali in Impostazioni"));
            let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), HOVER);
            p.rect_filled(r, 6, ATTENTION.gamma_multiply(0.10 + 0.08 * h));
            p.galley(pos2(r.left() + 8.0, cy - g.size().y / 2.0), g, ATTENTION);
            if resp.clicked() {
                self.vai(Vista::Impostazioni);
            }
            x = r.left();
        }

        // Ricerca: parte dove parte il contenuto, così la colonna sinistra resta allineata.
        let largo = (x - 24.0 - (rect.left() + MENU)).clamp(160.0, 420.0);
        self.ricerca(ui, Rect::from_min_size(pos2(rect.left() + MENU, cy - 15.0), vec2(largo, 30.0)));
    }

    fn ricerca(&mut self, ui: &mut egui::Ui, r: Rect) {
        let id = Id::new("cerca");
        let ctx = ui.ctx().clone();
        let fuoco = ctx.memory(|m| m.has_focus(id));
        let t = ctx.animate_bool_with_time(Id::new("cerca-fuoco"), fuoco, HOVER);
        let p = ui.painter().clone();
        p.rect_filled(r, 8, mix(SUBTLE, CANVAS, t));
        p.rect_stroke(r, 8, Stroke::new(1.0, mix(FILO, ACCENT, t)), StrokeKind::Inside);
        p.text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, ic::MAGNIFYING_GLASS, f(15.0), mix(SPENTO, MUTED, t));
        let campo = Rect::from_min_max(pos2(r.left() + 34.0, r.top()), pos2(r.right() - 56.0, r.bottom()));
        let resp = ui.put(
            campo,
            egui::TextEdit::singleline(&mut self.cerca).id(id).frame(false).font(f(13.5)).hint_text(RichText::new(tr!("Cerca nelle notizie")).color(SPENTO)).margin(Margin::symmetric(0, 7)).vertical_align(Align::Center),
        );
        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.cerca.clear();
            resp.surrender_focus();
        }
        if self.cerca.is_empty() {
            if !fuoco {
                tasto(&p, pos2(r.right() - 10.0, r.center().y), "Ctrl K");
            }
        } else if bottone_icona(ui, Id::new("cancella"), Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), vec2(24.0, 24.0)), ic::X, MUTED, tr!("Cancella  (Esc)")).clicked() {
            self.cerca.clear();
        }
    }

    /// Una volta al giorno (e all'avvio) chiede a GitHub se c'è una versione nuova; a installazione finita riavvia.
    fn versioni(&mut self, ctx: &egui::Context) {
        if let Some(Ok(r)) = self.cerca_versione.as_ref().map(|rx| rx.try_recv()) {
            self.cerca_versione = None;
            self.nuova = r.ok().flatten(); // senza rete non si dice niente: si riprova domani
        }
        if let Some(Ok(r)) = self.installa.as_ref().map(|rx| rx.try_recv()) {
            self.installa = None;
            match r {
                Ok(percorso) => {
                    self.salva();
                    aggiorna::riavvia(&percorso);
                }
                Err(e) => self.sbaglio(ctx, tr!("Aggiornamento non riuscito: {e}", e = e)),
            }
        }
        let acceso = self.cfg.as_ref().is_ok_and(|c| c.aggiornamenti);
        if acceso && self.cerca_versione.is_none() && adesso() >= self.prossima_versione {
            self.prossima_versione = adesso() + 86_400;
            let (tx, rx) = mpsc::channel();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(aggiorna::controlla());
                c.request_repaint();
            });
            self.cerca_versione = Some(rx);
        }
        if !acceso {
            self.nuova = None;
        }
    }

    /// Un .json o un .toml lasciato sulla finestra si importa: fonti e parole nuove si aggiungono a quelle che ci sono.
    fn file_trascinati(&mut self, ctx: &egui::Context) {
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            // Una cartella o un lockfile è un progetto da controllare, non una configurazione da importare.
            if let Some(p) = file.path.as_ref().filter(|p| p.is_dir() || lockfile_locale(&p.display().to_string()).is_some()) {
                let percorso = p.display().to_string();
                let mut esito = Err(String::new());
                self.cambia_config(ctx, |c| {
                    esito = aggiungi_locale(c, &percorso);
                    match &esito {
                        Ok(nome) => tr!("Aggiunto \"{nome}\": lo controllo adesso", nome = nome),
                        Err(e) => e.clone(),
                    }
                });
                match esito {
                    Ok(_) => self.avvia(ctx),
                    Err(e) => self.sbaglio(ctx, e),
                }
                self.vai(Vista::Impostazioni);
                continue;
            }
            let testo = match (&file.path, &file.bytes) {
                (Some(p), _) => fs::read_to_string(p).map_err(|e| e.to_string()),
                (None, Some(b)) => String::from_utf8(b.to_vec()).map_err(|e| e.to_string()),
                _ => continue,
            };
            let Ok(mut cfg) = self.cfg.clone() else { return };
            match testo.and_then(|t| importa(&mut cfg, &t)) {
                Ok((nf, np)) => {
                    if nf + np > 0 {
                        if let Err(e) = salva_config(&self.dir, &cfg) {
                            self.sbaglio(ctx, tr!("Non riesco a salvare: {e}", e = e));
                            return;
                        }
                        riclassifica(&cfg, &mut self.st);
                        self.parole_txt = cfg.parole.join(", ");
                        self.cfg = Ok(cfg);
                        self.salva();
                        if nf > 0 {
                            self.avvia(ctx);
                        }
                    }
                    self.avvisa(ctx, esito_import(nf, np));
                    self.vai(Vista::Impostazioni);
                }
                Err(e) => self.sbaglio(ctx, tr!("Non importato: {e}", e = e)),
            }
        }
        // Mentre trascini un file sopra la finestra, un velo dice cosa succede se lo lasci.
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("trascina")));
            let r = ctx.screen_rect();
            p.rect_filled(r, 0, Color32::from_black_alpha(150));
            p.rect_stroke(r.shrink(16.0), 12, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            p.text(r.center() - vec2(0.0, 18.0), Align2::CENTER_CENTER, ic::DOWNLOAD_SIMPLE, f(32.0), ACCENT);
            p.text(r.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, tr!("Lascia qui per importare fonti e parole"), fs(15.0), FG);
        }
    }

    /// Scorciatoie quando non si sta scrivendo in un campo. Tornano le azioni da applicare.
    fn tasti(&mut self, ctx: &egui::Context) -> Vec<Azione> {
        let mut azioni = vec![];
        let premuto = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command && !i.modifiers.alt);
        if ctx.input(|i| i.modifiers.command && (i.key_pressed(Key::K) || i.key_pressed(Key::F))) {
            ctx.memory_mut(|m| m.request_focus(Id::new("cerca")));
            return azioni;
        }
        if ctx.wants_keyboard_input() {
            return azioni;
        }
        if premuto(Key::Questionmark) || (premuto(Key::Escape) && self.aiuto) {
            self.aiuto = !self.aiuto;
            return azioni;
        }
        if premuto(Key::Slash) {
            ctx.memory_mut(|m| m.request_focus(Id::new("cerca")));
        }
        let passo: i64 = if premuto(Key::J) || premuto(Key::ArrowDown) {
            1
        } else if premuto(Key::K) || premuto(Key::ArrowUp) {
            -1
        } else {
            0
        };
        if passo != 0 && !self.ordine.is_empty() {
            let i = match self.sel.as_ref().and_then(|s| self.ordine.iter().position(|k| k == s)) {
                Some(i) => (i as i64 + passo).clamp(0, self.ordine.len() as i64 - 1) as usize,
                None => self.sel_pos.min(self.ordine.len() - 1), // la scelta è sparita (letta): si riparte da dov'era
            };
            self.sel = Some(self.ordine[i].clone());
            self.sel_pos = i;
            self.scorri = true;
        }
        if let Some(k) = self.sel.clone().filter(|k| self.st.voci.contains_key(k)) {
            if premuto(Key::Enter) || premuto(Key::O) {
                azioni.push(Azione::Apri(k.clone()));
            }
            if premuto(Key::E) {
                azioni.push(Azione::Letto(k.clone(), !self.st.voci[&k].letto));
            }
            if premuto(Key::C) {
                azioni.push(Azione::Copia(self.st.voci[&k].link.clone(), tr!("Link copiato").into()));
            }
        }
        if premuto(Key::Escape) {
            self.sel = None;
        }
        if premuto(Key::R) {
            self.avvia(ctx);
        }
        for (k, v) in [(Key::Num1, Vista::DaLeggere), (Key::Num2, Vista::DaSistemare), (Key::Num3, Vista::Tutte)] {
            if premuto(k) {
                azioni.push(Azione::Vai(v));
            }
        }
        azioni
    }

    /// Avviso breve in basso al centro: entra salendo, resta 2 secondi, sfuma.
    fn toast(&mut self, ctx: &egui::Context) {
        let Some((testo, quando, ok)) = self.toast.clone() else { return };
        let eta = ctx.input(|i| i.time) - quando;
        let durata = if ok { TOAST } else { TOAST * 2.0 }; // un errore resta il tempo di leggerlo
        if eta > durata {
            self.toast = None;
            return;
        }
        ctx.request_repaint();
        let a = ease((eta / 0.16).min(1.0) as f32) * ((durata - eta) / 0.3).clamp(0.0, 1.0) as f32;
        egui::Area::new(Id::new("toast")).order(egui::Order::Tooltip).interactable(false).anchor(Align2::CENTER_BOTTOM, vec2(MENU / 2.0, -28.0 + (1.0 - a) * 10.0)).show(ctx, |ui| {
            ui.multiply_opacity(a);
            egui::Frame::new().fill(OVERLAY).stroke(Stroke::new(1.0, BORDO)).corner_radius(8).inner_margin(Margin::symmetric(14, 9)).shadow(ctx.style().visuals.popup_shadow).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icona, colore) = if ok { (ic::CHECK_CIRCLE, SUCCESS) } else { (ic::WARNING_CIRCLE, DANGER) };
                    ui.label(RichText::new(icona).font(f(15.0)).color(colore));
                    ui.label(RichText::new(testo).font(f(13.5)).color(FG));
                });
            });
        });
    }

    fn scorciatoie(&mut self, ctx: &egui::Context) {
        let righe = [
            ("J  K", tr!("Notizia dopo, prima")),
            (tr!("Invio"), tr!("Apri la notizia scelta")),
            ("E", tr!("Segna letta o da leggere")),
            ("C", tr!("Copia il link")),
            ("/", tr!("Cerca")),
            ("1  2  3", tr!("Da leggere, Da sistemare, Tutte")),
            ("R", tr!("Aggiorna adesso")),
            ("Esc", tr!("Togli la scelta o chiudi")),
        ];
        // Entra e esce sfumando; dietro un velo scuro, e un clic sul velo chiude.
        let t = ease(ctx.animate_bool_with_time(Id::new("aiuto-anim"), self.aiuto, CAMBIO));
        if t == 0.0 {
            return;
        }
        egui::Area::new(Id::new("aiuto-velo")).order(egui::Order::Foreground).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
            let r = ctx.screen_rect();
            ui.painter().rect_filled(r, 0, Color32::from_black_alpha((120.0 * t) as u8));
            if ui.allocate_rect(r, Sense::click()).clicked() {
                self.aiuto = false;
            }
        });
        egui::Area::new(Id::new("aiuto")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(MENU / 2.0, (1.0 - t) * 8.0)).show(ctx, |ui| {
            ui.multiply_opacity(t);
            egui::Frame::new().fill(SUBTLE).stroke(Stroke::new(1.0, BORDO)).corner_radius(10).inner_margin(Margin::symmetric(22, 18)).shadow(ctx.style().visuals.popup_shadow).show(ui, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr!("{i}  Scorciatoie", i = ic::KEYBOARD)).font(fs(15.0)).color(FG));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(ic::X).font(f(15.0)).color(MUTED)).frame(false)).on_hover_text(tr!("Chiudi  (Esc)")).clicked() {
                            self.aiuto = false;
                        }
                    });
                });
                ui.add_space(10.0);
                for (k, d) in righe {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                    let p = ui.painter();
                    p.text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, d, f(13.5), MUTED);
                    tasto(p, pos2(r.right(), r.center().y), k);
                }
            });
        });
    }

    fn menu(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let mut azioni = vec![];
        let cercando = !self.cerca.trim().is_empty();
        let gravi = pacchetti(&self.st.falle).iter().filter(|p| p.gravi > 0).count();
        let da_leggere = self.conta(|v| !v.letto && !v.rumore);
        let da_sistemare = self.conta(|v| Self::da_sistemare(v) && !v.letto) + gravi;
        let con_falle = !self.st.falle.is_empty() || self.cfg.as_ref().is_ok_and(|c| !c.dipendenze.is_empty());
        // Il fondo della voce attiva si disegna per primo e scivola da una voce all'altra.
        let fondo = ui.painter().add(Shape::Noop);
        let mut attiva_r: Option<Rect> = None;
        let mut voce = |ui: &mut egui::Ui, v: Vista, icona: &str, testo: &str, n: usize, rosso: bool| {
            let attiva = !cercando && self.vista == v;
            let (cliccata, r) = voce_menu(ui, attiva, icona, testo, n, rosso);
            if attiva {
                attiva_r = Some(r);
            }
            if cliccata {
                azioni.push(Azione::Vai(v));
            }
        };

        egui::TopBottomPanel::bottom("menu-basso").show_separator_line(false).frame(egui::Frame::new()).show_inside(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            voce(ui, Vista::Impostazioni, ic::GEAR_SIX, tr!("Fonti e impostazioni"), 0, false);
            ui.add_space(6.0);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
            let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), HOVER);
            ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, tr!("Scorciatoie"), f(12.5), mix(SPENTO, MUTED, h));
            tasto(ui.painter(), pos2(r.right() - 6.0, r.center().y), "?");
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.aiuto = !self.aiuto;
            }
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            voce(ui, Vista::DaLeggere, ic::TRAY, tr!("Da leggere"), da_leggere, false);
            voce(ui, Vista::DaSistemare, ic::WARNING_CIRCLE, tr!("Da sistemare"), da_sistemare, true);
            voce(ui, Vista::Tutte, ic::NEWSPAPER, tr!("Tutte le notizie"), 0, false);
            let sezioni = self.sezioni();
            if !sezioni.is_empty() {
                etichetta_menu(ui, tr!("Sezioni"));
                for s in sezioni {
                    let n = self.conta(|v| v.area == s && !v.letto && !v.rumore);
                    voce(ui, Vista::Sezione(s.clone()), ic::HASH, &s, n, false);
                }
            }
            if con_falle {
                etichetta_menu(ui, tr!("Progetti"));
                voce(ui, Vista::Falle, ic::SHIELD_WARNING, tr!("Falle nelle dipendenze"), self.st.falle.len(), gravi > 0);
            }
        });

        if let Some(r) = attiva_r {
            let ctx = ui.ctx();
            let y = ctx.animate_value_with_time(Id::new("menu-y"), r.top(), CAMBIO);
            let r = Rect::from_min_size(pos2(r.left(), y), r.size());
            ui.painter().set(fondo, Shape::Vec(vec![Shape::rect_filled(r, 6, OVERLAY), Shape::rect_filled(Rect::from_min_size(pos2(r.left(), r.center().y - 8.0), vec2(2.0, 16.0)), 1, ACCENT)]));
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
                    ui.label(RichText::new(sotto).font(f(13.5)).color(MUTED));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let non_lette: Vec<&String> = chiavi.iter().filter(|k| !self.st.voci[*k].letto).collect();
                if !non_lette.is_empty() && ui.add(bottone(ic::CHECKS, tr!("Segna tutte come lette"))).clicked() {
                    azioni.extend(non_lette.iter().map(|k| Azione::Letto((*k).clone(), true)));
                    azioni.push(Azione::Fatto(if non_lette.len() == 1 { tr!("Segnata come letta").into() } else { tr!("{n} notizie segnate come lette", n = non_lette.len()) }));
                }
                if filtro {
                    ui.add_space(6.0);
                    segmento(ui, &mut self.solo_non_letti, [tr!("Da leggere"), tr!("Tutte")]);
                }
            });
        });
        ui.add_space(22.0);
        azioni
    }

    fn pagina_da_leggere(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        if self.cfg.as_ref().is_ok_and(|c| c.fonte.is_empty() && c.dipendenze.is_empty()) {
            return self.benvenuto(ui);
        }
        let chiavi = self.voci();
        // In cima quello che pesa (urgente prima), sotto il resto per sezione.
        let (mut subito, resto): (Vec<String>, Vec<String>) = chiavi.iter().cloned().partition(|k| Self::da_sistemare(&self.st.voci[k]));
        subito.sort_by_key(|k| self.st.voci[k].prio);
        // Il titolo dice com'è la situazione; il sottotitolo il resto.
        let titolo = match (subito.len(), resto.len()) {
            (0, 0) => tr!("Hai letto tutto.").to_string(),
            (0, _) => tr!("Niente di urgente.").to_string(),
            (1, _) => tr!("Una cosa da guardare subito.").to_string(),
            (s, _) => tr!("{s} cose da guardare subito.", s = s),
        };
        let sotto = match resto.len() {
            0 => String::new(),
            1 => tr!("Più una notizia da leggere quando hai tempo.").into(),
            r => tr!("Più {r} notizie da leggere quando hai tempo.", r = r),
        };
        let mut azioni = self.titolo_pagina(ui, &titolo, &sotto, false, &chiavi);

        let gravi = pacchetti(&self.st.falle).iter().filter(|p| p.gravi > 0).count();
        if gravi > 0 {
            let testo = if gravi == 1 { tr!("Un pacchetto con falle gravi nei tuoi progetti.").to_string() } else { tr!("{n} pacchetti con falle gravi nei tuoi progetti.", n = gravi) };
            egui::Frame::new().fill(DANGER.gamma_multiply(0.08)).stroke(Stroke::new(1.0, DANGER.gamma_multiply(0.35))).corner_radius(8).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ic::SHIELD_WARNING).font(f(18.0)).color(DANGER));
                    ui.label(RichText::new(testo).font(f(14.0)).color(FG));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(bottone(ic::ARROW_RIGHT, tr!("Vedi le falle"))).clicked() {
                            azioni.push(Azione::Vai(Vista::Falle));
                        }
                    });
                });
            });
            ui.add_space(20.0);
        }

        if chiavi.is_empty() && self.conta(|v| v.letto && Self::da_sistemare(v) && v.visto >= adesso() - 7 * 86_400) == 0 {
            vuoto(ui, ic::CHECK_CIRCLE, tr!("Niente di nuovo."), &tr!("Le novità arrivano da sole: Radar controlla le fonti {ogni}.", ogni = ogni_testo(self.ogni())));
            return azioni;
        }
        if !subito.is_empty() {
            let segna = gruppo(ui, tr!("Da guardare subito"), subito.len(), Some((ic::CHECKS, tr!("Segna come lette"))), |ui| {
                for k in &subito {
                    azioni.extend(riga_post(ui, k, &self.st.voci[k], true));
                }
            });
            if segna {
                azioni.extend(subito.iter().map(|k| Azione::Letto(k.clone(), true)));
            }
            ui.add_space(20.0);
        }
        if subito.is_empty() {
            // Niente di nuovo che pesa: si vede comunque cosa è passato di importante in settimana.
            let da = adesso() - 7 * 86_400;
            let pausa = self.in_pausa();
            let mut viste: Vec<String> = self.st.voci.iter().filter(|(_, v)| v.letto && Self::da_sistemare(v) && v.visto >= da && !pausa.contains(&v.fonte)).map(|(k, _)| k.clone()).collect();
            viste.sort_by(|a, b| self.st.voci[b].giorno().cmp(&self.st.voci[a].giorno()).then(self.st.voci[a].prio.cmp(&self.st.voci[b].prio)));
            viste.truncate(8);
            if !viste.is_empty() {
                gruppo(ui, tr!("Importanti della settimana, già lette"), viste.len(), None, |ui| {
                    for k in &viste {
                        azioni.extend(riga_post(ui, k, &self.st.voci[k], true));
                    }
                });
                ui.add_space(20.0);
            }
        }
        azioni.extend(self.gruppi_per_sezione(ui, &resto));
        azioni
    }

    fn pagina_da_sistemare(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let chiavi = self.voci();
        let mut azioni = self.titolo_pagina(ui, tr!("Da sistemare"), tr!("Falle gravi nei tuoi progetti e notizie che contengono le tue parole."), true, &chiavi);
        let gravi: Vec<(String, String, String, Option<String>, usize, usize)> = pacchetti(&self.st.falle).into_iter().filter(|p| p.gravi > 0).map(|p| (p.repo, p.nome, p.versione, p.fix, p.gravi, p.falle.len())).collect();
        if gravi.is_empty() && chiavi.is_empty() {
            vuoto(ui, ic::CHECK_CIRCLE, tr!("Niente da sistemare."), tr!("Qui finiscono le falle gravi nelle dipendenze e le notizie delle fonti con l'allerta che contengono le tue parole."));
            return azioni;
        }
        if !gravi.is_empty() {
            gruppo(ui, tr!("Falle gravi nelle dipendenze"), gravi.len(), None, |ui| {
                for (repo, nome, versione, fix, n_gravi, n) in &gravi {
                    let dove = match fix {
                        Some(x) => tr!("da aggiornare almeno a {v}", v = x),
                        None => tr!("nessuna correzione pubblicata").into(),
                    };
                    let meta = tr!("{repo}  ·  {g} gravi su {n}", repo = repo, g = n_gravi, n = n);
                    if riga(ui, &meta, &[], &format!("{nome} {versione}"), false, DANGER, true, true, &dove, tr!("Vedi le falle")).0.clicked() {
                        azioni.push(Azione::Vai(Vista::Falle));
                    }
                }
            });
            ui.add_space(20.0);
        }
        if !chiavi.is_empty() {
            gruppo(ui, tr!("Notizie con le tue parole"), chiavi.len(), None, |ui| {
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
            None => tr!("Gli ultimi 30 giorni di tutte le fonti, per sezione.").into(),
        };
        let mut azioni = self.titolo_pagina(ui, titolo, &sotto, true, &chiavi);
        if let Some(s) = &sezione {
            let rumore = self.conta(|v| &v.area == s && v.rumore);
            if rumore > 0 {
                ui.checkbox(&mut self.mostra_rumore, tr!("Mostra anche le {n} notizie senza le tue parole", n = rumore));
                ui.add_space(12.0);
            }
        }
        if chiavi.is_empty() {
            vuoto(ui, ic::TRAY, if self.solo_non_letti { tr!("Hai letto tutto qui.") } else { tr!("Ancora niente qui.") }, &tr!("Le notizie arrivano a ogni controllo, {ogni}.", ogni = ogni_testo(self.ogni())));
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
            0 => tr!("Nessuna notizia").to_string(),
            1 => tr!("Una notizia").to_string(),
            n => tr!("{n} notizie", n = n),
        };
        let mut azioni = self.titolo_pagina(ui, &tr!("Risultati per “{q}”", q = self.cerca.trim()), &tr!("{n} in tutte le sezioni. Esc per tornare indietro.", n = n), false, &chiavi);
        if chiavi.is_empty() {
            vuoto(ui, ic::MAGNIFYING_GLASS, tr!("Niente con questa parola."), tr!("La ricerca guarda titolo, riassunto e nome della fonte degli ultimi 30 giorni."));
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
            let cliccato = gruppo(ui, &s, ks.len(), segna.then_some((ic::CHECKS, tr!("Segna come lette"))), |ui| {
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
            let cliccato = gruppo(ui, &giorno_lungo(&g), ks.len(), ks.iter().any(|k| !self.st.voci[*k].letto).then_some((ic::CHECKS, tr!("Segna come lette"))), |ui| {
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
            ui.label(RichText::new(tr!("Altre {n} più vecchie: cercale con la ricerca.", n = chiavi.len() - MAX_POST)).color(MUTED));
        }
        azioni
    }

    fn pagina_falle(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let mut azioni = self.titolo_pagina(ui, tr!("Falle nelle dipendenze"), tr!("I lockfile dei tuoi progetti confrontati con il database pubblico OSV."), false, &[]);
        for e in &self.st.errori_dip {
            ui.colored_label(ATTENTION, tr!("Controllo non riuscito: {e}", e = e));
            ui.add_space(8.0);
        }
        if self.st.falle.is_empty() {
            let (t, d) = if self.cfg.as_ref().is_ok_and(|c| c.dipendenze.is_empty()) {
                (tr!("Nessun progetto da controllare."), tr!("Aggiungi un package-lock.json o un pnpm-lock.yaml in Fonti e impostazioni."))
            } else if self.st.ultimo_giro.is_some() {
                (tr!("Nessuna falla nota."), tr!("Le dipendenze dei tuoi progetti non hanno falle pubblicate su OSV."))
            } else {
                (tr!("Ancora nessun controllo."), tr!("Il primo parte da solo tra pochi secondi."))
            };
            vuoto(ui, ic::SHIELD_CHECK, t, d);
            return azioni;
        }
        let testi: BTreeMap<String, String> = testi_correzione(&self.st.falle).into_iter().collect();
        let tutti = pacchetti(&self.st.falle);
        let mut repo: Vec<String> = tutti.iter().map(|p| p.repo.clone()).collect();
        repo.dedup();
        for r in repo {
            let n = self.st.falle.iter().filter(|f| f.repo == r).count();
            let copia = gruppo(ui, &r, n, testi.contains_key(&r).then_some((ic::COPY, tr!("Copia le istruzioni per aggiornare"))), |ui| {
                for p in tutti.iter().filter(|p| p.repo == r) {
                    for fa in &p.falle {
                        let cve: Vec<&str> = fa.alias.iter().filter(|a| a.starts_with("CVE-")).map(String::as_str).collect();
                        let codice = if cve.is_empty() { fa.id.clone() } else { cve.join(", ") };
                        let meta = tr!("{pacchetto} {versione}  ·  gravità {g}  ·  {codice}", pacchetto = p.nome, versione = p.versione, g = gravita(&fa.gravita), codice = codice);
                        let destra = match &p.fix {
                            Some(x) => tr!("aggiorna a {v}", v = x),
                            None => tr!("nessuna correzione").into(),
                        };
                        let colore = if grave(&fa.gravita) { DANGER } else { ATTENTION };
                        if riga(ui, &meta, &[], &fa.titolo, false, colore, true, false, &destra, tr!("Apri su OSV")).0.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://osv.dev/vulnerability/{}", fa.id)));
                        }
                    }
                }
            });
            if copia {
                if let Some(t) = testi.get(&r) {
                    azioni.push(Azione::Copia(t.clone(), tr!("Istruzioni copiate: incollale nel tuo assistente").into()));
                }
            }
            ui.add_space(20.0);
        }
        ui.label(RichText::new(tr!("Contano anche i pacchetti usati solo in sviluppo: per quelli la gravità reale è più bassa.")).font(f(13.0)).color(MUTED));
        azioni
    }

    fn benvenuto(&mut self, ui: &mut egui::Ui) -> Vec<Azione> {
        let mut azioni = vec![];
        ui.add_space(24.0);
        ui.label(RichText::new(tr!("Cosa vuoi tenere d'occhio?")).font(fs(24.0)).color(FG));
        ui.add_space(4.0);
        ui.label(RichText::new(tr!("Radar legge da solo i feed che scegli e ti mette in cima quello che conta. Si parte da una fonte.")).font(f(14.5)).color(MUTED));
        ui.add_space(24.0);
        for (icona, t, d) in [
            (ic::RSS_SIMPLE, tr!("Fonti"), tr!("Qualsiasi feed RSS o Atom: blog, notizie, bollettini di sicurezza, le release di un progetto GitHub.")),
            (ic::TAG, tr!("Parole"), tr!("I nomi delle cose che usi. Una notizia che ne contiene una sale di livello.")),
            (ic::PACKAGE, tr!("Progetti"), tr!("Un package-lock.json o pnpm-lock.yaml: Radar cerca le falle note nelle dipendenze.")),
        ] {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(icona).font(f(18.0)).color(ACCENT));
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(t).font(fs(14.0)).color(FG));
                    ui.label(RichText::new(d).font(f(13.5)).color(MUTED));
                });
            });
            ui.add_space(12.0);
        }
        ui.add_space(12.0);
        if ui.add(bottone_primario(&tr!("{i}  Aggiungi la prima fonte", i = ic::PLUS))).clicked() {
            azioni.push(Azione::Vai(Vista::Impostazioni));
        }
        azioni
    }

    fn impostazioni(&mut self, ui: &mut egui::Ui) {
        self.titolo_pagina(ui, tr!("Fonti e impostazioni"), tr!("Cosa legge Radar e dove ti avvisa. Tutto resta su questo computer."), false, &[]);
        let Ok(mut cfg) = self.cfg.clone() else {
            vuoto(ui, ic::WARNING, tr!("fonti.toml non è valido."), &tr!("Correggilo a mano in {dir} e riapri Radar.", dir = self.dir.display()));
            return;
        };
        let ctx = ui.ctx().clone();
        let mut msg: Option<(bool, String)> = None;
        let mut cambiato = false;
        let mut leggi_subito = false;

        // Fonti
        let mut togli = None;
        let mut pausa = None;
        gruppo(ui, tr!("Fonti"), cfg.fonte.len(), None, |ui| {
            if cfg.fonte.is_empty() {
                riga_altro_testo(ui, tr!("Nessuna fonte. Aggiungi la prima qui sotto."));
            }
            for (i, fo) in cfg.fonte.iter().enumerate() {
                let salute = self.st.fonti.get(&fo.nome);
                let (colore, stato) = match salute {
                    _ if !fo.attiva => (SPENTO, tr!("In pausa").to_string()),
                    Some(s) if s.errore.is_some() => (DANGER, tr!("Non risponde").to_string()),
                    Some(s) if s.ferma().is_some() => (ATTENTION, tr!("Niente di nuovo da {n} giorni", n = s.ferma().unwrap_or_default())),
                    Some(Salute { ok: Some(t), voci, .. }) => (SUCCESS, tr!("{n} post, letta alle {ora}", n = voci, ora = ora(*t))),
                    _ => (SPENTO, tr!("Non ancora letta").to_string()),
                };
                let mut meta = format!("{}  ·  {}", fo.sezione, fo.url);
                if fo.allerta {
                    meta = tr!("Allerta  ·  {meta}", meta = meta);
                }
                let errore = self.st.fonti.get(&fo.nome).and_then(|s| s.errore.as_deref());
                let (via, commuta) = riga_voce(ui, Id::new(("fonte", &fo.nome)), &fo.nome, &meta, colore, &stato, errore, Some(!fo.attiva));
                if via {
                    togli = Some(i);
                }
                if commuta {
                    pausa = Some(i);
                }
            }
        });
        if let Some(i) = pausa {
            let fo = &mut cfg.fonte[i];
            fo.attiva = !fo.attiva;
            msg = Some((true, if fo.attiva { tr!("{f} riprende: la leggo adesso", f = fo.nome) } else { tr!("{f} in pausa", f = fo.nome) }));
            leggi_subito = fo.attiva;
            cambiato = true;
        }
        if let Some(i) = togli {
            let fo = cfg.fonte.remove(i);
            msg = Some((true, tr!("Tolta la fonte \"{f}\"", f = fo.nome)));
            cambiato = true;
        }

        ui.add_space(12.0);
        let sezioni = self.sezioni();
        egui::Frame::new().fill(SUBTLE).stroke(Stroke::new(1.0, FILO)).corner_radius(8).inner_margin(Margin::symmetric(20, 18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr!("{i}  Aggiungi una fonte", i = ic::PLUS)).font(fs(14.0)).color(FG));
            ui.add_space(10.0);
            let largo = ui.available_width() - 150.0;
            egui::Grid::new("nuova-fonte").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(RichText::new(tr!("Nome")).color(MUTED));
                ui.add(campo(&mut self.f_nome, tr!("Il blog di Mario"), largo));
                ui.end_row();
                ui.label(RichText::new(tr!("Indirizzo del feed")).color(MUTED));
                ui.add(campo(&mut self.f_url, "https://esempio.it/feed.xml", largo));
                ui.end_row();
                ui.label(RichText::new(tr!("Sezione")).color(MUTED));
                ui.vertical(|ui| {
                    ui.add(campo(&mut self.f_sezione, tr!("Sicurezza"), largo));
                    if !sezioni.is_empty() {
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for s in &sezioni {
                                if ui.add(egui::Button::new(RichText::new(s).font(f(12.5)).color(MUTED)).small().corner_radius(10)).clicked() {
                                    self.f_sezione = s.clone();
                                }
                            }
                        });
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut self.f_allerta, RichText::new(tr!("Allerta: in prima pagina solo le notizie con le mie parole")).font(f(13.5)).color(MUTED));
                ui.end_row();
            });
            ui.add_space(12.0);
            let pronto = !(self.f_nome.trim().is_empty() || self.f_url.trim().is_empty() || self.f_sezione.trim().is_empty());
            if ui.add_enabled(pronto, bottone_primario(&tr!("{i}  Aggiungi la fonte", i = ic::PLUS))).on_disabled_hover_text(tr!("Servono nome, indirizzo e sezione")).clicked() {
                let (nome, url, sezione) = (self.f_nome.trim().to_string(), self.f_url.trim().to_string(), self.f_sezione.trim().to_string());
                msg = Some(if !(url.starts_with("https://") || url.starts_with("http://")) {
                    (false, tr!("L'indirizzo deve iniziare con https://").into())
                } else if cfg.fonte.iter().any(|x| x.nome == nome) {
                    (false, tr!("C'è già una fonte chiamata \"{nome}\"", nome = nome))
                } else {
                    cfg.fonte.push(Fonte::nuova(&nome, &url, &sezione, self.f_allerta));
                    self.f_nome.clear();
                    self.f_url.clear();
                    cambiato = true;
                    leggi_subito = true;
                    (true, tr!("Aggiunta \"{nome}\": la leggo adesso", nome = nome))
                });
            }
        });

        // Parole
        titolo_sezione(ui, ic::TAG, tr!("Parole da seguire"), tr!("I nomi delle cose che usi. Una notizia che ne contiene una sale di livello; nelle fonti con l'allerta resta in prima pagina solo se ne contiene una. Separate da virgole."));
        ui.add(egui::TextEdit::multiline(&mut self.parole_txt).font(fm(13.5)).hint_text("nginx, openssl, postgresql").desired_rows(3).desired_width(f32::INFINITY).margin(Margin::symmetric(12, 10)));
        ui.add_space(8.0);
        let diverse = self.parole_txt.trim() != cfg.parole.join(", ");
        if ui.add_enabled(diverse, bottone(ic::FLOPPY_DISK, tr!("Salva le parole"))).clicked() {
            let mut p: Vec<String> = vec![];
            for w in self.parole_txt.split([',', '\n']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()) {
                if !p.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
                    p.push(w);
                }
            }
            self.parole_txt = p.join(", ");
            msg = Some((true, tr!("{n} parole salvate: valgono per le notizie nuove", n = p.len())));
            cfg.parole = p;
            cambiato = true;
        }

        // Avvisi
        titolo_sezione(ui, ic::BELL_SIMPLE, tr!("Avvisi fuori da Radar"), tr!("Il webhook di un canale Discord o Slack, o un indirizzo ntfy per il telefono. Arrivano solo le notizie nuove, con livello e motivo."));
        if env::var("RADAR_WEBHOOK").is_ok_and(|u| !u.trim().is_empty()) {
            ui.label(RichText::new(tr!("{i}  La variabile RADAR_WEBHOOK è impostata e vince su questo campo.", i = ic::INFO)).font(f(13.0)).color(ATTENTION));
            ui.add_space(6.0);
        }
        ui.horizontal(|ui| {
            let largo = ui.available_width() - 250.0;
            ui.add(campo(&mut self.w_url, "https://discord.com/api/webhooks/…", largo));
            let diverso = self.w_url.trim() != cfg.webhook;
            if ui.add_enabled(diverso, bottone(ic::FLOPPY_DISK, tr!("Salva"))).clicked() {
                let u = self.w_url.trim().to_string();
                if u.is_empty() || u.starts_with("https://") || u.starts_with("http://") {
                    msg = Some((true, if u.is_empty() { tr!("Webhook tolto").into() } else { tr!("Webhook salvato").into() }));
                    cfg.webhook = u;
                    cambiato = true;
                } else {
                    msg = Some((false, tr!("Il webhook deve iniziare con https://").into()));
                }
            }
            if self.prova.is_some() {
                ui.add_enabled(false, bottone(ic::PAPER_PLANE_TILT, tr!("Mando…")));
            } else if ui.add_enabled(cfg.webhook().is_some() && !diverso, bottone(ic::PAPER_PLANE_TILT, tr!("Prova"))).on_hover_text(tr!("Manda tre avvisi finti, uno per livello")).clicked() {
                let (tx, rx) = mpsc::channel();
                let (url, ctx) = (cfg.webhook().unwrap_or_default(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(avvisi::prova(&url));
                    ctx.request_repaint();
                });
                self.prova = Some(rx);
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("Cosa mandare")).font(f(13.5)).color(MUTED));
            ui.add_space(6.0);
            if let Some(i) = scelta(ui, Some(cfg.soglia() as usize), &soglie().map(|(_, t)| t)) {
                cfg.avvisa = soglie()[i].0.into();
                cambiato = true;
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("Riassunto ogni giorno")).font(f(13.5)).color(MUTED));
            ui.add_space(6.0);
            let ore = ["", "07:00", "08:00", "09:00", "18:00"];
            let attuale = ore.iter().position(|o| cfg.ora_riassunto().map(|t| t.format("%H:%M").to_string()).unwrap_or_default() == *o);
            if let Some(i) = scelta(ui, attuale, &[tr!("Spento"), "7:00", "8:00", "9:00", "18:00"]) {
                cfg.riassunto = ore[i].into();
                cambiato = true;
            }
        });
        ui.label(RichText::new(tr!("Un messaggio solo: quante notizie in 24 ore, quante importanti, e le cinque da guardare.")).font(f(12.5)).color(SPENTO));
        if let Some(e) = &self.st.errore_webhook {
            ui.add_space(8.0);
            ui.label(RichText::new(tr!("{i}  L'ultimo invio non è riuscito. {e}", i = ic::WARNING, e = e)).font(f(13.0)).color(DANGER));
        }

        // Controllo automatico
        titolo_sezione(ui, ic::CLOCK_COUNTDOWN, tr!("Controllo automatico"), tr!("Ogni quanto Radar rilegge le fonti, a finestra aperta e come servizio. Il logo in alto a sinistra mostra quanto manca."));
        let attuale = intervalli().iter().position(|(m, _)| i64::from(*m) * 60 == cfg.ogni());
        if let Some(i) = scelta(ui, attuale, &intervalli().map(|(_, t)| t)) {
            cfg.ogni_minuti = intervalli()[i].0;
            cambiato = true;
        }

        // Dimensione: tutta l'interfaccia insieme, testo e spazi, così le proporzioni restano quelle disegnate.
        titolo_sezione(ui, ic::TEXT_AA, tr!("Dimensione del testo"), tr!("Ingrandisce tutta la finestra. Anche Ctrl + e Ctrl − lo fanno al volo, senza salvarlo."));
        let attuale = ZOOM_SCELTE.iter().position(|z| (*z - cfg.zoom()).abs() < 0.01);
        if let Some(i) = scelta(ui, attuale, &[tr!("Normale"), tr!("Grande"), tr!("Più grande"), tr!("Molto grande")]) {
            cfg.zoom = ZOOM_SCELTE[i];
            ctx.set_zoom_factor(cfg.zoom);
            cambiato = true;
        }

        // Lingua e aggiornamenti
        titolo_sezione(ui, ic::TRANSLATE, tr!("Lingua"), tr!("Della finestra e degli avvisi. Per aggiungerne una basta un file: vedi TRANSLATING.md su GitHub."));
        let lingue = lingua::disponibili(&self.dir);
        let attuale = lingue.iter().position(|(c, _)| *c == lingua::attuale());
        let nomi: Vec<&str> = lingue.iter().map(|(_, n)| n.as_str()).collect();
        if let Some(i) = scelta(ui, attuale, &nomi) {
            cfg.lingua = lingue[i].0.clone();
            lingua::imposta(&cfg.lingua, &self.dir);
            cambiato = true;
        }
        ui.add_space(16.0);
        let mut aggiornamenti = cfg.aggiornamenti;
        if ui.checkbox(&mut aggiornamenti, RichText::new(tr!("Controlla una volta al giorno se c'è una versione nuova")).font(f(13.5)).color(MUTED)).changed() {
            cfg.aggiornamenti = aggiornamenti;
            cambiato = true;
        }
        ui.label(RichText::new(tr!("Versione {v}. Quando ne esce una nuova compare in alto: un clic la installa.", v = env!("CARGO_PKG_VERSION"))).font(f(12.5)).color(SPENTO));

        // Progetti: dal computer e da GitHub, nello stesso elenco
        titolo_sezione(ui, ic::PACKAGE, tr!("Progetti da controllare"), tr!("Radar legge il package-lock.json o pnpm-lock.yaml di ogni progetto e cerca le falle note delle dipendenze nel database pubblico OSV. I progetti possono stare sul computer o su GitHub."));
        let mut togli = None;
        if !cfg.dipendenze.is_empty() {
            gruppo(ui, tr!("Progetti"), cfg.dipendenze.len(), None, |ui| {
                for (i, d) in cfg.dipendenze.iter().enumerate() {
                    let (dove, colore) = if d.github.is_empty() { (d.lockfile.clone(), SPENTO) } else { (format!("github.com/{}  ·  {}", d.github, d.lockfile), ACCENT) };
                    let meta = if d.ramo.is_empty() { dove } else { tr!("{file}  ·  dal ramo {ramo}", file = dove, ramo = d.ramo) };
                    let stato = if d.github.is_empty() { tr!("Sul computer") } else { tr!("Su GitHub") };
                    if riga_voce(ui, Id::new(("progetto", &d.nome, &d.github)), &d.nome, &meta, colore, stato, None, None).0 {
                        togli = Some(i);
                    }
                }
            });
            ui.add_space(14.0);
        }
        if let Some(i) = togli {
            let d = cfg.dipendenze.remove(i);
            msg = Some((true, tr!("Tolto il progetto \"{nome}\"", nome = d.nome)));
            cambiato = true;
        }

        // Dal computer: una cartella o il lockfile, scritto o trascinato sulla finestra
        egui::Frame::new().fill(SUBTLE).stroke(Stroke::new(1.0, FILO)).corner_radius(8).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr!("{i}  Dal computer", i = ic::FOLDER_SIMPLE)).font(fs(14.0)).color(FG));
            ui.label(RichText::new(tr!("La cartella del progetto o il suo lockfile. Puoi anche trascinare la cartella sulla finestra.")).font(f(13.0)).color(MUTED));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let largo = ui.available_width() - 120.0;
                ui.add(campo(&mut self.d_file, "C:\\progetti\\sito", largo));
                if ui.add_enabled(!self.d_file.trim().is_empty(), bottone(ic::PLUS, tr!("Aggiungi"))).clicked() {
                    msg = Some(match aggiungi_locale(&mut cfg, &self.d_file) {
                        Ok(nome) => {
                            self.d_file.clear();
                            cambiato = true;
                            leggi_subito = true;
                            (true, tr!("Aggiunto \"{nome}\": lo controllo adesso", nome = nome))
                        }
                        Err(e) => (false, e),
                    });
                }
            });
        });
        ui.add_space(12.0);

        // Da GitHub: collega l'account, poi spunta i repository da tenere d'occhio
        let in_corso = self.gh_lavoro.is_some();
        egui::Frame::new().fill(SUBTLE).stroke(Stroke::new(1.0, FILO)).corner_radius(8).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr!("{i}  Da GitHub", i = ic::GITHUB_LOGO)).font(fs(14.0)).color(FG));
                if in_corso {
                    ui.spinner();
                }
                if let Some(u) = self.gh_utente.clone() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(bottone(ic::SIGN_OUT, tr!("Scollega"))).on_hover_text(tr!("Cancella il token da questo computer")).clicked() {
                            github::togli_token(&self.dir);
                            self.gh_utente = None;
                            self.gh_repo.clear();
                            msg = Some((true, tr!("GitHub scollegato").into()));
                        }
                        ui.label(RichText::new(tr!("Collegato come {u}", u = u)).font(f(13.0)).color(SUCCESS));
                    });
                }
            });
            match self.gh_utente.clone() {
                None => {
                    ui.label(RichText::new(tr!("Collega il tuo account per scegliere i repository, anche privati. Radar legge solo il lockfile, senza clonare niente.")).font(f(13.0)).color(MUTED));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!in_corso, bottone_primario(&tr!("{i}  Collega con GitHub CLI", i = ic::TERMINAL_WINDOW))).on_hover_text(tr!("Usa l'accesso di \"gh auth login\", se hai la GitHub CLI")).clicked() {
                            self.lavora_github(&ctx, || match github::da_cli() {
                                Some(t) => collega(t),
                                None => EsitoGithub::Errore(tr!("La GitHub CLI non c'è o non è collegata: lancia \"gh auth login\", oppure incolla un token qui sotto").into()),
                            });
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let largo = ui.available_width() - 120.0;
                        ui.add(campo(&mut self.gh_token_txt, tr!("oppure incolla un token (github_pat_…)"), largo).password(true));
                        if ui.add_enabled(!in_corso && !self.gh_token_txt.trim().is_empty(), bottone(ic::PLUG, tr!("Collega"))).clicked() {
                            let t = std::mem::take(&mut self.gh_token_txt);
                            self.lavora_github(&ctx, move || collega(t.trim().to_string()));
                        }
                    });
                    ui.hyperlink_to(
                        RichText::new(tr!("Crea un token in sola lettura (permesso Contents: Read-only)")).font(f(12.5)).color(ACCENT),
                        "https://github.com/settings/personal-access-tokens/new",
                    );
                }
                Some(_) => {
                    ui.label(RichText::new(tr!("Spunta i repository da tenere d'occhio: Radar trova da solo il lockfile.")).font(f(13.0)).color(MUTED));
                    ui.add_space(10.0);
                    let testo = if self.gh_repo.is_empty() { tr!("Mostra i miei repository") } else { tr!("Ricarica l'elenco") };
                    let icona = if self.gh_repo.is_empty() { ic::LIST } else { ic::ARROWS_CLOCKWISE };
                    if ui.add_enabled(!in_corso, bottone(icona, testo)).clicked() {
                        if let Some(t) = github::token(&self.dir) {
                            self.lavora_github(&ctx, move || match github::repository(&t) {
                                Ok(r) => EsitoGithub::Repo(r),
                                Err(e) => EsitoGithub::Errore(e),
                            });
                        }
                    }
                }
            }
        });

        // L'elenco dei repository, a tutta larghezza: una riga per repository come le notizie, niente scorrimento dentro lo scorrimento.
        if self.gh_utente.is_some() && !self.gh_repo.is_empty() {
            ui.add_space(14.0);
            let seguiti: HashSet<String> = cfg.dipendenze.iter().filter(|d| !d.github.is_empty()).map(|d| d.github.clone()).collect();
            ui.horizontal(|ui| {
                ui.add(campo(&mut self.gh_filtro, tr!("Cerca per nome, linguaggio o descrizione"), (ui.available_width() - 330.0).max(200.0)));
                ui.add_space(8.0);
                if let Some(i) = scelta(ui, Some(self.gh_vista as usize), &[tr!("Tutti"), tr!("Seguiti"), tr!("Privati"), tr!("Pubblici")]) {
                    self.gh_vista = i as u8;
                    self.gh_mostra = REPO_PAGINA;
                }
            });
            ui.add_space(10.0);
            let filtro = self.gh_filtro.trim().to_lowercase();
            let visibili: Vec<&github::Repo> = self
                .gh_repo
                .iter()
                .filter(|r| filtro.is_empty() || r.nome.to_lowercase().contains(&filtro) || r.linguaggio.to_lowercase().contains(&filtro) || r.descrizione.to_lowercase().contains(&filtro))
                .filter(|r| match self.gh_vista {
                    1 => seguiti.contains(&r.nome),
                    2 => r.privato,
                    3 => !r.privato,
                    _ => true,
                })
                .collect();
            let mut cambia: Option<(github::Repo, bool)> = None;
            let in_prova = self.gh_in_prova.clone();
            let mut altri = false;
            gruppo(ui, tr!("Repository"), visibili.len(), None, |ui| {
                if visibili.is_empty() {
                    riga_altro_testo(ui, tr!("Nessun repository con questi filtri."));
                }
                for r in visibili.iter().take(self.gh_mostra) {
                    let seguito = seguiti.contains(&r.nome);
                    if riga_repo(ui, r, seguito, in_prova.as_deref() == Some(r.nome.as_str())) {
                        cambia = Some(((*r).clone(), !seguito));
                    }
                }
                if visibili.len() > self.gh_mostra {
                    altri = riga_altro(ui, &tr!("Mostra altri {n}", n = visibili.len() - self.gh_mostra), false);
                }
            });
            if altri {
                self.gh_mostra += REPO_PAGINA;
            }
            match cambia {
                Some((r, false)) => {
                    cfg.dipendenze.retain(|d| d.github != r.nome);
                    msg = Some((true, tr!("Tolto il progetto \"{nome}\"", nome = r.nome)));
                    cambiato = true;
                }
                Some((r, true)) if !in_corso => {
                    if let Some(t) = github::token(&self.dir) {
                        self.gh_in_prova = Some(r.nome.clone());
                        self.lavora_github(&ctx, move || match github::trova_lockfile(&t, &r.nome, &r.ramo) {
                            Ok(file) => EsitoGithub::Aggiunto(Dip { nome: r.nome.rsplit('/').next().unwrap_or(&r.nome).to_string(), lockfile: file, github: r.nome.clone(), ramo: String::new() }),
                            Err(e) => EsitoGithub::Errore(e),
                        });
                    }
                }
                _ => {}
            }
        }

        // Mod: cartelle in mod/ con un mod.toml; si accendono una per una
        titolo_sezione(ui, ic::PUZZLE_PIECE, tr!("Mod"), tr!("Aggiungono segnali che alzano il livello, pacchetti di fonti e parole, e comandi da eseguire quando arrivano notizie. Ognuna è una cartella dentro mod/, con un mod.toml. Partono spente. Come farne una: AGENTS.md su GitHub."));
        if self.mod_trovate.is_none() {
            self.mod_trovate = Some(moduli::trova(&self.dir)); // si rilegge entrando in Impostazioni o con Ricarica, non a ogni fotogramma
        }
        let (mods, errori_mod) = self.mod_trovate.clone().unwrap_or_default();
        let mut commuta: Option<String> = None;
        let mut pacchetto: Option<usize> = None;
        if mods.is_empty() {
            vuoto(ui, ic::PUZZLE_PIECE, tr!("Nessuna mod."), &tr!("Copia la cartella di una mod in {dir} e premi Ricarica.", dir = self.dir.join("mod").display()));
        } else {
            gruppo(ui, tr!("Mod installate"), mods.len(), None, |ui| {
                for (i, m) in mods.iter().enumerate() {
                    let (tocca, aggiungi) = riga_mod(ui, m, cfg.mod_accese.contains(&m.id));
                    if tocca {
                        commuta = Some(m.id.clone());
                    }
                    if aggiungi {
                        pacchetto = Some(i);
                    }
                }
            });
        }
        if let Some(id) = commuta {
            let nome = mods.iter().find(|m| m.id == id).map(|m| m.nome.clone()).unwrap_or_default();
            if cfg.mod_accese.contains(&id) {
                cfg.mod_accese.retain(|x| *x != id);
                msg = Some((true, tr!("{m} spenta", m = nome)));
            } else {
                cfg.mod_accese.push(id);
                msg = Some((true, tr!("{m} accesa: vale dal prossimo controllo", m = nome)));
            }
            cambiato = true;
        }
        if let Some(i) = pacchetto {
            let m = &mods[i];
            let (nf, np) = unisci(&mut cfg, m.fonti.clone(), m.parole.clone());
            msg = Some((true, esito_import(nf, np)));
            self.parole_txt = cfg.parole.join(", ");
            cambiato = nf + np > 0;
            leggi_subito = nf > 0;
        }
        for e in errori_mod.iter().chain(&self.st.errori_mod) {
            ui.add_space(6.0);
            ui.label(RichText::new(tr!("{i}  {e}", i = ic::WARNING, e = e)).font(f(13.0)).color(DANGER));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.add(bottone(ic::FOLDER_OPEN, tr!("Apri la cartella delle mod"))).clicked() {
                let cartella = self.dir.join("mod");
                let _ = fs::create_dir_all(&cartella);
                let _ = std::process::Command::new(if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(&cartella).spawn();
            }
            if ui.add(bottone(ic::ARROWS_CLOCKWISE, tr!("Ricarica"))).clicked() {
                self.mod_trovate = None;
            }
        });

        // Condividi
        titolo_sezione(ui, ic::SHARE_NETWORK, tr!("Condividi la configurazione"), tr!("Fonti e parole in un file JSON da passare a qualcuno. Il webhook e i progetti restano qui. Per importare trascina un file .json (o un fonti.toml) sulla finestra, oppure incollalo sotto."));
        ui.horizontal(|ui| {
            if ui.add(bottone(ic::DOWNLOAD_SIMPLE, tr!("Esporta in un file"))).clicked() {
                let cartella = env::var("USERPROFILE").or_else(|_| env::var("HOME")).map(|h| Path::new(&h).join("Downloads")).ok().filter(|d| d.is_dir()).unwrap_or_else(|| self.dir.clone());
                let file = cartella.join("radar-fonti.json");
                match fs::write(&file, esporta(&cfg)) {
                    Ok(()) => {
                        msg = Some((true, tr!("Salvato {file}", file = file.display())));
                        #[cfg(windows)]
                        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn();
                    }
                    Err(e) => msg = Some((false, tr!("Non riesco a scrivere {file}: {e}", file = file.display(), e = e))),
                }
            }
            if ui.add(bottone(ic::COPY, tr!("Copia"))).on_hover_text(tr!("Copia il JSON negli appunti, da incollare in una chat")).clicked() {
                ctx.copy_text(esporta(&cfg));
                msg = Some((true, tr!("Configurazione copiata").into()));
            }
        });
        ui.add_space(10.0);
        ui.add(egui::TextEdit::multiline(&mut self.importa_txt).font(fm(12.5)).hint_text(tr!("Incolla qui il JSON ricevuto")).desired_rows(2).desired_width(f32::INFINITY).margin(Margin::symmetric(12, 10)));
        ui.add_space(8.0);
        if ui.add_enabled(!self.importa_txt.trim().is_empty(), bottone(ic::DOWNLOAD_SIMPLE, tr!("Importa"))).clicked() {
            match importa(&mut cfg, &self.importa_txt) {
                Ok((nf, np)) => {
                    msg = Some((true, esito_import(nf, np)));
                    self.importa_txt.clear();
                    self.parole_txt = cfg.parole.join(", ");
                    cambiato = nf + np > 0;
                    leggi_subito = nf > 0;
                }
                Err(e) => msg = Some((false, tr!("Non importato: {e}", e = e))),
            }
        }

        // Dati
        titolo_sezione(ui, ic::HARD_DRIVES, tr!("Dove stanno i dati"), tr!("fonti.toml si può anche scrivere a mano; stato.json tiene le notizie degli ultimi 30 giorni."));
        ui.add(egui::Label::new(RichText::new(self.dir.display().to_string()).font(fm(12.5)).color(MUTED)).truncate());
        ui.add_space(6.0);
        if ui.add(bottone(ic::FOLDER_OPEN, tr!("Apri la cartella"))).clicked() {
            let _ = std::process::Command::new(if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(&self.dir).spawn();
        }

        if cambiato {
            match salva_config(&self.dir, &cfg) {
                Ok(()) => {
                    moduli::imposta(&self.dir, &cfg.mod_accese);
                    riclassifica(&cfg, &mut self.st);
                    self.salva();
                    self.cfg = Ok(cfg);
                }
                Err(e) => msg = Some((false, tr!("Non riesco a salvare: {e}", e = e))),
            }
            if leggi_subito {
                self.avvia(&ctx);
            }
        }
        match msg {
            Some((true, t)) => self.avvisa(&ctx, t),
            Some((false, t)) => self.sbaglio(&ctx, t),
            None => {}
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

/// Curva che parte svelta e rallenta alla fine (ease-out cubica).
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Colore a metà strada tra a e b (t da 0 a 1).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Il logo: due cerchi, la lancetta con la scia e, da fermo, l'arco del tempo che manca al prossimo controllo.
fn logo(p: &egui::Painter, c: Pos2, giro: Option<f32>, fatto: Option<f32>) {
    p.circle_stroke(c, 9.0, Stroke::new(1.2, ACCENT.gamma_multiply(0.45)));
    p.circle_stroke(c, 4.5, Stroke::new(1.0, ACCENT.gamma_multiply(0.30)));
    let a = giro.unwrap_or(-0.75);
    for i in 1..12 {
        let ai = a - i as f32 * 0.075;
        p.line_segment([c, c + vec2(ai.cos(), ai.sin()) * 8.5], Stroke::new(1.3, ACCENT.gamma_multiply(0.38 * (1.0 - i as f32 / 12.0))));
    }
    p.line_segment([c, c + vec2(a.cos(), a.sin()) * 9.0], Stroke::new(1.6, ACCENT));
    p.circle_filled(c, 1.8, ACCENT);
    if let (None, Some(fatto)) = (giro, fatto) {
        let n = (fatto * 48.0).ceil() as usize;
        let punti: Vec<Pos2> = (0..=n).map(|i| {
            let ai = -std::f32::consts::FRAC_PI_2 + i as f32 / 48.0 * std::f32::consts::TAU;
            c + vec2(ai.cos(), ai.sin()) * 12.5
        }).collect();
        if punti.len() > 1 {
            p.add(Shape::line(punti, Stroke::new(1.2, ACCENT.gamma_multiply(0.35))));
        }
    }
}

/// Riduci (0), ingrandisci o ripristina (1), chiudi (2): segni sottili da 10 px, chiudi diventa rosso al passaggio.
fn controllo(ui: &mut egui::Ui, r: Rect, quale: u8, pieno: bool, aiuto: &str) -> bool {
    let id = Id::new(("finestra", quale));
    let resp = ui.interact(r, id, Sense::click()).on_hover_text(aiuto);
    let t = ui.ctx().animate_bool_with_time(id, resp.hovered(), HOVER);
    let p = ui.painter();
    let fondo = if quale == 2 { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { OVERLAY };
    p.rect_filled(r, 0, fondo.gamma_multiply(t));
    let c = r.center().round() + vec2(0.5, 0.5); // a metà pixel: linee da 1 px nitide
    let s = Stroke::new(1.0, if quale == 2 { mix(MUTED, Color32::WHITE, t) } else { mix(MUTED, FG, t) });
    match quale {
        0 => {
            p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], s);
        }
        1 if pieno => {
            p.rect_stroke(Rect::from_min_size(c + vec2(-5.0, -3.0), vec2(8.0, 8.0)), 1, s, StrokeKind::Middle);
            p.line_segment([c + vec2(-3.0, -5.0), c + vec2(5.0, -5.0)], s);
            p.line_segment([c + vec2(5.0, -5.0), c + vec2(5.0, 3.0)], s);
        }
        1 => {
            p.rect_stroke(Rect::from_min_size(c + vec2(-5.0, -5.0), vec2(10.0, 10.0)), 1, s, StrokeKind::Middle);
        }
        _ => {
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
            p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s);
        }
    }
    resp.clicked()
}

/// Bottone fatto solo di un'icona, con fondo che si accende al passaggio e il suggerimento.
fn bottone_icona(ui: &mut egui::Ui, id: Id, r: Rect, icona: &str, colore: Color32, aiuto: &str) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(aiuto);
    let t = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered(), HOVER);
    let p = ui.painter();
    if t > 0.0 {
        p.rect_filled(r, 6, OVERLAY.gamma_multiply(t));
    }
    p.text(r.center(), Align2::CENTER_CENTER, icona, f(16.0), mix(colore, FG, t));
    resp
}

/// Un tasto da premere, disegnato come un tasto: allineato a destra di `destra`.
fn tasto(p: &egui::Painter, destra: Pos2, testo: &str) {
    let g = p.layout_no_wrap(testo.to_string(), fm(11.0), MUTED);
    let r = Rect::from_min_size(pos2(destra.x - g.size().x - 10.0, destra.y - 9.0), vec2(g.size().x + 10.0, 18.0));
    p.rect_filled(r, 4, OVERLAY);
    p.rect_stroke(r, 4, Stroke::new(1.0, BORDO), StrokeKind::Inside);
    p.galley(pos2(r.left() + 5.0, r.center().y - g.size().y / 2.0), g, MUTED);
}

fn etichetta_menu(ui: &mut egui::Ui, testo: &str) {
    ui.add_space(14.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, testo, fs(11.5), SPENTO);
}

/// Bordi della finestra senza cornice: 5 px per ridimensionare, più un filo che la stacca dal desktop.
fn bordi(ctx: &egui::Context) {
    use egui::viewport::ResizeDirection as D;
    let r = ctx.screen_rect();
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("cornice"))).rect_stroke(r, 0, Stroke::new(1.0, FILO), StrokeKind::Inside);
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(q) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 5.0;
    let (o, e, n, s) = (q.x < r.left() + m, q.x > r.right() - m, q.y < r.top() + m, q.y > r.bottom() - m);
    let (dir, cursore) = match (n, s, o, e) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (D::NorthEast, egui::CursorIcon::ResizeNorthEast),
        (_, true, true, _) => (D::SouthWest, egui::CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeSouthEast),
        (true, ..) => (D::North, egui::CursorIcon::ResizeVertical),
        (_, true, ..) => (D::South, egui::CursorIcon::ResizeVertical),
        (_, _, true, _) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, _, _, true) => (D::East, egui::CursorIcon::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(cursore);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

/// Icona di stato disegnata, come quelle di GitHub: anello con il punto = da sistemare, anello vuoto = normale.
fn icona(p: &egui::Painter, c: Pos2, colore: Color32, punto: bool) {
    p.circle_stroke(c, 6.5, Stroke::new(1.6, colore));
    if punto {
        p.circle_filled(c, 2.2, colore);
    }
}

/// Voce del menu: icona, nome, contatore. Il fondo della voce attiva lo disegna menu(), che lo fa scivolare.
fn voce_menu(ui: &mut egui::Ui, attiva: bool, icona: &str, testo: &str, n: usize, rosso: bool) -> (bool, Rect) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(r.id, r.hovered() && !attiva, HOVER);
    let a = ui.ctx().animate_bool_with_time(r.id.with("a"), attiva, CAMBIO);
    let p = ui.painter();
    if h > 0.0 {
        p.rect_filled(rect, 6, SUBTLE.gamma_multiply(h));
    }
    let colore_icona = if rosso && n > 0 { DANGER } else { mix(mix(SPENTO, MUTED, h), FG, a) };
    p.text(pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icona, f(16.0), colore_icona);
    let g = una_riga(ui, LayoutJob::single_section(testo.to_string(), tf(if attiva { fs(13.5) } else { f(13.5) }, mix(mix(MUTED, FG, h), FG, a))), rect.width() - 76.0);
    p.galley(pos2(rect.left() + 36.0, rect.center().y - g.size().y / 2.0), g, FG);
    if n > 0 {
        let (fondo, colore) = if rosso { (DANGER.gamma_multiply(0.16), DANGER) } else { (Color32::TRANSPARENT, MUTED) };
        let t = ui.fonts(|fo| fo.layout_no_wrap(conta_breve(n), fs(11.5), colore));
        let pill = Rect::from_min_size(pos2(rect.right() - 8.0 - t.size().x - 12.0, rect.center().y - 9.0), vec2(t.size().x + 12.0, 18.0));
        p.rect_filled(pill, 9, fondo);
        p.galley(pos2(pill.left() + 6.0, pill.center().y - t.size().y / 2.0), t, colore);
    }
    (r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), rect)
}

fn conta_breve(n: usize) -> String {
    if n >= 1000 { format!("{},{}k", n / 1000, (n % 1000) / 100) } else { n.to_string() }
}

/// Interruttore a due posizioni. `true` = prima voce.
fn segmento(ui: &mut egui::Ui, valore: &mut bool, voci: [&str; 2]) {
    if let Some(i) = scelta(ui, Some(if *valore { 0 } else { 1 }), &voci) {
        *valore = i == 0;
    }
}

/// Bottoni uniti, uno solo acceso; il fondo acceso scivola sulla voce scelta. Torna la voce cliccata.
fn scelta(ui: &mut egui::Ui, attuale: Option<usize>, voci: &[&str]) -> Option<usize> {
    let mut cliccata = None;
    egui::Frame::new().stroke(Stroke::new(1.0, BORDO)).corner_radius(7).fill(INSET).inner_margin(2).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            let fondo = ui.painter().add(Shape::Noop);
            let mut acceso = None;
            for (i, t) in voci.iter().enumerate() {
                let sel = attuale == Some(i);
                let g = ui.fonts(|fo| fo.layout_no_wrap(t.to_string(), if sel { fs(13.0) } else { f(13.0) }, if sel { FG } else { MUTED }));
                let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 28.0), Sense::click());
                if sel {
                    acceso = Some(rect);
                }
                let h = ui.ctx().animate_bool_with_time(r.id, r.hovered() && !sel, HOVER);
                if h > 0.0 {
                    ui.painter().rect_filled(rect, 5, SUBTLE.gamma_multiply(h));
                }
                ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, FG);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    cliccata = Some(i);
                }
            }
            if let Some(r) = acceso {
                let id = Id::new(("scelta", voci.join("|"))); // per voci, non per posto: due selettori nella stessa pagina non si rubano l'animazione
                let x = ui.ctx().animate_value_with_time(id.with("x"), r.left(), CAMBIO);
                let w = ui.ctx().animate_value_with_time(id.with("w"), r.width(), CAMBIO);
                ui.painter().set(fondo, Shape::rect_filled(Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())), 5, OVERLAY));
            }
        });
    });
    cliccata
}

/// Riquadro con intestazione. Torna true se si clicca l'azione a destra.
fn gruppo(ui: &mut egui::Ui, titolo: &str, n: usize, azione: Option<(&str, &str)>, contenuto: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut cliccato = false;
    egui::Frame::new().stroke(Stroke::new(1.0, FILO)).corner_radius(8).fill(CANVAS).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, SUBTLE);
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
        let mut job = LayoutJob::default();
        job.append(titolo, 0.0, tf(fs(13.5), FG));
        job.append(&format!("   {}", conta_breve(n)), 0.0, tf(f(12.5), SPENTO));
        let g = una_riga(ui, job, rect.width() - 260.0);
        p.galley(pos2(rect.left() + 16.0, rect.center().y - g.size().y / 2.0), g, FG);
        if let Some((icona, a)) = azione {
            let g = ui.fonts(|fo| fo.layout_no_wrap(format!("{icona}  {a}"), f(12.5), MUTED));
            let zona = Rect::from_min_size(pos2(rect.right() - g.size().x - 28.0, rect.center().y - 13.0), vec2(g.size().x + 16.0, 26.0));
            let r = ui.interact(zona, ui.id().with(("azione", titolo)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), HOVER);
            let p = ui.painter();
            p.rect_filled(zona, 6, OVERLAY.gamma_multiply(h));
            p.galley(pos2(zona.left() + 8.0, zona.center().y - g.size().y / 2.0), g.clone(), mix(MUTED, FG, h));
            cliccato = r.clicked();
        }
        contenuto(ui);
    });
    cliccato
}

/// Riga da 56 px: icona, fonte e parole sopra, titolo sotto, testo a destra.
/// Al passaggio del mouse a destra compare `azione_hover`. Torna la risposta e se il puntatore è sulla zona di destra.
#[allow(clippy::too_many_arguments)]
fn riga(ui: &mut egui::Ui, meta: &str, parole: &[String], titolo: &str, letta: bool, colore: Color32, punto: bool, nuova: bool, destra: &str, azione_hover: &str) -> (egui::Response, bool) {
    let largo = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(vec2(largo, ALTEZZA), Sense::click());
    let p = ui.painter_at(rect);
    let hover = r.hovered();
    let h = ui.ctx().animate_bool_with_time(r.id, hover, HOVER);
    if h > 0.0 {
        p.rect_filled(rect, 0, SUBTLE.gamma_multiply(h));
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
    let g = una_riga(ui, LayoutJob::single_section(titolo.to_string(), tf(if letta { f(14.5) } else { fs(14.5) }, if letta { MUTED } else { FG })), largo_testo);
    p.galley(pos2(x, rect.top() + 28.0), g, FG);

    let (t, c) = if hover && !azione_hover.is_empty() { (azione_hover, ACCENT) } else { (destra, MUTED) };
    p.text(pos2(rect.right() - 16.0, cy), Align2::RIGHT_CENTER, t, f(12.5), c);
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let sulla_destra = r.interact_pointer_pos().is_some_and(|q| q.x > rect.right() - zona_destra);
    (r, sulla_destra)
}

/// Una notizia: livello, fonte e motivo in alto, titolo, riassunto di due righe. Si legge senza aprirla.
/// Clic sulla riga: apre l'articolo e la segna letta. Al passaggio compaiono le azioni a icona; tasto destro: menu.
/// La notizia scelta con J e K ha il bordo blu; la riga si fa vedere da sola se esce dallo schermo.
fn riga_post(ui: &mut egui::Ui, chiave: &str, v: &Voce, mostra_sezione: bool) -> Option<Azione> {
    let ctx = ui.ctx().clone();
    let (sel, scorri) = ctx.data(|d| (d.get_temp::<Option<String>>(Id::new("sel")).flatten(), d.get_temp::<bool>(Id::new("scorri")).unwrap_or(false)));
    let scelta = sel.as_deref() == Some(chiave);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(Id::new("ordine")).push(chiave.to_string()));
    let id = Id::new(("riga", chiave));
    let tl = ctx.animate_bool_with_time(id.with("letta"), v.letto, CAMBIO);

    let largo = ui.available_width();
    let x0 = 54.0;
    let testo_largo = largo - x0 - 32.0;
    let colore = match v.prio {
        0 => DANGER,
        1 => ATTENTION,
        _ => mix(MUTED, SPENTO, tl),
    };
    let importante = v.prio <= 1 && !v.rumore;

    // Il livello scritto, non solo il colore: "URGENTE" e "IMPORTANTE" si leggono anche di sfuggita.
    let mut meta = LayoutJob::default();
    if importante {
        let t = format!(" {} ", if v.prio == 0 { tr!("URGENTE") } else { tr!("IMPORTANTE") });
        meta.append(&t, 0.0, TextFormat { background: colore.gamma_multiply(0.18), ..tf(fs(11.0), colore) });
        meta.append("  ", 0.0, tf(f(12.5), MUTED));
    }
    meta.append(&v.fonte, 0.0, tf(fs(12.5), mix(MUTED, SPENTO, tl)));
    if mostra_sezione {
        meta.append(&format!("  ·  {}", v.area), 0.0, tf(f(12.5), SPENTO));
    }
    for w in &v.tocca {
        meta.append("   ", 0.0, tf(f(12.5), MUTED));
        meta.append(w, 0.0, tf(fm(12.0), ACCENT));
    }
    for s in &v.segnali {
        meta.append("   ", 0.0, tf(f(12.5), MUTED));
        meta.append(&tr_segnale(s), 0.0, tf(f(12.5), if importante { colore } else { MUTED }));
    }
    let meta = una_riga(ui, meta, testo_largo - 130.0);
    let titolo = una_riga(ui, LayoutJob::single_section(v.titolo.clone(), tf(if tl > 0.5 { f(15.0) } else { fs(15.0) }, mix(FG, MUTED, tl))), testo_largo);
    let riassunto = estratto(v).map(|e| {
        let mut job = LayoutJob::single_section(e, tf(f(13.5), mix(MUTED, SPENTO, tl)));
        job.wrap = TextWrapping { max_width: testo_largo, max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
        ui.fonts(|fo| fo.layout_job(job))
    });

    let (y_meta, y_titolo) = (14.0, 33.0);
    let y_riassunto = y_titolo + titolo.size().y + 3.0;
    let alto = riassunto.as_ref().map_or(y_titolo + titolo.size().y, |g| y_riassunto + g.size().y) + 14.0;
    let (rect, _) = ui.allocate_exact_size(vec2(largo, alto), Sense::hover());
    let r = ui.interact(rect, id, Sense::click());
    // Il passaggio vale anche sopra i bottoni della riga, che altrimenti la "spegnerebbero".
    let dentro = ui.rect_contains_pointer(rect);
    let th = ctx.animate_bool_with_time(id.with("h"), dentro, HOVER);
    let ts = ctx.animate_bool_with_time(id.with("s"), scelta, HOVER);
    if scelta && scorri {
        ui.scroll_to_rect(rect, None);
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0, SUBTLE.gamma_multiply(th.max(ts)));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    if ts > 0.0 {
        p.rect_stroke(rect.shrink(1.0), 4, Stroke::new(1.0, ACCENT.gamma_multiply(0.7 * ts)), StrokeKind::Inside);
    }
    if importante {
        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0, colore);
    }
    let cy = rect.top() + y_titolo + titolo.size().y / 2.0;
    if tl < 1.0 {
        p.circle_filled(pos2(rect.left() + 15.0, cy), 3.5, ACCENT.gamma_multiply(1.0 - tl));
    }
    icona(&p, pos2(rect.left() + 34.0, cy), colore, v.prio <= 1);
    p.galley(pos2(rect.left() + x0, rect.top() + y_meta), meta, MUTED);
    p.galley(pos2(rect.left() + x0, rect.top() + y_titolo), titolo, FG);
    if let Some(g) = riassunto {
        p.galley(pos2(rect.left() + x0, rect.top() + y_riassunto), g, MUTED);
    }

    // A destra, sulla riga della fonte: quando; al passaggio lascia il posto a tre azioni.
    let cy_meta = rect.top() + y_meta + 8.0;
    let g = ui.fonts(|fo| fo.layout_no_wrap(quando(v), f(12.5), SPENTO.gamma_multiply(1.0 - th)));
    p.galley(pos2(rect.right() - 16.0 - g.size().x, cy_meta - g.size().y / 2.0), g, SPENTO);
    let mut azione = None;
    // "Meno notizie così": il menu resta aperto anche quando il mouse esce dalla riga per sceglierci dentro.
    let menu_id = id.with("meno");
    let menu_aperto = ctx.memory(|m| m.is_popup_open(menu_id));
    let zona_meno = Rect::from_center_size(pos2(rect.right() - 12.0 - 3.0 * 30.0 - 14.0, cy_meta), vec2(28.0, 26.0));
    if th > 0.01 || menu_aperto {
        let bottoni = [
            (ic::ARROW_SQUARE_OUT, tr!("Apri  (Invio)"), 0u8),
            (ic::LINK_SIMPLE, tr!("Copia il link  (C)"), 1),
            (if v.letto { ic::ENVELOPE_SIMPLE } else { ic::CHECK }, if v.letto { tr!("Segna da leggere  (E)") } else { tr!("Segna come letta  (E)") }, 2),
            (ic::BELL_SLASH, tr!("Meno notizie così"), 3),
        ];
        let mut x = rect.right() - 12.0;
        let mut ui_b = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui_b.multiply_opacity(th.max(if menu_aperto { 1.0 } else { 0.0 }));
        for (icona, aiuto, quale) in bottoni {
            let b = Rect::from_center_size(pos2(x - 14.0, cy_meta + (1.0 - th) * 4.0), vec2(28.0, 26.0));
            let resp = bottone_icona(&mut ui_b, id.with(("b", quale)), b, icona, MUTED, aiuto);
            if resp.clicked() {
                match quale {
                    0 => azione = Some(Azione::Apri(chiave.to_string())),
                    1 => azione = Some(Azione::Copia(v.link.clone(), tr!("Link copiato").into())),
                    2 => azione = Some(Azione::Letto(chiave.to_string(), !v.letto)),
                    _ => ctx.memory_mut(|m| m.toggle_popup(menu_id)),
                }
            }
            x -= 30.0;
        }
        let ancora = ui.interact(zona_meno, menu_id.with("ancora"), Sense::hover());
        egui::popup::popup_below_widget(ui, menu_id, &ancora, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(260.0);
            ui.label(RichText::new(tr!("Meno notizie così")).font(fs(12.5)).color(MUTED));
            ui.add_space(4.0);
            for w in &v.tocca {
                if ui.button(tr!("{i}  Togli la parola \"{p}\"", i = ic::TAG, p = w)).clicked() {
                    azione = Some(Azione::TogliParola(w.clone()));
                }
            }
            if v.tocca.is_empty() && ui.button(tr!("{i}  Da {f} solo notizie con le mie parole", i = ic::FUNNEL, f = v.fonte)).clicked() {
                azione = Some(Azione::SoloParole(v.fonte.clone()));
            }
            if ui.button(tr!("{i}  Metti in pausa {f}", i = ic::PAUSE, f = v.fonte)).clicked() {
                azione = Some(Azione::Pausa(v.fonte.clone()));
            }
        });
    }

    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if azione.is_none() && r.clicked() {
        azione = Some(Azione::Apri(chiave.to_string()));
    }
    r.context_menu(|ui| {
        if ui.button(tr!("{i}  Apri", i = ic::ARROW_SQUARE_OUT)).clicked() {
            azione = Some(Azione::Apri(chiave.to_string()));
            ui.close_menu();
        }
        if ui.button(if v.letto { tr!("{i}  Segna da leggere", i = ic::ENVELOPE_SIMPLE) } else { tr!("{i}  Segna come letta", i = ic::CHECK) }).clicked() {
            azione = Some(Azione::Letto(chiave.to_string(), !v.letto));
            ui.close_menu();
        }
        if ui.button(tr!("{i}  Copia il link", i = ic::LINK_SIMPLE)).clicked() {
            azione = Some(Azione::Copia(v.link.clone(), tr!("Link copiato").into()));
            ui.close_menu();
        }
    });
    azione
}

/// Riga che apre o chiude qualcosa sul posto ("Altre 20 da Cloudflare changelog").
fn riga_altro(ui: &mut egui::Ui, testo: &str, aperta: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), HOVER);
    let p = ui.painter();
    p.rect_filled(rect, 0, SUBTLE.gamma_multiply(h));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    p.text(pos2(rect.left() + 34.0, rect.center().y), Align2::CENTER_CENTER, if aperta { ic::CARET_UP } else { ic::CARET_DOWN }, f(14.0), mix(MUTED, ACCENT, h));
    p.text(pos2(rect.left() + 54.0, rect.center().y), Align2::LEFT_CENTER, testo, f(13.0), mix(MUTED, ACCENT, h));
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
        let testo = if *n == 1 { tr!("Un'altra da {fonte}", fonte = fonte) } else { tr!("Altre {n} da {fonte}", n = n, fonte = fonte) };
        if riga_altro(ui, &testo, false) {
            apri = Some(format!("{gruppo_id}|{fonte}"));
        }
    }
    for fonte in viste.keys().filter(|fo| aperti.contains(&format!("{gruppo_id}|{fo}"))) {
        if riga_altro(ui, &tr!("Mostra meno da {fonte}", fonte = fonte), true) {
            apri = Some(format!("{gruppo_id}|{fonte}"));
        }
    }
    (azioni, apri)
}

fn riga_altro_testo(ui: &mut egui::Ui, testo: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    ui.painter().text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, testo, f(13.5), MUTED);
}

/// Stato vuoto: icona grande e spenta, una frase che dice cosa succede, un'altra che dice cosa fare.
fn vuoto(ui: &mut egui::Ui, icona: &str, titolo: &str, testo: &str) {
    egui::Frame::new().stroke(Stroke::new(1.0, FILO)).corner_radius(8).inner_margin(Margin::symmetric(32, 44)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icona).font(f(30.0)).color(SPENTO));
            ui.add_space(8.0);
            ui.label(RichText::new(titolo).font(fs(16.0)).color(FG));
            ui.add_space(2.0);
            ui.label(RichText::new(testo).font(f(13.5)).color(MUTED));
        });
    });
}

fn bottone_primario(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t.to_string()).font(fs(13.5)).color(Color32::WHITE)).fill(VERDE_BOTTONE).stroke(Stroke::new(1.0, Color32::from_rgb(0x2e, 0xa0, 0x43)))
}

/// Risultato di un lavoro con GitHub fatto in un thread.
enum EsitoGithub {
    Collegato(String, String),
    Utente(String),
    Repo(Vec<github::Repo>),
    Aggiunto(Dip),
    Errore(String),
}

/// Prova il token chiedendo a GitHub chi sei: se risponde, è buono.
fn collega(token: String) -> EsitoGithub {
    match github::utente(&token) {
        Ok(u) => EsitoGithub::Collegato(token, u),
        Err(e) => EsitoGithub::Errore(e),
    }
}

/// Aggiunge un progetto sul computer da una cartella o dal lockfile. Torna il nome, o perché non si può.
fn aggiungi_locale(cfg: &mut Config, percorso: &str) -> Result<String, String> {
    let file = lockfile_locale(percorso).ok_or_else(|| tr!("In {p} non c'è un package-lock.json o pnpm-lock.yaml", p = percorso.trim()))?;
    if cfg.dipendenze.iter().any(|d| d.github.is_empty() && d.lockfile == file) {
        return Err(tr!("Questo progetto c'è già").into());
    }
    let cartella = Path::new(&file).parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| file.clone());
    cfg.dipendenze.push(Dip { nome: cartella.clone(), lockfile: file, github: String::new(), ramo: String::new() });
    Ok(cartella)
}

/// "Aggiunte 3 fonti e 5 parole", o che non c'era niente di nuovo.
fn esito_import(fonti: usize, parole: usize) -> String {
    let f = match fonti {
        0 => None,
        1 => Some(tr!("1 fonte").to_string()),
        n => Some(tr!("{n} fonti", n = n)),
    };
    let p = match parole {
        0 => None,
        1 => Some(tr!("1 parola").to_string()),
        n => Some(tr!("{n} parole", n = n)),
    };
    match (f, p) {
        (None, None) => tr!("Niente di nuovo da importare: c'era già tutto").into(),
        (Some(f), None) => tr!("Aggiunte {x}", x = f),
        (None, Some(p)) => tr!("Aggiunte {x}", x = p),
        (Some(f), Some(p)) => tr!("Aggiunte {f} e {p}", f = f, p = p),
    }
}

/// Campo di testo con le misure di Radar.
fn campo<'a>(testo: &'a mut String, suggerimento: &str, largo: f32) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(testo).hint_text(RichText::new(suggerimento).color(SPENTO)).desired_width(largo).margin(Margin::symmetric(10, 7)).font(f(13.5))
}

/// Titolo di una parte delle impostazioni: icona, nome, una frase che dice a cosa serve.
fn titolo_sezione(ui: &mut egui::Ui, icona: &str, titolo: &str, testo: &str) {
    ui.add_space(36.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(icona).font(f(17.0)).color(MUTED));
        ui.label(RichText::new(titolo).font(fs(15.0)).color(FG));
    });
    ui.add_space(2.0);
    ui.label(RichText::new(testo).font(f(13.5)).color(MUTED));
    ui.add_space(12.0);
}

/// Riga di un elenco nelle impostazioni: spia, nome, dettaglio, stato a destra; al passaggio il cestino
/// e, se `pausa` c'è, il bottone per mettere in pausa o riprendere. Torna (cestino cliccato, pausa cliccata).
#[allow(clippy::too_many_arguments)]
fn riga_voce(ui: &mut egui::Ui, id: Id, nome: &str, meta: &str, colore: Color32, stato: &str, errore: Option<&str>, pausa: Option<bool>) -> (bool, bool) {
    let alto = if errore.is_some() { 70.0 } else { 56.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
    let dentro = ui.rect_contains_pointer(rect);
    let h = ui.ctx().animate_bool_with_time(id.with("h"), dentro, HOVER);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0, SUBTLE.gamma_multiply(h));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    p.circle_filled(pos2(rect.left() + 20.0, rect.top() + 18.0), 4.0, colore);
    let largo = rect.width() - 230.0;
    let g = una_riga(ui, LayoutJob::single_section(nome.to_string(), tf(fs(14.0), FG)), largo);
    p.galley(pos2(rect.left() + 36.0, rect.top() + 9.0), g, FG);
    let g = una_riga(ui, LayoutJob::single_section(meta.to_string(), tf(f(12.5), MUTED)), largo);
    p.galley(pos2(rect.left() + 36.0, rect.top() + 30.0), g, MUTED);
    if let Some(e) = errore {
        let g = una_riga(ui, LayoutJob::single_section(e.to_string(), tf(f(12.5), DANGER)), rect.width() - 60.0);
        p.galley(pos2(rect.left() + 36.0, rect.top() + 49.0), g, DANGER);
    }
    let destra = if pausa.is_some() { 86.0 } else { 56.0 };
    let g = ui.fonts(|fo| fo.layout_no_wrap(stato.to_string(), f(12.5), if colore == DANGER || colore == ATTENTION { colore } else { MUTED }));
    p.galley(pos2(rect.right() - destra - g.size().x, rect.top() + 18.0 - g.size().y / 2.0), g, MUTED);
    let (mut via, mut commuta) = (false, false);
    if h > 0.01 {
        let mut ui_b = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui_b.multiply_opacity(h);
        via = bottone_icona(&mut ui_b, id.with("via"), Rect::from_center_size(pos2(rect.right() - 28.0, rect.top() + 18.0), vec2(28.0, 26.0)), ic::TRASH, MUTED, tr!("Rimuovi")).clicked();
        if let Some(ferma) = pausa {
            let (icona, aiuto) = if ferma { (ic::PLAY, tr!("Riprendi")) } else { (ic::PAUSE, tr!("Metti in pausa")) };
            commuta = bottone_icona(&mut ui_b, id.with("pausa"), Rect::from_center_size(pos2(rect.right() - 58.0, rect.top() + 18.0), vec2(28.0, 26.0)), icona, MUTED, aiuto).clicked();
        }
    }
    (via, commuta)
}

/// Il logo del linguaggio (Simple Icons, CC0), bianco: si colora con tint(). None se non c'è.
fn logo_linguaggio(l: &str) -> Option<egui::Image<'static>> {
    macro_rules! svg {
        ($f:literal) => {
            (concat!("bytes://linguaggi/", $f, ".svg"), include_bytes!(concat!("../assets/linguaggi/", $f, ".svg")).as_slice())
        };
    }
    let (uri, byte): (&'static str, &'static [u8]) = match l {
        "TypeScript" => svg!("typescript"),
        "JavaScript" => svg!("javascript"),
        "Rust" => svg!("rust"),
        "Python" => svg!("python"),
        "Go" => svg!("go"),
        "HTML" => svg!("html5"),
        "CSS" => svg!("css3"),
        "SCSS" | "Sass" => svg!("sass"),
        "Vue" => svg!("vuedotjs"),
        "Svelte" => svg!("svelte"),
        "Astro" => svg!("astro"),
        "MDX" => svg!("mdx"),
        "Shell" | "PowerShell" => svg!("gnubash"),
        "PHP" => svg!("php"),
        "Java" => svg!("openjdk"),
        "Kotlin" => svg!("kotlin"),
        "Swift" => svg!("swift"),
        "Dart" => svg!("dart"),
        "C#" => svg!("dotnet"),
        "C++" => svg!("cplusplus"),
        "C" => svg!("c"),
        "Ruby" => svg!("ruby"),
        "Lua" => svg!("lua"),
        "Dockerfile" => svg!("docker"),
        "GDScript" => svg!("godotengine"),
        _ => return None,
    };
    Some(egui::Image::new(egui::ImageSource::Bytes { uri: uri.into(), bytes: egui::load::Bytes::Static(byte) }))
}

/// Il colore che GitHub dà al linguaggio. I colori troppo scuri per il fondo nero si schiariscono.
fn colore_linguaggio(l: &str) -> Color32 {
    let hex = match l {
        "TypeScript" => 0x3178c6,
        "JavaScript" => 0xf1e05a,
        "Rust" => 0xdea584,
        "Python" => 0x3572a5,
        "Go" => 0x00add8,
        "HTML" => 0xe34c26,
        "CSS" => 0x663399,
        "SCSS" => 0xc6538c,
        "Vue" => 0x41b883,
        "Svelte" => 0xff3e00,
        "Astro" => 0xff5a03,
        "MDX" => 0xfcb32c,
        "Shell" | "PowerShell" => 0x89e051,
        "PHP" => 0x4f5d95,
        "Java" => 0xb07219,
        "Kotlin" => 0xa97bff,
        "Swift" => 0xf05138,
        "Dart" => 0x00b4ab,
        "C#" => 0x178600,
        "C++" => 0xf34b7d,
        "C" => 0x555555,
        "Ruby" => 0x701516,
        "Lua" => 0x000080,
        "Dockerfile" => 0x384d54,
        "GDScript" => 0x355570,
        _ => 0x8b949e,
    };
    let c = Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    let luce = (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) / 255.0;
    if luce < 0.35 { mix(c, FG, 0.45) } else { c }
}

/// Un repository nell'elenco di GitHub: casella, proprietario/nome, Pubblico o Privato, descrizione;
/// a destra il linguaggio col suo colore e quando è stato aggiornato. Clic ovunque sulla riga: segui o smetti.
fn riga_repo(ui: &mut egui::Ui, r: &github::Repo, seguito: bool, in_prova: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let id = Id::new(("repo", &r.nome));
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered(), HOVER);
    let s = ui.ctx().animate_bool_with_time(id.with("s"), seguito, CAMBIO);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0, mix(SUBTLE.gamma_multiply(h), ACCENT.gamma_multiply(0.06), s));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    if s > 0.0 {
        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0, ACCENT.gamma_multiply(s));
    }

    // la casella: si riempie di blu quando lo segui, gira mentre Radar cerca il lockfile
    let casella = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(18.0, 18.0));
    if in_prova {
        egui::Spinner::new().size(16.0).color(ACCENT).paint_at(ui, casella);
    } else {
        p.rect_filled(casella, 4, mix(CANVAS, ACCENT, s));
        p.rect_stroke(casella, 4, Stroke::new(1.0, mix(mix(BORDO, MUTED, h), ACCENT, s)), StrokeKind::Inside);
        if s > 0.01 {
            p.text(casella.center(), Align2::CENTER_CENTER, ic::CHECK, f(13.0), Color32::WHITE.gamma_multiply(s));
        }
    }

    let x = rect.left() + 52.0;
    let destra = 210.0;
    let largo = rect.right() - destra - x;
    let (proprietario, nome) = r.nome.split_once('/').unwrap_or(("", &r.nome));
    let mut job = LayoutJob::default();
    job.append(&format!("{proprietario} / "), 0.0, tf(f(14.0), MUTED));
    job.append(nome, 0.0, tf(fs(14.5), FG));
    let g = una_riga(ui, job, largo - 110.0);
    let fine_nome = x + g.size().x;
    p.galley(pos2(x, rect.top() + 11.0), g, FG);

    // Pubblico o Privato, come un'etichetta
    let (icona, testo, colore) = if r.privato { (ic::LOCK_SIMPLE, tr!("Privato"), ATTENTION) } else { (ic::GLOBE_SIMPLE, tr!("Pubblico"), MUTED) };
    let g = ui.fonts(|fo| fo.layout_no_wrap(format!("{icona} {testo}"), f(11.5), colore));
    let pill = Rect::from_min_size(pos2(fine_nome + 10.0, rect.top() + 11.0), vec2(g.size().x + 14.0, 20.0));
    p.rect_stroke(pill, 10, Stroke::new(1.0, colore.gamma_multiply(0.5)), StrokeKind::Inside);
    p.galley(pos2(pill.left() + 7.0, pill.center().y - g.size().y / 2.0), g, colore);

    let descrizione = if r.descrizione.is_empty() { tr!("Nessuna descrizione").to_string() } else { r.descrizione.clone() };
    let g = una_riga(ui, LayoutJob::single_section(descrizione, tf(f(13.0), if r.descrizione.is_empty() { SPENTO } else { MUTED })), largo);
    p.galley(pos2(x, rect.top() + 36.0), g, MUTED);

    // a destra: il logo del linguaggio (il nome compare al passaggio), sotto quando è stato aggiornato
    let dx = rect.right() - 16.0;
    if !r.linguaggio.is_empty() {
        let colore = colore_linguaggio(&r.linguaggio);
        match logo_linguaggio(&r.linguaggio) {
            Some(img) => {
                let zona = Rect::from_center_size(pos2(dx - 11.0, rect.top() + 21.0), vec2(22.0, 22.0));
                img.tint(colore).paint_at(ui, zona);
                ui.interact(zona, id.with("ling"), Sense::hover()).on_hover_text(&r.linguaggio);
            }
            None => {
                let g = ui.fonts(|fo| fo.layout_no_wrap(r.linguaggio.clone(), f(13.0), FG));
                let gx = dx - g.size().x;
                p.circle_filled(pos2(gx - 10.0, rect.top() + 21.0), 5.0, colore);
                p.galley(pos2(gx, rect.top() + 21.0 - g.size().y / 2.0), g, FG);
            }
        }
    }
    let g = ui.fonts(|fo| fo.layout_no_wrap(tr!("aggiornato {quando}", quando = quando_data(&r.aggiornato)), f(12.0), SPENTO));
    p.galley(pos2(dx - g.size().x, rect.top() + 44.0 - g.size().y / 2.0), g, SPENTO);
    resp.clicked()
}

/// Una mod: casella per accenderla, nome, versione e autore, descrizione, e cosa porta (segnali, fonti, comandi).
/// Torna (casella cliccata, "Aggiungi fonti e parole" cliccato).
fn riga_mod(ui: &mut egui::Ui, m: &moduli::Mod, accesa: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 82.0), Sense::hover());
    let id = Id::new(("mod", &m.id));
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = ui.ctx().animate_bool_with_time(id.with("h"), ui.rect_contains_pointer(rect), HOVER);
    let s = ui.ctx().animate_bool_with_time(id.with("s"), accesa, CAMBIO);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0, mix(SUBTLE.gamma_multiply(h), ACCENT.gamma_multiply(0.06), s));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, FILO));
    if s > 0.0 {
        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0, ACCENT.gamma_multiply(s));
    }
    let casella = Rect::from_center_size(pos2(rect.left() + 28.0, rect.top() + 22.0), vec2(18.0, 18.0));
    p.rect_filled(casella, 4, mix(CANVAS, ACCENT, s));
    p.rect_stroke(casella, 4, Stroke::new(1.0, mix(mix(BORDO, MUTED, h), ACCENT, s)), StrokeKind::Inside);
    if s > 0.01 {
        p.text(casella.center(), Align2::CENTER_CENTER, ic::CHECK, f(13.0), Color32::WHITE.gamma_multiply(s));
    }

    let x = rect.left() + 52.0;
    let largo = rect.width() - 52.0 - 230.0;
    let mut job = LayoutJob::default();
    job.append(&m.nome, 0.0, tf(fs(14.5), FG));
    let mut chi = vec![];
    if !m.versione.is_empty() {
        chi.push(m.versione.clone());
    }
    if !m.autore.is_empty() {
        chi.push(tr!("di {a}", a = m.autore));
    }
    if !chi.is_empty() {
        job.append(&format!("   {}", chi.join("  ·  ")), 0.0, tf(f(12.5), SPENTO));
    }
    p.galley(pos2(x, rect.top() + 12.0), una_riga(ui, job, largo), FG);
    let descrizione = if m.descrizione.is_empty() { tr!("Nessuna descrizione").to_string() } else { m.descrizione.clone() };
    p.galley(pos2(x, rect.top() + 34.0), una_riga(ui, LayoutJob::single_section(descrizione, tf(f(13.0), MUTED)), largo), MUTED);

    // cosa porta, come etichette: chi la accende vede subito se esegue programmi
    let mut etichette: Vec<(String, Color32)> = vec![];
    if !m.segnali.is_empty() {
        etichette.push((tr!("{i} {n} segnali", i = ic::LIGHTNING, n = m.segnali.len()), MUTED));
    }
    if !m.fonti.is_empty() || !m.parole.is_empty() {
        etichette.push((tr!("{i} {f} fonti, {p} parole", i = ic::RSS_SIMPLE, f = m.fonti.len(), p = m.parole.len()), MUTED));
    }
    if !m.comandi.is_empty() {
        etichette.push((tr!("{i} esegue comandi", i = ic::TERMINAL), ATTENTION));
    }
    let mut ex = x;
    for (t, c) in etichette {
        let g = ui.fonts(|fo| fo.layout_no_wrap(t, f(11.5), c));
        let pill = Rect::from_min_size(pos2(ex, rect.top() + 55.0), vec2(g.size().x + 16.0, 21.0));
        p.rect_stroke(pill, 10, Stroke::new(1.0, c.gamma_multiply(0.45)), StrokeKind::Inside);
        p.galley(pos2(pill.left() + 8.0, pill.center().y - g.size().y / 2.0), g, c);
        ex = pill.right() + 6.0;
    }

    let mut aggiungi = false;
    if !m.fonti.is_empty() || !m.parole.is_empty() {
        let b = Rect::from_min_size(pos2(rect.right() - 216.0, rect.center().y - 15.0), vec2(200.0, 30.0));
        // in un ui figlio: ui.put sposterebbe il punto in cui parte la riga dopo
        aggiungi = ui.new_child(egui::UiBuilder::new().max_rect(b)).add_sized(b.size(), bottone(ic::DOWNLOAD_SIMPLE, tr!("Aggiungi fonti e parole"))).clicked();
    }
    (resp.clicked() && !aggiungi, aggiungi)
}

/// Bottone normale con l'icona prima del testo.
fn bottone(icona: &str, t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(format!("{icona}  {t}")).font(f(13.5)))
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
        "CRITICAL" => tr!("critica"),
        "HIGH" => tr!("alta"),
        "MODERATE" | "MEDIUM" => tr!("media"),
        "LOW" => tr!("bassa"),
        _ => tr!("non indicata"),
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
    // Icone Phosphor come ripiego di ogni famiglia: i glifi delle icone stanno nell'area privata di Unicode.
    fd.font_data.insert("icone".into(), Arc::new(egui_phosphor::Variant::Regular.font_data()));
    for fam in fd.families.values_mut() {
        fam.push("icone".into());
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
    quando_data(&v.giorno())
}

/// "oggi", "ieri", "3 giorni fa", poi la data corta, da una data AAAA-MM-GG.
fn quando_data(g: &str) -> String {
    let Ok(d) = NaiveDate::parse_from_str(g, "%Y-%m-%d") else { return String::new() };
    match (Local::now().date_naive() - d).num_days() {
        ..=0 => tr!("oggi").into(),
        1 => tr!("ieri").into(),
        n @ 2..=6 => tr!("{n} giorni fa", n = n),
        _ => format!("{} {}", d.day(), mesi()[d.month0() as usize]),
    }
}

/// "Oggi, sabato 28 novembre" / "mercoledì 26 novembre"
fn giorno_lungo(g: &str) -> String {
    let Ok(d) = NaiveDate::parse_from_str(g, "%Y-%m-%d") else { return tr!("Senza data").into() };
    let data = format!("{} {} {}", giorni()[d.weekday().num_days_from_monday() as usize], d.day(), mesi_lunghi()[d.month0() as usize]);
    match (Local::now().date_naive() - d).num_days() {
        0 => tr!("Oggi, {data}", data = data),
        1 => tr!("Ieri, {data}", data = data),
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
        Voce { fonte: "f".into(), area: "AI".into(), titolo: "t".into(), link: String::new(), data: None, visto: 0, prio: 2, tocca: vec![], testo: testo.into(), letto: false, rumore: false, segnali: vec![] }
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
    fn intervalli_leggibili() {
        assert_eq!((ogni_testo(3600), ogni_testo(1800), ogni_testo(10800)), ("ogni ora".into(), "ogni 30 minuti".into(), "ogni 3 ore".into()));
    }

    #[test]
    fn contatori_brevi() {

        assert_eq!((conta_breve(14), conta_breve(1619)), ("14".to_string(), "1,6k".to_string()));
    }
}
