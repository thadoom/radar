# Falle nei progetti, dentro herdr

Una mod per [herdr](https://herdr.dev): per ogni space con una cartella su questo computer legge il lockfile npm o pnpm del progetto e chiede le falle note al database pubblico [OSV](https://osv.dev). Non serve Radar aperto, né un webhook.

- **Una riga nella barra laterale**: dice quanti pacchetti hanno falle e in quali progetti, in rosso se ce n'è una grave. Controlla da sola all'avvio e poi ogni ora, e avvisa con un toast quando compare una falla grave nuova.
- **Il pannello** (clic sulla riga, o "Falle nei progetti" nella palette): progetto per progetto i pacchetti con le falle, la gravità e la versione che le corregge. Un clic su un pacchetto apre la falla su OSV. **Sistema con Claude** apre un tab nello space con Claude e le istruzioni per aggiornare.

Il controllo vero lo fa `controlla.mjs` con Node 18 o più recente: `node controlla.mjs <cartella>` stampa il JSON, `node controlla.mjs --prova` controlla i parser.

## Installazione

1. Copia questa cartella in `~/.config/herdr-app/mods/radar`.
2. Nel layout che usi aggiungi il blocco della riga nella barra laterale, dove vuoi:

   ```json
   { "id": "falle", "type": "block", "content": { "mod": "radar", "props": { "view": "barra" } }, "size": { "px": 44 } }
   ```

Senza il blocco la mod funziona lo stesso dalla palette, ma controlla solo quando premi "Controlla ora".

*English: a herdr mod that checks each local space's npm/pnpm lockfile against OSV, shows a sidebar line and a panel, alerts on new serious vulnerabilities, and opens Claude in the space to fix them. No Radar or webhook needed.*
