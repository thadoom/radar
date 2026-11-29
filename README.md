<h1 align="center">Radar</h1>

<p align="center">Feed RSS, livelli di importanza e avvisi · RSS feeds, importance levels and alerts</p>

<p align="center"><b>Apri la tua lingua · Open your language</b></p>

<details open>
<summary><h2>🇮🇹 Italiano</h2></summary>

Radar legge i feed RSS e Atom che scegli, ti dice quali notizie ti riguardano davvero e quanto pesano, e ti avvisa su Discord, Slack o sul telefono quando arriva qualcosa di serio. Controlla anche le dipendenze dei tuoi progetti, sul computer o su GitHub, nel database pubblico delle falle [OSV](https://osv.dev).

È un solo eseguibile, senza server, account o database: i dati restano sul tuo computer. Gira come finestra su Windows, Linux e macOS, oppure come servizio su un server Linux senza schermo.

![Radar: in cima le tre notizie da guardare subito, con il livello e il motivo; sotto il resto per sezione](docs/radar.png)

L'interfaccia è in italiano e in inglese; un'altra lingua è un file da tradurre, vedi [TRANSLATING.md](TRANSLATING.md).


L'ho scritto per stare dietro ad avvisi di sicurezza, release e disservizi dei fornitori senza aprire venti siti al giorno, e senza perdere la falla che tocca proprio il mio server in mezzo a cento che non mi riguardano.

## Come ragiona

Ogni notizia ha un livello, scritto e non solo colorato, con accanto il motivo.

| Livello | Quando | Dove la vedi |
|---|---|---|
| **Urgente** | una tua parola in una falla già sfruttata (catalogo CISA KEV, "actively exploited", "zero-day"); una falla critica nei tuoi lockfile | in cima, fascia rossa |
| **Importante** | una tua parola in una fonte con l'allerta, o una tua parola insieme a un segnale: "breaking change", "deprecated", "end of life", "security", "CVE", "outage"; una falla alta nei lockfile | in cima, fascia arancione |
| **Normale** | tutto il resto | sotto, diviso per sezione |
| **In secondo piano** | fonti con l'allerta senza nessuna delle tue parole | non in prima pagina; si vedono nella sezione |

Le parole decidono cosa ti riguarda, i segnali quanto pesa. Una notizia sulla sicurezza di un prodotto che non usi resta normale. Quando cambi le parole, Radar ricalcola anche le notizie già arrivate.

## Installazione

### Windows

Scarica `Radar.exe` dall'ultima [release](../../releases) e aprilo. Al primo avvio è vuoto: le fonti si aggiungono da **Fonti e impostazioni**, oppure trascinando sulla finestra un file di configurazione che qualcuno ti ha passato.

Su Linux con lo schermo c'è `radar-linux-x86_64` nella stessa release.

### Server Linux, senza schermo

Il modo più corto è scaricare l'eseguibile già pronto:

```sh
curl -Lo ~/.local/bin/radar https://github.com/thadoom/radar/releases/latest/download/radar-servizio-linux-x86_64
chmod +x ~/.local/bin/radar
radar --servizio
```

Per averlo come servizio systemd che parte da solo, compilalo con lo script:

```sh
git clone https://github.com/thadoom/radar
cd radar
./install.sh "https://discord.com/api/webhooks/..."
```

Lo script compila Radar senza finestra, lo mette in `~/.local/bin` e lo avvia come servizio systemd dell'utente. Se non c'è già, crea `~/.config/radar/fonti.toml` con il catalogo CISA delle falle sfruttate come prima fonte. Serve [Rust](https://rustup.rs) 1.85 o più recente.

```sh
radar --prova-webhook               # tre avvisi finti, uno per livello
journalctl --user -u radar -f       # il log del servizio
loginctl enable-linger $USER        # resta acceso anche quando ti scolleghi
```

Le modifiche a `fonti.toml` valgono dal controllo successivo, senza riavviare.

### Da sorgente

```sh
cargo build --release                         # con la finestra
cargo build --release --no-default-features   # solo servizio, niente librerie grafiche
```

Su Linux e macOS la finestra usa i caratteri di serie della libreria grafica, su Windows quelli di sistema.

## La finestra

- **Da leggere** apre con una frase sullo stato ("3 cose da guardare subito."), poi le urgenti e le importanti, poi il resto per sezione. Se non c'è niente di nuovo che pesa, mostra le importanti della settimana già lette.
- Passando sopra una notizia compaiono le azioni: apri, copia il link, segna letta e **meno notizie così**. L'ultima apre un menu per togliere la parola che l'ha fatta salire, tenere da quella fonte solo le notizie con le tue parole, o mettere la fonte in pausa. Il clic sulla riga apre l'articolo.
- Una fonte che risponde ma non pubblica da più di 60 giorni è segnata in arancione nell'elenco delle fonti ("Niente di nuovo da N giorni"): a volte è un feed spostato senza preavviso, a volte solo un blog che scrive di rado. In alto compaiono solo le fonti che non rispondono.
- **Da sistemare** raccoglie le notizie importanti e le falle gravi nei tuoi progetti; **Falle nelle dipendenze** ha il dettaglio pacchetto per pacchetto, con la versione minima che corregge e un bottone che copia le istruzioni per aggiornare.
- Il testo parte un po' più grande del normale. In Impostazioni ci sono quattro misure; `Ctrl +` e `Ctrl −` ingrandiscono al volo.
- Il logo in alto a sinistra è un piccolo radar: la lancetta gira mentre legge le fonti, e da fermo un arco mostra quanto manca al prossimo controllo.

Si usa tutta da tastiera:

| Tasto | Cosa fa |
|---|---|
| `J` `K` | notizia dopo, notizia prima |
| `Invio` | apre la notizia scelta |
| `E` | segna letta o da leggere |
| `C` | copia il link |
| `/` o `Ctrl+K` | cerca in tutte le notizie |
| `1` `2` `3` | Da leggere, Da sistemare, Tutte |
| `R` | aggiorna adesso |
| `?` | tutte le scorciatoie |

## Avvisi

In **Fonti e impostazioni** incolli un webhook e scegli cosa mandare: solo urgenti, urgenti e importanti, o tutto. Radar riconosce il servizio dall'indirizzo:

- **Discord**: un riquadro per notizia (Components V2) con il colore del livello, titolo, riassunto, motivo e il bottone "Apri". Sei notizie per messaggio, al massimo 24 per controllo, poi un rimando a Radar.
- **Slack**: un blocco per notizia, con il titolo come link.
- **ntfy** (un indirizzo con "ntfy", anche su un server tuo): una notifica sul telefono, con priorità massima se c'è un'urgente.
- **Qualsiasi altro indirizzo**: un POST JSON con `text` in Markdown (va bene per Mattermost e Rocket.Chat) e l'elenco `avvisi` con livello, titolo, link, fonte e motivo, per i tuoi script.

Il **riassunto quotidiano**, se lo accendi, arriva una volta al giorno all'ora scelta (7, 8, 9 o 18): un messaggio solo con quante notizie sono arrivate in 24 ore, quante importanti e le cinque che non hai ancora letto.

Arrivano solo le notizie nuove. Al primo avvio, e alla prima lettura di una fonte appena aggiunta, quello che c'è già conta come arretrato e non parte niente. Se il webhook non risponde, gli avvisi restano in coda e si riprovano al controllo dopo; l'errore si vede in Impostazioni e nel log. La variabile `RADAR_WEBHOOK`, se c'è, vince sul campo delle impostazioni.

## Configurazione

Tutto si cambia dalla finestra, ma `fonti.toml` si può anche scrivere a mano:

```toml
ogni_minuti = 30        # 15, 30, 60 (se manca), 180 o un numero tuo, minimo 5
webhook = "https://discord.com/api/webhooks/..."
avvisa = "importante"   # "urgente", "importante" (se manca) o "tutto"
riassunto = "08:00"     # riassunto quotidiano al webhook; senza, niente riassunto
lingua = "en"           # "it", "en" o una lingua tua in lingue/; senza, quella del sistema
aggiornamenti = false   # non controllare le versioni nuove (se manca: si controlla)
parole = ["nginx", "openssl", "postgresql", "linux kernel"]

[[fonte]]
nome = "Debian Security"
url = "https://www.debian.org/security/dsa"
sezione = "Sicurezza"
allerta = true          # in prima pagina solo le notizie con le tue parole

[[fonte]]
nome = "Gazzetta Ufficiale"
url = "https://www.gazzettaufficiale.it/rss/SG"
sezione = "Leggi"
solo_se = ["privacy", "dati personali"]   # tiene solo i post con queste parole
escludi = ["concorso"]                    # scarta i post con queste parole

[[dipendenze]]
nome = "il mio sito"
lockfile = "C:/progetti/sito/package-lock.json"
ramo = "origin/main"    # facoltativo: legge il lockfile da quel ramo con git
```

Con `ramo` conta il lockfile che è davvero in produzione anche se nella cartella stai lavorando su un altro ramo: Radar fa `git fetch` di quel ramo a ogni controllo e non tocca i tuoi file.

### Progetti dal computer e da GitHub

In **Progetti da controllare** si mescolano le due cose:

- **dal computer**: scrivi la cartella del progetto (o il lockfile), oppure trascina la cartella sulla finestra;
- **da GitHub**: "Collega con GitHub CLI" usa l'accesso di `gh auth login`; senza la CLI incolli un [token in sola lettura](https://github.com/settings/personal-access-tokens/new) con il permesso *Contents: Read-only*. Poi "Mostra i miei repository" e spunti quelli da tenere d'occhio, anche privati. Radar cerca da solo il lockfile (nella radice, in `app/` o in `web/`) e lo legge dall'API a ogni controllo, senza clonare niente.

Il token sta in `github.token`, nella cartella dei dati e fuori da `fonti.toml`: non esce con l'esportazione. "Scollega" lo cancella. La variabile `GITHUB_TOKEN`, se c'è, vince sul file. In `fonti.toml` un progetto GitHub è così:

```toml
[[dipendenze]]
nome = "sito"
github = "utente/sito"
lockfile = "pnpm-lock.yaml"   # percorso dentro il repository
```


Va bene qualsiasi feed RSS, Atom o JSON Feed. Qualche indirizzo utile:

- release di un progetto GitHub: `https://github.com/UTENTE/PROGETTO/releases.atom`
- quasi ogni blog WordPress: `https://SITO/feed/`
- pagine di stato fatte con Statuspage: `https://STATO.SITO/history.atom`
- il catalogo CISA delle falle sfruttate (JSON, Radar lo riconosce da solo): `https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json`

Se una fonte non risponde o non è un feed, in alto compare "1 fonte non risponde" e in Impostazioni la fonte è in rosso con il motivo.

### Passare la configurazione a qualcuno

"Esporta in un file" salva fonti e parole in `radar-fonti.json` nella cartella Download; "Copia" mette lo stesso JSON negli appunti. Il webhook e i progetti non escono: il primo è un segreto, i secondi sono percorsi del tuo computer. Chi lo riceve trascina il file sulla finestra, o lo incolla in Impostazioni: Radar aggiunge solo le fonti e le parole che mancano. Va bene anche un `fonti.toml`.

```sh
radar --esporta radar-fonti.json
radar --importa radar-fonti.json
```

### Dove stanno i dati

In `%APPDATA%\Radar` su Windows, in `~/.config/radar` altrove: `fonti.toml` per la configurazione e `stato.json` per le notizie degli ultimi 30 giorni e cosa hai già letto. Per un'altra cartella: `radar C:\percorso\cartella` oppure la variabile `RADAR_DIR`.

### Mod

Una mod è una cartella dentro `mod/`, nella cartella dei dati, con un file `mod.toml`. Può:

- aggiungere **segnali**: frasi che alzano il livello di una notizia ("ransomware" rende urgente una notizia che tocca le tue parole);
- portare un **pacchetto** di fonti e parole, da aggiungere con un clic;
- eseguire **comandi** quando arrivano notizie, a ogni controllo o al riassunto: il programma riceve un JSON sullo stdin e fa quello che vuoi (mandarlo su Telegram, scriverlo in un file, aprire un ticket).

Le mod partono spente e si accendono una per una in **Fonti e impostazioni → Mod**, che dice in arancione quali eseguono comandi. `radar --prova-mod nome` le prova con dati finti. In [`mod-esempi/`](mod-esempi) ce ne sono tre da copiare: segnali sul ransomware, un pacchetto di fonti di sicurezza italiane, e l'invio a Telegram.

Come farne una, per persone e agenti AI: [AGENTS.md](AGENTS.md).

Se usi [herdr](https://herdr.dev), in [`herdr-mod/radar`](herdr-mod/radar) c'è una mod che controlla le falle dei progetti di ogni space direttamente dentro herdr, senza Radar aperto.

### Aggiornamenti


Una volta al giorno Radar chiede a GitHub qual è l'ultima release (una sola richiesta a `api.github.com`, senza dati tuoi). Se ce n'è una più nuova, in alto compare "Versione X disponibile": un clic scarica l'eseguibile, lo mette al posto di quello in uso e riavvia. Come servizio su Linux si aggiorna e riparte da solo. `radar --aggiorna` fa lo stesso a mano, e `aggiornamenti = false` lo spegne.

### Controllo a finestra chiusa su Windows

`radar.exe --giro` fa un controllo e si chiude. Per farlo ogni ora con l'Utilità di pianificazione:

```powershell
schtasks /Create /TN "Radar" /SC HOURLY /F /TR "C:\percorso\Radar.exe --giro"
```

## Limiti

- Il confronto con le parole è per parole intere, senza capire il senso: una parola troppo comune porta falsi allarmi, e "security" da sola basta a rendere importante una notizia che contiene anche una tua parola.
- Le falle sono calcolate sui lockfile, quindi contano anche i pacchetti usati solo in sviluppo. Per ora solo npm e pnpm.
- Se la finestra e il servizio girano sulla stessa cartella e salvano nello stesso istante, vince l'ultimo e qualche notizia può tornare "da leggere".
- Se un invio a Discord su più messaggi si ferma a metà, al tentativo dopo i primi messaggi possono arrivare due volte.
- Nessuna sincronizzazione tra più computer, a parte esportare e importare la configurazione.
- L'aggiornamento automatico si fida di HTTPS e di GitHub: l'eseguibile scaricato non ha una firma da controllare. Per macOS non c'è un eseguibile pronto, si compila da sorgente.

## Sviluppo

```sh
cargo test
cargo clippy --all-targets
```

| File | Cosa fa |
|---|---|
| `src/motore.rs` | legge fonti e lockfile, decide il livello, tiene lo stato |
| `src/avvisi.rs` | impagina e manda gli avvisi per Discord, Slack, ntfy e JSON |
| `src/finestra.rs` | la finestra ([egui](https://github.com/emilk/egui), icone [Phosphor](https://phosphoricons.com)) |
| `src/lingua.rs` | le lingue: `tr!("testo italiano")` cerca la traduzione in `lang/xx.toml` |
| `src/aggiorna.rs` | controlla l'ultima release e sostituisce l'eseguibile |
| `src/moduli.rs` | le mod: segnali, pacchetti, comandi sugli eventi |
| `src/github.rs` | repository e lockfile dall'API di GitHub |
| `src/main.rs` | sceglie tra finestra, `--giro`, `--servizio` e le altre opzioni |

`cargo test` controlla anche che `lang/en.toml` traduca ogni testo del codice. A ogni release pubblicata, GitHub Actions compila gli eseguibili per Windows e Linux e li attacca alla release.


## Licenza

MIT, vedi [LICENSE](LICENSE).

</details>

<details>
<summary><h2>🇬🇧 English</h2></summary>

Radar reads the RSS and Atom feeds you choose, tells you which items actually concern you and how much they matter, and alerts you on Discord, Slack or your phone when something serious comes in. It also checks your projects' dependencies, on your computer or on GitHub, against the public vulnerability database [OSV](https://osv.dev).

It is a single executable, with no server, account or database: your data stays on your computer. It runs as a window on Windows, Linux and macOS, or as a service on a Linux server without a screen.

![Radar: the three items to look at now on top, with their level and reason; everything else below, by section](docs/radar-en.png)

The interface is in Italian and English; any other language is one file to translate, see [TRANSLATING.md](TRANSLATING.md).

I wrote it to keep up with security advisories, releases and vendor outages without opening twenty sites a day, and without missing the one vulnerability that hits my server among a hundred that don't.

## How it decides

Every item has a level, written out and not just colored, with the reason next to it.

| Level | When | Where you see it |
|---|---|---|
| **Urgent** | one of your words in a vulnerability already being exploited (CISA KEV catalog, "actively exploited", "zero-day"); a critical vulnerability in your lockfiles | on top, red stripe |
| **Important** | one of your words in an alert source, or one of your words together with a signal: "breaking change", "deprecated", "end of life", "security", "CVE", "outage"; a high-severity vulnerability in your lockfiles | on top, orange stripe |
| **Normal** | everything else | below, by section |
| **Background** | alert sources without any of your words | not on the front page; visible in the section |

Your words decide what concerns you, the signals decide how much it weighs. A security item about a product you don't use stays normal. When you change your words, Radar recalculates the items it already has too.

## Install

### Windows

Download `Radar.exe` from the latest [release](../../releases) and open it. It starts empty: add sources from **Sources and settings**, or drag onto the window a configuration file someone gave you.

On Linux with a screen, the same release has `radar-linux-x86_64`.

### Linux server, no screen

The shortest way is the ready-made executable:

```sh
curl -Lo ~/.local/bin/radar https://github.com/thadoom/radar/releases/latest/download/radar-servizio-linux-x86_64
chmod +x ~/.local/bin/radar
radar --servizio
```

To have it as a systemd service that starts on its own, build it with the script:

```sh
git clone https://github.com/thadoom/radar
cd radar
./install.sh "https://discord.com/api/webhooks/..."
```

The script builds Radar without the window, puts it in `~/.local/bin` and starts it as a systemd user service. If it doesn't exist yet, it creates `~/.config/radar/fonti.toml` with the CISA catalog of exploited vulnerabilities as the first source. You need [Rust](https://rustup.rs) 1.85 or newer.

```sh
radar --prova-webhook               # three fake alerts, one per level
journalctl --user -u radar -f       # the service log
loginctl enable-linger $USER        # keep it running after you log out
```

Changes to `fonti.toml` apply from the next check, without restarting.

### From source

```sh
cargo build --release                         # with the window
cargo build --release --no-default-features   # service only, no graphics libraries
```

## The window

- **To read** opens with a sentence about where things stand ("3 things to look at now."), then the urgent and important items, then the rest by section. If nothing new matters, it shows this week's important items you've already read.
- Hovering an item shows its actions: open, copy link, mark as read and **fewer items like this**. The last one opens a menu to remove the word that raised it, keep only items with your words from that source, or pause the source. Clicking the row opens the article.
- **To fix** collects important items and serious vulnerabilities in your projects; **Dependency vulnerabilities** has the package-by-package detail, with the minimum version that fixes it and a button that copies update instructions.
- A source that responds but hasn't published for more than 60 days is marked in orange in the source list ("Nothing new for N days"): sometimes a feed that moved without notice, sometimes just a blog that rarely posts. Only sources that don't respond appear at the top.
- Text starts a little larger than normal. Settings has four sizes; `Ctrl +` and `Ctrl −` zoom on the fly.
- The logo in the top left is a small radar: the hand turns while it reads your sources, and when idle an arc shows how long until the next check.

It works entirely from the keyboard:

| Key | What it does |
|---|---|
| `J` `K` | next, previous item |
| `Enter` | open the selected item |
| `E` | mark read or unread |
| `C` | copy link |
| `/` or `Ctrl+K` | search all items |
| `1` `2` `3` | To read, To fix, All |
| `R` | check now |
| `?` | all shortcuts |

## Alerts

In **Sources and settings** you paste a webhook and choose what to send: urgent only, urgent and important, or everything. Radar recognizes the service from the address:

- **Discord**: one card per item (Components V2) in the level's color, with title, summary, reason and an "Open" button. Six items per message, at most 24 per check, then a pointer to Radar.
- **Slack**: one block per item, with the title as a link.
- **ntfy** (an address containing "ntfy", your own server too): a notification on your phone, at maximum priority if something is urgent.
- **Any other address**: a JSON POST with `text` in Markdown (works for Mattermost and Rocket.Chat) and an `avvisi` list with level, title, link, source and reason, for your own scripts.

The **daily summary**, if you turn it on, arrives once a day at the time you pick (7, 8, 9 or 18): a single message with how many items came in over 24 hours, how many are important, and the five you haven't read yet.

Only new items are sent. On first start, and the first time a newly added source is read, whatever is already there counts as backlog and nothing goes out. If the webhook doesn't respond, alerts stay queued and are retried on the next check; the error shows in Settings and in the log. The `RADAR_WEBHOOK` variable, if set, overrides the settings field.

## Configuration

Everything can be changed from the window, but `fonti.toml` can also be written by hand. The field names are Italian:

```toml
ogni_minuti = 30        # check every 15, 30, 60 (default), 180 minutes or your own number, at least 5
webhook = "https://discord.com/api/webhooks/..."
avvisa = "importante"   # what to send: "urgente", "importante" (default) or "tutto"
riassunto = "08:00"     # daily summary to the webhook; leave it out for none
lingua = "en"           # "it", "en" or your own language in lingue/; leave it out to follow the system
aggiornamenti = false   # don't check for new versions (default: check)
parole = ["nginx", "openssl", "postgresql", "linux kernel"]   # your words

[[fonte]]               # a source
nome = "Debian Security"
url = "https://www.debian.org/security/dsa"
sezione = "Security"
allerta = true          # alert: only items with your words on the front page

[[fonte]]
nome = "EU Official Journal"
url = "https://example.org/feed.xml"
sezione = "Law"
solo_se = ["privacy", "personal data"]   # keep only posts with these words
escludi = ["tender"]                     # drop posts with these words

[[dipendenze]]          # a project to check
nome = "my site"
lockfile = "C:/projects/site/package-lock.json"
ramo = "origin/main"    # optional: read the lockfile from that branch with git
```

With `ramo`, the lockfile that counts is the one actually in production, even if you're working on another branch in that folder: Radar runs `git fetch` on that branch at every check and doesn't touch your files.

### Projects from your computer and from GitHub

**Projects to check** mixes both:

- **from your computer**: type the project folder (or the lockfile), or drag the folder onto the window;
- **from GitHub**: "Connect with GitHub CLI" uses your `gh auth login` session; without the CLI, paste a [read-only token](https://github.com/settings/personal-access-tokens/new) with the *Contents: Read-only* permission. Then "Show my repositories" and tick the ones to watch, private ones too. Radar finds the lockfile by itself (in the root, `app/` or `web/`) and reads it through the API at every check, without cloning anything.

The token lives in `github.token`, in the data folder and outside `fonti.toml`: it never leaves with an export. "Disconnect" deletes it. The `GITHUB_TOKEN` variable, if set, overrides the file. In `fonti.toml` a GitHub project looks like this:

```toml
[[dipendenze]]
nome = "site"
github = "user/site"
lockfile = "pnpm-lock.yaml"   # path inside the repository
```


Any RSS, Atom or JSON Feed works. Some useful addresses:

- a GitHub project's releases: `https://github.com/USER/PROJECT/releases.atom`
- almost any WordPress blog: `https://SITE/feed/`
- status pages made with Statuspage: `https://STATUS.SITE/history.atom`
- the CISA catalog of exploited vulnerabilities (JSON, Radar recognizes it): `https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json`

### Sharing your configuration

"Export to a file" saves sources and words to `radar-fonti.json` in your Downloads folder; "Copy" puts the same JSON on the clipboard. The webhook and projects never leave: the first is a secret, the second are paths on your computer. Whoever receives it drags the file onto the window, or pastes it in Settings: Radar only adds the sources and words that are missing. A `fonti.toml` works too.

```sh
radar --esporta radar-fonti.json
radar --importa radar-fonti.json
```

### Where the data lives

In `%APPDATA%\Radar` on Windows, `~/.config/radar` elsewhere: `fonti.toml` for the configuration and `stato.json` for the last 30 days of items and what you've read. For another folder: `radar C:\path\folder` or the `RADAR_DIR` variable.

### Mods

A mod is a folder inside `mod/`, in the data folder, with a `mod.toml` file. It can:

- add **signals**: phrases that raise an item's level ("ransomware" makes an item that touches your words urgent);
- bring a **pack** of sources and words, added with one click;
- run **commands** when items arrive, after every check or at the daily summary: the program gets a JSON document on stdin and does whatever you want (send it to Telegram, write it to a file, open a ticket).

Mods start switched off and are turned on one by one in **Sources and settings → Mods**, which shows in orange the ones that run commands. `radar --prova-mod name` tests them with fake data. [`mod-esempi/`](mod-esempi) has three to copy: ransomware signals, a pack of Italian security sources, and sending to Telegram.

How to make one, for people and AI agents: [AGENTS.md](AGENTS.md).

If you use [herdr](https://herdr.dev), [`herdr-mod/radar`](herdr-mod/radar) has a mod that checks every space's project for vulnerabilities right inside herdr, without Radar open.

### Updates


Once a day Radar asks GitHub for the latest release (one request to `api.github.com`, with none of your data). If there's a newer one, "Version X available" appears at the top: one click downloads the executable, swaps it for the one in use and restarts. As a Linux service it updates and restarts by itself. `radar --aggiorna` does the same by hand, and `aggiornamenti = false` turns it off.

### Checking with the window closed on Windows

`radar.exe --giro` runs one check and exits. To run it every hour with Task Scheduler:

```powershell
schtasks /Create /TN "Radar" /SC HOURLY /F /TR "C:\path\Radar.exe --giro"
```

## Limits

- Words are matched as whole words, without understanding meaning: a word that's too common brings false alarms, and "security" alone is enough to make an item with one of your words important.
- Vulnerabilities are computed from lockfiles, so packages used only in development count too. Only npm and pnpm for now.
- If the window and the service run on the same folder and save at the same moment, the last one wins and some items may go back to "unread".
- If a multi-message Discord send stops halfway, the first messages may arrive twice on the next attempt.
- No sync between computers, apart from exporting and importing the configuration.
- The automatic update trusts HTTPS and GitHub: the downloaded executable has no signature to check. There's no ready-made executable for macOS; build it from source.

## Development

```sh
cargo test
cargo clippy --all-targets
```

The code is written in Italian, comments included.

| File | What it does |
|---|---|
| `src/motore.rs` | reads sources and lockfiles, decides the level, keeps the state |
| `src/avvisi.rs` | formats and sends alerts for Discord, Slack, ntfy and JSON |
| `src/finestra.rs` | the window ([egui](https://github.com/emilk/egui), [Phosphor](https://phosphoricons.com) icons) |
| `src/lingua.rs` | languages: `tr!("Italian text")` looks up the translation in `lang/xx.toml` |
| `src/aggiorna.rs` | checks the latest release and replaces the executable |
| `src/moduli.rs` | mods: signals, packs, commands on events |
| `src/github.rs` | repositories and lockfiles from the GitHub API |
| `src/main.rs` | picks between the window, `--giro`, `--servizio` and the other options |

`cargo test` also checks that `lang/en.toml` translates every text in the code. For every published release, GitHub Actions builds the Windows and Linux executables and attaches them to the release.

## License

MIT, see [LICENSE](LICENSE).

</details>
