// Controllo delle falle per la mod Radar di herdr, senza Radar: per ogni cartella trova il lockfile npm o pnpm,
// chiede al database pubblico OSV le falle note dei pacchetti e stampa un JSON.
//   node controlla.mjs <cartella> [<cartella> ...]   →  { "<cartella>": { lockfile, falle: [...] } | { errore } }
//   node controlla.mjs --prova                        →  controlla i parser
// Gli stessi passi di Radar (src/motore.rs: pnpm, npm, dipendenze, correzione).
import fs from "node:fs";
import path from "node:path";

const CANDIDATI = ["pnpm-lock.yaml", "package-lock.json", "app/pnpm-lock.yaml", "app/package-lock.json", "web/pnpm-lock.yaml", "web/package-lock.json"];
const UA = { "User-Agent": "radar-herdr (controllo falle, poche richieste)", "Content-Type": "application/json" };

// pnpm-lock.yaml (v9): le chiavi a due spazi sotto "packages:" sono nome@versione(peer...).
export function pnpm(t) {
  const out = new Set();
  let dentro = false;
  for (const riga of t.split(/\r?\n/)) {
    if (riga && !riga.startsWith(" ")) { dentro = riga === "packages:"; continue; }
    if (!dentro || !riga.startsWith("  ") || riga.startsWith("   ")) continue;
    const k = riga.trim().replace(/:$/, "").replace(/^'|'$/g, "").split("(")[0];
    const at = k.lastIndexOf("@");
    if (at > 0 && /^\d/.test(k.slice(at + 1))) out.add(`${k.slice(0, at)}@@${k.slice(at + 1)}`);
  }
  return [...out].map((x) => x.split("@@"));
}

// package-lock.json (v2/v3): "node_modules/a/node_modules/b": { "version": ... }
export function npm(t) {
  const out = new Set();
  for (const [k, v] of Object.entries(JSON.parse(t).packages ?? {})) {
    if (k.includes("node_modules/") && v?.version) out.add(`${k.split("node_modules/").pop()}@@${v.version}`);
  }
  return [...out].map((x) => x.split("@@"));
}

const versione = (v) => (v || "").split(/[-+]/)[0].split(".").map((x) => Number(x) || 0);
const maggiore = (a, b) => { const x = versione(a), y = versione(b); for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0); return false; };

// La versione più bassa che corregge la falla ed è più alta di quella installata.
export function correzione(det, nome, attuale) {
  const fix = (det.affected ?? []).filter((a) => a.package?.name === nome).flatMap((a) => a.ranges ?? []).flatMap((r) => r.events ?? []).map((e) => e.fixed).filter((f) => f && maggiore(f, attuale));
  return fix.sort((a, b) => (maggiore(a, b) ? 1 : -1))[0] ?? null;
}

async function osv(url, corpo) {
  const r = await fetch(url, corpo ? { method: "POST", headers: UA, body: JSON.stringify(corpo), signal: AbortSignal.timeout(40000) } : { headers: UA, signal: AbortSignal.timeout(40000) });
  if (!r.ok) throw new Error(`OSV risponde ${r.status}`);
  return r.json();
}

async function controlla(cartella, dettagli) {
  const rel = CANDIDATI.find((c) => fs.existsSync(path.join(cartella, c)));
  if (!rel) return { errore: "nessun lockfile npm o pnpm" };
  const testo = fs.readFileSync(path.join(cartella, rel), "utf8");
  const pacchetti = rel.endsWith("pnpm-lock.yaml") ? pnpm(testo) : npm(testo);
  if (!pacchetti.length) return { lockfile: rel, errore: "nessun pacchetto nel lockfile" };
  const falle = [];
  for (let i = 0; i < pacchetti.length; i += 500) {
    const blocco = pacchetti.slice(i, i + 500);
    const r = await osv("https://api.osv.dev/v1/querybatch", { queries: blocco.map(([name, version]) => ({ package: { name, ecosystem: "npm" }, version })) });
    for (const [j, ris] of (r.results ?? []).entries()) {
      const [nome, ver] = blocco[j];
      for (const v of ris.vulns ?? []) {
        if (!dettagli.has(v.id)) dettagli.set(v.id, osv(`https://api.osv.dev/v1/vulns/${v.id}`).catch(() => ({})));
        const det = await dettagli.get(v.id);
        if (det.withdrawn) continue;
        falle.push({
          pacchetto: nome, versione: ver, id: v.id, alias: det.aliases ?? [],
          gravita: (det.database_specific?.severity ?? "?").toUpperCase(),
          fix: correzione(det, nome, ver), titolo: det.summary ?? "senza titolo",
        });
      }
    }
  }
  return { lockfile: rel, pacchetti: pacchetti.length, falle };
}

function prova() {
  const assert = (c, m) => { if (!c) { console.error("NO:", m); process.exit(1); } };
  const p = pnpm("lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    x: 1\n\npackages:\n\n  '@babel/core@7.24.0':\n    resolution: {}\n\n  next@15.1.0(react@19.0.0):\n    resolution: {}\n\n  foo@link:../foo:\n    x: 1\n\nsnapshots:\n\n  bar@1.0.0:\n    x: 1\n");
  assert(p.length === 2 && p.some(([n, v]) => n === "@babel/core" && v === "7.24.0") && p.some(([n]) => n === "next"), "pnpm " + JSON.stringify(p));
  const n = npm('{"packages":{"":{"version":"1.0.0"},"node_modules/next":{"version":"15.1.0"},"node_modules/a/node_modules/@x/y":{"version":"2.0.0"}}}');
  assert(n.length === 2 && n.some(([k, v]) => k === "@x/y" && v === "2.0.0"), "npm " + JSON.stringify(n));
  const det = { affected: [{ package: { name: "next" }, ranges: [{ events: [{ introduced: "0" }, { fixed: "14.2.30" }, { introduced: "15.0.0" }, { fixed: "15.1.8" }] }] }] };
  assert(correzione(det, "next", "15.1.0") === "15.1.8", "correzione " + correzione(det, "next", "15.1.0"));
  assert(maggiore("1.2.10", "1.2.9"), "versioni");
  console.log("ok");
}

if (process.argv[2] === "--prova") prova();
else {
  const dettagli = new Map(); // una falla condivisa tra progetti si chiede una volta sola
  const out = {};
  for (const c of process.argv.slice(2)) {
    try { out[c] = await controlla(c, dettagli); } catch (e) { out[c] = { errore: String(e.message ?? e) }; }
  }
  process.stdout.write(JSON.stringify(out));
}
