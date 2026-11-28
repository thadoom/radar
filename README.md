# Radar

Un giornale personale da desktop: legge i feed che scegli tu una volta all'ora, li impagina per giorno come un quotidiano e mette in cima quello che contiene le parole che ti interessano. Se gli indichi i lockfile dei tuoi progetti, controlla anche le dipendenze nel database pubblico delle falle [OSV](https://osv.dev) e ti dice a che versione aggiornare.

L'ho scritto per stare dietro ad avvisi di sicurezza, release e novità senza aprire venti siti al giorno. È un solo eseguibile: niente server, niente account, niente database. Tutto resta sul tuo computer.

*In English: a small desktop newspaper for your RSS/Atom feeds, with keyword alerts and an OSV check of your npm/pnpm lockfiles. The interface is in Italian.*

## Cosa fa

- **Prima pagina**: una frase che dice come va ("Una cosa da sistemare."), poi le cose da sistemare e le novità della settimana divise per giorno.
- **Sezioni**: le decidi tu quando aggiungi una fonte (Sicurezza, Strumenti, Notizie, quello che vuoi). Ogni sezione diventa una voce nella barra in alto.
- **Parole e allerta**: in una fonte con l'allerta accesa, i post che contengono una delle tue parole finiscono in "Da sistemare". Gli altri restano consultabili ma escono dalla prima pagina. Utile per i bollettini di sicurezza, dove solo pochi avvisi ti riguardano.
- **Ricerca** in tutte le notizie dalla testata (Ctrl+F).
- **Falle nelle dipendenze**: per ogni `package-lock.json` o `pnpm-lock.yaml` indicato, i pacchetti con falle note, la gravità e la versione minima che le corregge. Un pulsante copia le istruzioni per aggiornare, da incollare in una issue o nel tuo assistente.
- **Letto e non letto**: clic su un titolo per aprirlo nel browser, tasto destro per segnarlo.
- **Avvisi su Discord** per le cose urgenti, se imposti un webhook.

Al primo avvio è vuoto: le fonti le aggiungi da **Impostazioni**.

## Installazione

Su Windows scarica `Radar.exe` dall'ultima [release](../../releases) e aprilo con un doppio clic.

Oppure compila da sorgente (serve [Rust](https://rustup.rs) 1.85 o più recente):

```sh
git clone https://github.com/thadoom/radar
cd radar
cargo build --release
```

L'eseguibile è in `target/release/`. Su Linux e macOS si compila allo stesso modo: i caratteri di Windows mancano e Radar usa quelli di serie della libreria grafica.

## Fonti che vanno bene

Qualsiasi feed RSS, Atom o JSON Feed. Qualche esempio di indirizzo:

- release di un progetto GitHub: `https://github.com/UTENTE/PROGETTO/releases.atom`
- quasi ogni blog WordPress: `https://SITO/feed/`
- pagine di stato fatte con Statuspage: `https://STATO.SITO/history.atom`
- il catalogo CISA delle falle sfruttate (formato JSON, Radar lo riconosce da solo): `https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json`

Se un indirizzo non risponde o non è un feed, in Impostazioni la fonte compare in rosso con il motivo.

## Dove stanno i dati

In `%APPDATA%\Radar` su Windows, in `~/.config/radar` altrove. Ci sono due file:

- `fonti.toml`: fonti, parole e progetti. Si cambia dalla finestra, ma si può anche scrivere a mano; i campi in più (`solo_se`, `escludi`, `priorita`, `attiva`) sono descritti sotto.
- `stato.json`: i post degli ultimi 30 giorni e cosa hai già letto.

Per usare un'altra cartella: `radar.exe C:\percorso\cartella` oppure la variabile `RADAR_DIR`.

```toml
parole = ["nginx", "openssl", "postgresql"]

[[fonte]]
nome = "Debian Security"
url = "https://www.debian.org/security/dsa"
sezione = "Sicurezza"
allerta = true                 # le tue parole lo mettono in cima, il resto va in secondo piano

[[fonte]]
nome = "Gazzetta Ufficiale"
url = "https://www.gazzettaufficiale.it/rss/SG"
sezione = "Leggi"
solo_se = ["privacy", "dati personali"]   # tiene solo i post con queste parole
escludi = ["concorso"]                    # scarta i post con queste parole

[[dipendenze]]
nome = "il mio sito"
lockfile = "C:/progetti/sito/package-lock.json"
ramo = "origin/main"   # facoltativo: legge il lockfile da quel ramo con git, non dalla cartella di lavoro
```

Con `ramo` conta il lockfile che è davvero in produzione anche se nella cartella stai lavorando su un altro ramo. Radar fa `git fetch` di quel ramo a ogni controllo e non tocca i tuoi file.

## Controllo a finestra chiusa

`radar.exe --giro` fa un controllo senza aprire la finestra. Su Windows, per farlo ogni ora:

```powershell
schtasks /Create /TN "Radar" /SC HOURLY /F /TR "C:\percorso\Radar.exe --giro"
```

Con la variabile d'ambiente `RADAR_WEBHOOK` impostata all'indirizzo di un webhook Discord, ogni post nuovo con le tue parole in una fonte con l'allerta e ogni falla grave nuova arrivano anche lì.

## Limiti

- Le falle sono calcolate sui lockfile, quindi contano anche i pacchetti usati solo in sviluppo. Per ora solo npm e pnpm.
- Il confronto con le parole è per parole intere, senza capire il senso: una parola troppo comune porta falsi allarmi.
- Se la finestra e il controllo pianificato salvano nello stesso istante, vince l'ultimo e qualche post può tornare "non letto".
- Nessuna sincronizzazione tra più computer.

## Sviluppo

```sh
cargo test
```

Il codice sta in due file: `src/motore.rs` legge fonti e lockfile e tiene lo stato, `src/main.rs` è la finestra ([egui](https://github.com/emilk/egui)).

## Licenza

MIT, vedi [LICENSE](LICENSE).
