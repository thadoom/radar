# Mod Telegram

Manda a una chat Telegram le notizie nuove (quelle che arrivano anche al webhook) e il riassunto quotidiano.

1. Su Telegram scrivi a @BotFather, crea un bot e copia il token.
2. Scrivi un messaggio al bot, poi apri `https://api.telegram.org/bot<TOKEN>/getUpdates` e copia il numero in `"chat":{"id": ...}`.
3. Copia `config.esempio.json` in `config.json` e mettici token e chat.
4. Copia questa cartella in `mod/` dentro i dati di Radar e prova: `radar --prova-mod telegram`.
5. Accendila in **Fonti e impostazioni → Mod**.

Serve Python 3, senza pacchetti in più. `config.json` resta sul tuo computer.

*English: sends new items and the daily summary to a Telegram chat. Create a bot with @BotFather, put token and chat id in `config.json` (copy `config.esempio.json`), copy the folder into Radar's `mod/` and test with `radar --prova-mod telegram`.*
