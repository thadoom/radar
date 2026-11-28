# Radar

Radar legge i feed RSS e Atom che scegli, ti dice quali notizie ti riguardano davvero e quanto pesano, e ti avvisa su Discord, Slack o sul telefono quando arriva qualcosa di serio. Controlla anche le dipendenze dei tuoi progetti, sul computer o su GitHub, nel database pubblico delle falle [OSV](https://osv.dev).

È un solo eseguibile, senza server, account o database: i dati restano sul tuo computer. Gira come finestra su Windows, Linux e macOS, oppure come servizio su un server Linux senza schermo.

![Radar: in cima le tre notizie da guardare subito, con il livello e il motivo; sotto il resto per sezione](docs/radar.png)

**[English README](README.en.md)** · L'interfaccia è in italiano e in inglese; un'altra lingua è un file da tradurre, vedi [TRANSLATING.md](TRANSLATING.md).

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
