"""Mod Telegram per Radar: legge il JSON di Radar dallo stdin e lo manda a una chat con un bot.

Prima di accenderla:
1. crea un bot con @BotFather e copia il token;
2. scrivi al bot, poi apri https://api.telegram.org/bot<TOKEN>/getUpdates e copia "chat":{"id": ...};
3. copia config.esempio.json in config.json, accanto a questo file, e mettici token e chat.
Prova: radar --prova-mod telegram
"""
import json
import pathlib
import sys
import urllib.error
import urllib.request
from html import escape

QUI = pathlib.Path(__file__).parent
PALLINO = {"urgente": "🔴", "importante": "🟠", "da leggere": "⚪"}


def configurazione():
    try:
        c = json.loads((QUI / "config.json").read_text(encoding="utf-8"))
        return c["token"], c["chat"]
    except (OSError, KeyError, ValueError):
        sys.exit("manca config.json con token e chat: copia config.esempio.json")


def messaggio(dati):
    righe = []
    if dati.get("titolo"):  # il riassunto ha un titolo, le notizie no
        righe.append(f"<b>{escape(dati['titolo'])}</b>\n")
    for a in dati.get("avvisi", [])[:10]:  # Telegram tiene 4096 caratteri a messaggio
        titolo = escape(a["titolo"])
        if a.get("link", "").startswith("http"):
            titolo = f'<a href="{escape(a["link"], quote=True)}">{titolo}</a>'
        riga = f'{PALLINO.get(a["livello"], "⚪")} <b>{escape(a["fonte"])}</b>\n{titolo}'
        if a.get("perche"):
            riga += f'\n<i>{escape(" · ".join(a["perche"]))}</i>'
        righe.append(riga)
    return "\n\n".join(righe)[:4000]


def main():
    dati = json.loads(sys.stdin.read() or "{}")
    testo = messaggio(dati)
    if not testo:
        return
    token, chat = configurazione()
    corpo = json.dumps({"chat_id": chat, "text": testo, "parse_mode": "HTML", "disable_web_page_preview": True}).encode()
    richiesta = urllib.request.Request(f"https://api.telegram.org/bot{token}/sendMessage", corpo, {"Content-Type": "application/json"})
    try:
        urllib.request.urlopen(richiesta, timeout=20)
    except urllib.error.HTTPError as e:
        sys.exit(f"Telegram risponde {e.code}: {e.read().decode(errors='replace')[:200]}")


if __name__ == "__main__":
    main()
