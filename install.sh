#!/bin/sh
# Installa Radar su Linux senza finestra, come servizio systemd dell'utente.
# Uso: ./install.sh            (poi metti il webhook in ~/.config/radar/fonti.toml)
#      ./install.sh URL        (scrive già il webhook al primo avvio)
set -eu
qui=$(cd "$(dirname "$0")" && pwd)
dati="${XDG_CONFIG_HOME:-$HOME/.config}/radar"

command -v cargo >/dev/null || { echo "Serve Rust 1.85 o più recente: https://rustup.rs"; exit 1; }
cargo install --path "$qui" --no-default-features --locked --root "$HOME/.local"

mkdir -p "$dati" "$HOME/.config/systemd/user"
if [ ! -f "$dati/fonti.toml" ]; then
  cat > "$dati/fonti.toml" <<TOML
# Fonti, parole e avvisi di Radar. Le modifiche valgono dal prossimo controllo, senza riavviare.
ogni_minuti = 60
webhook = "${1:-}"
avvisa = "importante"   # "urgente", "importante" o "tutto"
parole = ["linux kernel", "openssl", "nginx"]

[[fonte]]
nome = "CISA, falle sfruttate"
url = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json"
sezione = "Sicurezza"
tipo = "kev"
allerta = true
TOML
  echo "Creato $dati/fonti.toml con una fonte di esempio: aggiungi le tue."
fi

cp "$qui/contrib/radar.service" "$HOME/.config/systemd/user/radar.service"
systemctl --user daemon-reload
systemctl --user enable --now radar

echo
echo "Radar gira. Log: journalctl --user -u radar -f"
echo "Prova il webhook: ~/.local/bin/radar --prova-webhook"
echo "Per tenerlo acceso anche senza essere collegato: loginctl enable-linger $USER"
