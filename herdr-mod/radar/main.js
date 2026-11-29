// Falle nelle dipendenze dei progetti di herdr, senza aprire Radar.
// Per ogni space con una cartella su questo computer, controlla.mjs legge il lockfile npm o pnpm e chiede
// le falle note al database pubblico OSV. Due viste:
//   - props {"view": "barra"}: una riga nella barra laterale; resta accesa, controlla ogni ora e avvisa
//     con un toast quando compare una falla grave nuova. Un clic apre il pannello.
//   - il pannello (palette "Falle nei progetti"): progetto per progetto, con "Sistema con Claude".
// I risultati stanno in shared("falle.esiti"), così barra e pannello mostrano la stessa cosa.
import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { exec, theme, run, notify, shared, setShared, checking, props, closeOverlay, spaces, appHome } from "herdr";

const SCRIPT = `${appHome()}/mods/radar/controlla.mjs`;
const OGNI_MS = 60 * 60 * 1000;
const GRAVI = ["CRITICAL", "HIGH", "?"];
const ORDINE = ["CRITICAL", "HIGH", "?", "MODERATE", "MEDIUM", "LOW"];
const NOMI = { CRITICAL: "critica", HIGH: "alta", MODERATE: "media", MEDIUM: "media", LOW: "bassa" };

const versione = (v) => (v || "").split(/[-+]/)[0].split(".").map((x) => Number(x) || 0);
const maggiore = (a, b) => { const x = versione(a), y = versione(b); for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0); return false; };
const hhmm = (t) => { const d = new Date(t); return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; };
const apri = (url) => exec("rundll32.exe", ["url.dll,FileProtocolHandler", url]);
// Uno per cartella: due space sulla stessa cartella (pannello due volte) sono lo stesso progetto.
const locali = () => spaces().filter((s, i, tutti) => !s.machine && s.folder && tutti.findIndex((x) => !x.machine && x.folder === s.folder) === i);
// Il controllo è in corso da meno di 10 minuti. Il segno sta in shared, che sopravvive alla chiusura di herdr:
// senza scadenza, un herdr chiuso a metà controllo lo lascerebbe acceso per sempre.
const inCorso = () => Date.now() - (shared("falle.lavoro") || 0) < 10 * 60 * 1000;

// Un pacchetto per riga: la correzione più alta che serve, quante falle gravi, la peggiore.
function pacchetti(falle) {
  const m = new Map();
  for (const f of falle ?? []) {
    const k = `${f.pacchetto}@${f.versione}`;
    const p = m.get(k) ?? { nome: f.pacchetto, versione: f.versione, fix: null, gravi: 0, peggiore: "LOW", n: 0, id: f.id };
    p.n++;
    if (GRAVI.includes(f.gravita)) p.gravi++;
    if (ORDINE.indexOf(f.gravita) < ORDINE.indexOf(p.peggiore)) { p.peggiore = f.gravita; p.id = f.id; }
    if (f.fix && (!p.fix || maggiore(f.fix, p.fix))) p.fix = f.fix;
    m.set(k, p);
  }
  return [...m.values()].sort((a, b) => ORDINE.indexOf(a.peggiore) - ORDINE.indexOf(b.peggiore) || b.gravi - a.gravi);
}

// Le istruzioni per Claude: le stesse che Radar copia con "Copia le istruzioni per aggiornare".
function compito(nome, folder, pk) {
  const elenco = pk.filter((p) => p.fix).map((p) => `${p.nome} >= ${p.fix}`).join(", ");
  const senza = pk.filter((p) => !p.fix).map((p) => p.nome);
  return `Le dipendenze di ${nome} (${folder}) hanno falle note su OSV. ` +
    (elenco ? `Porta questi pacchetti almeno alla versione indicata: ${elenco}. Se sono dipendenze indirette usa overrides (pnpm.overrides o overrides di npm). ` : "") +
    (senza.length ? `Per ${senza.join(", ")} non c'è una correzione pubblicata: valuta se si possono togliere o sostituire. ` : "") +
    `Se nel progetto c'è AGENTS.md o CLAUDE.md seguilo. Poi typecheck, test e build, e apri un PR. Non fare il merge.`;
}

export default class Falle extends View {
  init(_props, cx) {
    this.barra = props()?.view === "barra";
    if (checking()) return;
    if (this.barra) {
      // Solo la barra controlla da sola: è l'unica copia sempre accesa. Al primo avvio e poi ogni ora.
      // Se parte la barra, un controllo rimasto "in corso" apparteneva a una copia chiusa o ricaricata: si azzera.
      setShared("falle.lavoro", 0);
      const prima = shared("falle.esiti");
      if (!prima || Date.now() - prima.at > OGNI_MS) this.controlla(cx);
      cx.timer.every(OGNI_MS, (cx) => this.controlla(cx));
    }
  }

  controlla(cx) {
    if (inCorso()) return;
    const cartelle = locali().map((s) => s.folder);
    setShared("falle.lavoro", Date.now());
    cx.notify();
    cx.spawn(async (cx) => {
      let esiti = null, errore = null;
      try {
        const r = await exec("node", [SCRIPT, ...cartelle], { timeout: 5 * 60 * 1000 });
        if (r.code === 0) esiti = JSON.parse(r.stdout || "{}");
        else errore = (r.stderr || r.stdout).trim().split("\n").pop();
      } catch (e) { errore = `node non parte: ${e}`; }
      if (esiti) { this.avvisa(esiti); setShared("falle.esiti", { at: Date.now(), esiti }); }
      setShared("falle.errore", errore);
      setShared("falle.lavoro", 0);
      cx.notify();
    });
  }

  // Un toast per ogni falla grave che prima non c'era. La prima volta registra e basta: niente raffica all'avvio.
  avvisa(esiti) {
    const gravi = Object.entries(esiti).flatMap(([c, e]) => (e.falle ?? []).filter((f) => GRAVI.includes(f.gravita)).map((f) => `${c}|${f.pacchetto}|${f.id}`)).sort();
    const prima = shared("falle.gravi");
    if (prima) {
      const nuove = gravi.filter((k) => !prima.includes(k));
      if (nuove.length) {
        const dove = [...new Set(nuove.map((k) => k.split("|")[0].replace(/\\/g, "/").split("/").pop()))].join(", ");
        notify({ title: nuove.length === 1 ? "Una falla grave nuova" : `${nuove.length} falle gravi nuove`, body: dove, level: "error", timeout: 20000, action: { name: "mod.open", args: { name: "radar" } } });
      }
    }
    setShared("falle.gravi", gravi);
  }

  totali() {
    const esiti = shared("falle.esiti")?.esiti ?? {};
    const per = locali().map((s) => ({ s, pk: pacchetti(esiti[s.folder]?.falle) })).filter((x) => x.pk.length);
    return { per, gravi: per.reduce((n, x) => n + x.pk.filter((p) => p.gravi).length, 0), tutti: per.reduce((n, x) => n + x.pk.length, 0) };
  }

  // La riga nella barra laterale.
  renderBarra(t) {
    const { per, gravi, tutti } = this.totali();
    const lavoro = inCorso();
    const colore = lavoro ? t.dim : gravi ? t.blocked : tutti ? t.working : t.ansi2;
    const testo = lavoro && !shared("falle.esiti") ? "controllo le falle…"
      : gravi ? `${gravi} ${gravi === 1 ? "pacchetto" : "pacchetti"} con falle gravi`
      : tutti ? `${tutti} ${tutti === 1 ? "pacchetto" : "pacchetti"} con falle` : "nessuna falla nota";
    const dove = per.map((x) => x.s.name).join(", ");
    return h_flex().id("barra").size_full().px(12).gap(8).items_center().rounded(6).hover((s) => s.bg(t.hover))
      .on_click(() => run("mod.open", { name: "radar" }))
      .child(div().size(8).rounded(4).bg(colore))
      .child(v_flex().flex_1()
        .child(div().text_size(12).text_color(t.foreground).truncate().child(testo))
        .child(dove ? div().text_size(11).text_color(t.muted).truncate().child(dove) : div()));
  }

  bottone(t, id, testo, onClick, forte = false) {
    return div().id(id).px(10).py(5).rounded(6).border(1).border_color(forte ? t.blocked : t.border)
      .text_color(forte ? t.blocked : t.foreground).text_size(12).hover((s) => s.bg(t.hover)).on_click(onClick).child(testo);
  }

  progetto(t, s, esito) {
    const pk = pacchetti(esito?.falle);
    const gravi = pk.filter((p) => p.gravi).length;
    const colore = !esito || esito.errore ? t.dim : gravi ? t.blocked : pk.length ? t.working : t.ansi2;
    const stato = !esito ? "non ancora controllato" : esito.errore ? esito.errore
      : !pk.length ? `nessuna falla nota su ${esito.pacchetti} pacchetti`
      : `${pk.length} ${pk.length === 1 ? "pacchetto" : "pacchetti"} con falle${gravi ? `, ${gravi} ${gravi === 1 ? "grave" : "gravi"}` : ""}`;
    const card = v_flex().id(`p-${s.id}`).p(12).gap(4).rounded(8).border(1).border_color(gravi ? t.blocked : t.border)
      .child(h_flex().gap(10).items_center()
        .child(div().size(9).rounded(5).bg(colore))
        .child(v_flex().flex_1()
          .child(div().text_size(14).font_semibold().text_color(t.foreground).truncate().child(s.name))
          .child(div().text_size(12).text_color(t.muted).truncate().child(`${esito?.lockfile ? `${s.folder}\\${esito.lockfile}` : s.folder}  ·  ${stato}`))))
      .children(pk.slice(0, 10).map((p) => h_flex().id(`k-${s.id}-${p.nome}-${p.versione}`).px(8).py(4).gap(8).rounded(6).hover((x) => x.bg(t.hover))
        .on_click(() => apri(`https://osv.dev/vulnerability/${p.id}`))
        .child(div().w(64).text_size(11).text_color(p.gravi ? t.blocked : t.working).child((NOMI[p.peggiore] ?? "?").toUpperCase()))
        .child(div().flex_1().truncate().text_color(t.foreground).text_size(13).child(`${p.nome} ${p.versione}${p.n > 1 ? `  ·  ${p.n} falle` : ""}`))
        .child(div().text_size(12).text_color(p.fix ? t.ansi2 : t.muted).child(p.fix ? `aggiorna a ${p.fix}` : "nessuna correzione"))))
      .child(pk.length > 10 ? div().px(8).text_size(12).text_color(t.muted).child(`e altri ${pk.length - 10}`) : div());
    if (!pk.length) return card;
    const overlay = props()?.overlay;
    return card.child(h_flex().pt(4).child(this.bottone(t, `fix-${s.id}`, "Sistema con Claude", () => {
      if (overlay) closeOverlay(overlay);
      run("tab.new", { space: s.id, name: "fix falle", folder: s.folder, argv: ["claude"], task: compito(s.name, s.folder, pk), focus: true });
    }, gravi > 0)));
  }

  render(cx) {
    const t = theme();
    if (this.barra) return this.renderBarra(t);
    const dati = shared("falle.esiti");
    const errore = shared("falle.errore");
    const lavoro = inCorso();
    const progetti = locali().sort((a, b) => pacchetti(dati?.esiti?.[b.folder]?.falle).filter((p) => p.gravi).length - pacchetti(dati?.esiti?.[a.folder]?.falle).filter((p) => p.gravi).length);
    return v_flex().id("root").size_full().bg(t.surface).p(14).gap(8).text_size(13).overflow_y_scrollbar()
      .child(h_flex().items_center().gap(10)
        .child(v_flex().flex_1()
          .child(div().text_size(16).font_semibold().text_color(t.foreground).child("Falle nei progetti"))
          .child(div().text_size(12).text_color(t.muted).child("I lockfile degli space confrontati con il database pubblico OSV.")))
        .child(div().text_size(12).text_color(t.muted).child(lavoro ? "controllo in corso…" : dati ? `controllato alle ${hhmm(dati.at)}` : ""))
        .child(this.bottone(t, "giro", "Controlla ora", (_e, cx) => this.controlla(cx))))
      .child(errore ? div().text_color(t.blocked).text_size(12).child(errore) : div())
      .children(progetti.length ? progetti.map((s) => this.progetto(t, s, dati?.esiti?.[s.folder]))
        : [div().text_color(t.muted).child("Nessuno space con una cartella su questo computer.")])
      .child(div().pt(6).text_size(11).text_color(t.dim).child("Contano anche i pacchetti usati solo in sviluppo: per quelli la gravità reale è più bassa."));
  }
}
