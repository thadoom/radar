# AGENTS.md

Guide for people and AI coding agents who want to **make a mod** for Radar or **change Radar itself**. If you are an agent: read this whole file before writing anything, and follow the checklists at the end of each part.

Radar is a Rust desktop app ([egui](https://github.com/emilk/egui)) and headless service that reads RSS/Atom feeds, ranks every item as urgent / important / normal, and sends alerts to webhooks. The code, identifiers and comments are in **Italian**; the interface is translated (see [TRANSLATING.md](TRANSLATING.md)).

## Part 1: making a mod

A mod is a folder with a `mod.toml` file inside the `mod` folder of Radar's data directory:

| System | Data directory |
|---|---|
| Windows | `%APPDATA%\Radar\mod\<your-mod>\` |
| Linux, macOS | `~/.config/radar/mod/<your-mod>/` |
| Custom | `$RADAR_DIR/mod/<your-mod>/` |

The **folder name is the mod's id**: it is what Radar stores in `fonti.toml` (`mod_accese = ["your-mod"]`) when the user switches it on. Use lowercase letters, digits and dashes.

Mods start **switched off**. The user turns them on in **Sources and settings → Mods**, where Radar shows what each one brings and warns, in orange, when a mod runs commands.

A mod can do any mix of three things.

### 1. Signals: words that raise an item's level

```toml
nome = "Ransomware"
descrizione = "Makes ransomware urgent when it touches your words."
autore = "your name"
versione = "1.0"

[[segnale]]
nome = "ransomware"                       # label shown next to the item
frasi = ["ransomware", "lockbit", "akira"] # whole words or phrases, case-insensitive
livello = "urgente"                       # "urgente", "importante", or leave it out
anche_senza_parole = false                # true = apply even without the user's words
```

How Radar uses them:

- Every matching signal is added to the item's labels ("why: nginx · ransomware").
- A signal **without** `livello` counts like Radar's built-in signals (`security`, `breaking change`...): one of the user's words plus any signal makes the item *important*.
- A signal **with** `livello` sets that level as a minimum, but only if the item contains one of the user's words, unless `anche_senza_parole = true`. A signal never lowers a level.
- Matching is on whole words: `"cve"` matches `CVE-2026-1234` but not `cvent`. Keep phrases specific; a common word floods the user with false alarms.

### 2. A pack of sources and words

```toml
parole = ["spid", "pec"]   # words to follow

[[fonte]]
nome = "CERT-AGID"                      # unique name: it is part of each item's key
url = "https://cert-agid.gov.it/feed/"  # RSS, Atom or JSON Feed
sezione = "Security"                    # menu section; reuse common ones
allerta = true                          # only items with the user's words on the front page
# optional: solo_se = [...], escludi = [...], tipo = "kev" for the CISA KEV JSON catalog
```

Nothing is added automatically: the user presses **Add sources and words** on the mod's row. Radar skips sources whose URL is already there and words already followed. **Check every feed URL** before publishing (download it and make sure it is XML, or JSON for `tipo = "kev"`).

### 3. Commands: run a program on events

```toml
[[comando]]
quando = "notizie"            # "notizie", "giro" or "riassunto"
esegui = "python telegram.py" # run through cmd /C (Windows) or sh -c (elsewhere)
```

When an event happens, Radar runs `esegui` **in the mod's folder**, writes one JSON document to its **stdin** and closes it. The environment has `RADAR_MOD` set to the mod's id.

| `quando` | When | JSON |
|---|---|---|
| `notizie` | new items reached the user's alert threshold (the same ones that go to the webhook) | `evento`, `mod`, `avvisi` |
| `giro` | after every check, even with nothing new | `evento`, `mod`, `nuove`, `falle`, `fonti_rotte` |
| `riassunto` | once a day at the time chosen for the daily summary (only if the user turned it on) | `evento`, `mod`, `titolo`, `avvisi` |

```json
{
  "evento": "notizie",
  "mod": "telegram",
  "avvisi": [
    {
      "livello": "urgente",
      "titolo": "CVE-2026-0001 nginx: heap overflow",
      "link": "https://nvd.nist.gov/vuln/detail/CVE-2026-0001",
      "fonte": "CISA KEV",
      "perche": ["nginx", "exploited"],
      "testo": "Summary of the item, at most 400 characters."
    }
  ]
}
```

- `livello` is always one of `urgente`, `importante`, `da leggere`, whatever the interface language: compare against these values.
- `perche` holds the user's words and the signal labels, already translated into the interface language.
- **Exit code 0** means success. Anything else is an error: Radar shows the last line of stderr under the mod in Settings (and in the service log). Print a clear, short reason on stderr before exiting.
- A command that runs longer than **60 seconds** is killed. Do network calls with a timeout.
- Commands run with the user's permissions. Never delete files outside the mod's folder, never send data anywhere the mod's description doesn't say.
- Secrets (bot tokens, API keys) go in a file inside the mod folder that you **don't ship**, for example `config.json` next to a `config.esempio.json` with placeholders, plus a `.gitignore`.
- Prefer languages the user already has: Python 3 with the standard library only, a shell script, or PowerShell. Don't require `pip install`.

### Testing a mod

```sh
radar --prova-mod <folder-name>
```

It reads the mod even if it is switched off, prints what it brings, runs each command with fake data for its event, and prints `ok` or `NO` with the error. The exit code is 0 only if every command succeeded. Then switch the mod on in Settings and press **Check now**.

### Examples

[`mod-esempi/`](mod-esempi) has three mods to copy:

- `ransomware`: signals only.
- `sicurezza-italia`: a pack of verified Italian security feeds and words.
- `telegram`: commands, sending new items and the daily summary to a Telegram chat with a bot (Python, standard library).

### Checklist for a mod

- [ ] `mod.toml` has `nome`, `descrizione` (one sentence: what it does for the user), `autore`, `versione`.
- [ ] The folder name is lowercase with dashes.
- [ ] Every feed URL was downloaded and parses.
- [ ] Signals use specific phrases; `anche_senza_parole = true` only when the topic is always relevant.
- [ ] Commands exit 0 on success, print one clear line on stderr on failure, finish well under 60 seconds.
- [ ] No secrets in the folder you share; a `config.esempio.json` (or similar) shows what to fill in.
- [ ] `radar --prova-mod <name>` prints `ok` for every command (with real credentials).
- [ ] A short README in the mod folder if setup takes more than one step.

To share a mod, zip its folder, or open a pull request that adds it to `mod-esempi/`.

## Part 2: changing Radar

### Layout

| File | What it does |
|---|---|
| `src/main.rs` | command-line options, then window or service |
| `src/motore.rs` | config (`fonti.toml`), state (`stato.json`), reading feeds and lockfiles, levels, the check (`giro`) |
| `src/avvisi.rs` | webhook formatting: Discord Components V2, Slack, ntfy, generic JSON |
| `src/moduli.rs` | mods: loading, signals, running commands |
| `src/github.rs` | GitHub API: repositories and lockfiles |
| `src/aggiorna.rs` | self-update from GitHub releases |
| `src/lingua.rs` | `tr!()` and language files |
| `src/finestra.rs` | the whole window (egui): title bar, menu, pages, settings, components |
| `lang/en.toml` | English, and the template for other languages |
| `assets/linguaggi/` | programming-language logos (Simple Icons, CC0), white SVG tinted at runtime |

### Rules

1. **Every user-visible text goes through `tr!("Italian text")`**, with named placeholders: `tr!("{n} items", n = count)`. Then add the English line to `lang/en.toml`. `cargo test` fails if a key is missing, unused, or has different placeholders.
2. Keep the code in Italian (names, comments, commit messages) like the rest of the repo.
3. Colors, sizes and durations are constants at the top of `finestra.rs` (`ACCENT`, `MUTED`, `HOVER`, `CAMBIO`...). Don't write colors or durations inline.
4. Animations: 120-220 ms, ease-out, no bounces, use `animate_bool_with_time` / `animate_value_with_time`.
5. The service build has no window: anything in `motore.rs`, `avvisi.rs`, `moduli.rs` must not depend on egui. Check with `cargo check --no-default-features`.
6. Network calls in the window run in a thread with an `mpsc` channel (see `lavora_github`, `avvia`); the UI never blocks.
7. Secrets never go in `fonti.toml` (it can be exported): see how `github.token` is kept apart.
8. Don't add a dependency for something a few lines can do.

### Checks before a pull request

```sh
cargo test
cargo clippy --all-targets
cargo clippy --no-default-features
```

All three must be clean. If you changed the window, run it and look at the pages you touched, in Italian and in English (Settings → Language).
