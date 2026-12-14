# Open To Do

Open To Do è un'applicazione desktop locale per gestire attività e liste, pensata come alternativa a Microsoft To Do ma basata su file `todo.txt` e Markdown leggibili e modificabili anche con altri programmi.

I dati restano sul computer: non servono account, non c'è un backend proprietario e non viene inviato nulla in rete.

## Caratteristiche

- liste personalizzate e lista predefinita “Attività”;
- viste intelligenti: La mia giornata, Importante, Pianificato e Tutte le attività;
- creazione, modifica, completamento ed eliminazione delle attività;
- scadenze, ricorrenze, note e passaggi;
- spostamento delle attività tra liste;
- ricerca su titolo e note;
- ordinamento manuale con drag and drop;
- importazione automatica delle modifiche fatte ai file dall'esterno;
- tema chiaro e scuro;
- badge delle scadenze su Linux/KDE e Windows;
- backup completi, export portabili e ripristino verificato in ZIP;
- server MCP locale in sola lettura per assistenti e client compatibili;
- compatibilità con le installazioni precedenti dell'app.

## Piattaforme

Linux è la piattaforma principale e viene usata su KDE Wayland. Windows è supportato a livello di build e packaging, ma il runtime e il pacchetto MSIX non sono ancora stati provati su una macchina Windows reale.

## Installazione

### AppImage (Linux)

Dalla pagina delle release scarica `open-to-do-X.Y.Z-linux-x86_64.AppImage`, poi:

```bash
chmod +x open-to-do-X.Y.Z-linux-x86_64.AppImage
./open-to-do-X.Y.Z-linux-x86_64.AppImage
```

L'AppImage non richiede installazione. Se il sistema non dispone di FUSE, avviala con:

```bash
./open-to-do-X.Y.Z-linux-x86_64.AppImage --appimage-extract-and-run
```

Per integrarla nel menu applicazioni puoi usare uno strumento compatibile con AppImage oppure il desktop entry incluso nell'archivio Linux. L'integrazione è necessaria anche per visualizzare il badge delle scadenze su KDE.

### Archivio Linux

In alternativa puoi usare `open-to-do-X.Y.Z-linux-x86_64.tar.gz`, che contiene binario, desktop entry, icone e script di installazione:

```bash
tar -xzf open-to-do-X.Y.Z-linux-x86_64.tar.gz
./open-to-do/install.sh
```

Il percorso predefinito è `$HOME/.local`. Un altro prefisso può essere passato come primo argomento:

```bash
./open-to-do/install.sh /tmp/open-to-do-prefix
```

### Windows

- `open-to-do-X.Y.Z-windows-x86_64.zip`: eseguibile portabile.
- `open-to-do-X.Y.Z-windows-x86_64.msix`: pacchetto MSIX, installabile solo se firmato con un certificato attendibile sul computer di destinazione.

## Dati e privacy

I percorsi predefiniti sono:

- Linux, dati: `$XDG_DATA_HOME/OpenToDo/Liste`, normalmente `~/.local/share/OpenToDo/Liste`;
- Linux, impostazioni: `$XDG_CONFIG_HOME/OpenToDo/settings.json`;
- Windows, dati: `%LOCALAPPDATA%\OpenToDo\Liste`;
- Windows, impostazioni: `%LOCALAPPDATA%\OpenToDo\settings.json`.

La cartella dati può essere cambiata dalla finestra Impostazioni. Può essere una cartella già sincronizzata con un servizio esterno.

Nella cartella dati:

- `<Lista>.txt` contiene le attività in formato `todo.txt`;
- `<Lista>.notes.md` contiene note e passaggi indicizzati per ID;
- `ordering.json` conserva l'ordinamento manuale delle viste intelligenti;
- `.trash/` raccoglie le liste eliminate;
- i file `.local-conflict-<timestamp>.*` sono copie di sicurezza create in caso di modifica concorrente.

Le installazioni precedenti che usavano il nome Giorno vengono lette automaticamente se `OpenToDo` è ancora vuota. I nuovi salvataggi usano sempre i percorsi `OpenToDo`.

### Backup, export e ripristino

- Il **backup completo** include tutti i file gestiti, compresi `.trash` e le copie di conflitto.
- L'**export portabile** include solo dati e impostazioni utili per il trasferimento.
- Il **ripristino** accetta solo una cartella nuova o vuota e non sovrascrive mai la cartella dati attiva.

Gli archivi sono ZIP con manifest e checksum SHA-256; sono accettati anche gli archivi legacy con manifest `giorno-backup`.

## Server MCP

Open To Do include un server [MCP](https://modelcontextprotocol.io/) locale in sola lettura, avviabile dallo stesso binario o dalla stessa AppImage:

```bash
open-to-do --mcp
```

Il server comunica su `stdin`/`stdout`, non apre porte e non invia dati in rete. Usa la cartella dati configurata nell'app; per indicarne un'altra:

```bash
open-to-do --mcp --data-dir /percorso/alla/cartella/dati
```

Tool disponibili:

- `list_lists`: elenca le liste con conteggi di attività aperte, completate, scadute, per “La mia giornata” e “Importante”;
- `list_tasks`: filtra per lista, vista, testo e stato di completamento;
- `get_task`: restituisce tutti i dettagli di un'attività, comprese note e passaggi.

La modalità MCP non crea, modifica o elimina file. Ogni chiamata rilegge i dati correnti, quindi le modifiche fatte nell'app sono visibili senza riavviare il server. Il server non invia dati in rete; i risultati vengono consegnati al client MCP che hai configurato.

Esempio di configurazione per un client MCP:

```json
{
  "mcpServers": {
    "open-to-do": {
      "command": "/home/tuo-utente/.local/bin/open-to-do",
      "args": ["--mcp"]
    }
  }
}
```

Con l'AppImage puoi usare il percorso del file `.AppImage` come `command` e aggiungere `"--mcp"` negli argomenti.

## Sviluppo

Requisiti:

- Rust, versione fissata da `rust-toolchain.toml` (1.100.1);
- `pkg-config` e le dipendenze native elencate in `.github/workflows/release.yml`;
- su Linux, un ambiente grafico Wayland o X11.

Comandi principali:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
```

Per avviare l'app con dati temporanei:

```bash
mkdir -p /tmp/open-to-do-home/.local/share/OpenToDo/Liste
mkdir -p /tmp/open-to-do-home/.config/OpenToDo
HOME=/tmp/open-to-do-home \
XDG_DATA_HOME=/tmp/open-to-do-home/.local/share \
XDG_CONFIG_HOME=/tmp/open-to-do-home/.config \
cargo run
```

### Creare un'AppImage localmente

```bash
cargo build --release --locked
curl -fL -o /tmp/appimagetool \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x /tmp/appimagetool
VERSION=1.2.0 APPIMAGETOOL=/tmp/appimagetool packaging/linux/build-appimage.sh
```

Il file viene creato in `dist/open-to-do-1.2.0-linux-x86_64.AppImage`.

## Struttura del progetto

| Percorso | Contenuto |
| --- | --- |
| `src/` | modello, persistenza, UI, badge, trasferimento dati e server MCP |
| `assets/` | desktop entry, icone e risorse Windows |
| `packaging/linux/` | installazione locale, `AppRun` e build AppImage |
| `packaging/windows/` | manifest MSIX, asset e script PowerShell |
| `.github/workflows/release.yml` | build e pubblicazione delle release |
| `CHANGELOG.md` | cronologia delle versioni |
| `RELEASING.md` | procedura di release |
| `AGENTS.md` | note tecniche e vincoli di progetto |

## Limiti attuali

- non esistono account, sincronizzazione cloud proprietaria o merge automatico dei conflitti;
- non è supportato il rename delle liste;
- la ricerca considera titolo e note, non i passaggi;
- il packaging Windows e il badge nativo Windows devono ancora essere verificati su hardware reale;
- il badge Linux richiede un ambiente che supporti `com.canonical.Unity.LauncherEntry`, come KDE;
- l'AppImage usa le librerie grafiche e di sistema della distribuzione host;
- il server MCP è attualmente in sola lettura: creazione, modifica e completamento arriveranno in un secondo momento.

## Licenza

Open To Do è distribuito con licenza MIT.
