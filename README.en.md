# Radar

Radar reads the RSS and Atom feeds you choose, tells you which items actually concern you and how much they matter, and alerts you on Discord, Slack or your phone when something serious comes in. It also checks your projects' dependencies, on your computer or on GitHub, against the public vulnerability database [OSV](https://osv.dev).

It is a single executable, with no server, account or database: your data stays on your computer. It runs as a window on Windows, Linux and macOS, or as a service on a Linux server without a screen.

![Radar: the three items to look at now on top, with their level and reason; everything else below, by section](docs/radar-en.png)

**[README in italiano](README.md)** · The interface is in Italian and English; any other language is one file to translate, see [TRANSLATING.md](TRANSLATING.md).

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
