# Translating Radar

Radar's interface is written in Italian. Every other language is one TOML file that maps each Italian sentence to its translation. You don't need Rust to add one, and you can try it without recompiling.

The template is [`lang/en.toml`](lang/en.toml): it contains every text in the program, grouped by where it appears.

## Add a language

1. Copy `lang/en.toml` to `lang/xx.toml`, where `xx` is the language code (`de`, `fr`, `es`, `pt-br`...).
2. Set `_nome` to the language's name written in that language: `_nome = "Deutsch"`. This is what appears in the language picker.
3. Translate the **right-hand side** of every line. Leave the left-hand side alone: it is the Italian text the code looks up.

   ```toml
   "Da leggere" = "Zu lesen"
   "{n} notizie" = "{n} Meldungen"
   ```

4. Try it: put the file in the `lingue` folder next to `fonti.toml` (`%APPDATA%\Radar\lingue\` on Windows, `~/.config/radar/lingue/` on Linux), open Radar, and pick the language in **Sources and settings**. It switches right away.
5. Open a pull request with `lang/xx.toml` and one line in `src/lingua.rs`, in the `INCLUSE` list:

   ```rust
   const INCLUSE: [(&str, &str); 2] = [("en", include_str!("../lang/en.toml")), ("de", include_str!("../lang/de.toml"))];
   ```

   `cargo test` checks that the file is valid and that the placeholders match.

## Rules

- **Keep `{placeholders}` exactly as they are**: `{n}`, `{f}`, `{data}`... They are replaced with numbers and names. You can move them inside the sentence.
- **`{i}` followed by two spaces** is an icon: keep it at the start with the two spaces.
- **Months and days** are one line of words separated by single spaces, in order (January to December, Monday to Sunday). Don't add commas.
- **Keyboard keys** inside brackets, like `(Esc)` or `(E)`, stay the same: the shortcuts don't change with the language.
- A line you don't translate yet can stay out of the file: Radar shows the Italian text for it.
- Keep it short. The interface has little room and most labels are one or two words.

## When the program changes

If a new version adds or changes texts, `cargo test` fails and lists them under `lang/en.toml`. The English file is always complete, so comparing yours with it shows what is missing.
