# Open To Do — documento di progetto e handoff per agenti

Ultimo aggiornamento: 2026-12-15

Questo documento descrive lo stato reale del progetto e le decisioni già prese. Va letto prima di modificare il codice, soprattutto prima di toccare persistenza, ordinamento, badge o packaging.

## Scopo

Open To Do è un'app desktop locale per la gestione di attività, pensata come sostituto di Microsoft To Do ma basata su file `todo.txt` e file Markdown leggibili e modificabili dall'esterno.

Obiettivi principali:

- dati locali e interoperabili, senza account o backend proprietario;
- cartella dati scelta dall'utente, eventualmente già sincronizzata con un servizio esterno;
- modifica concorrente ragionevolmente sicura con file esterni;
- UI desktop nativa tramite GPUI Kit;
- badge sulla taskbar su Linux/KDE e Windows.

## Stato attuale

Versione corrente: **1.3.2**. Applicazione funzionante su Linux/KDE Wayland, con release automation predisposta per GitHub.

Funzionalità presenti:

- liste personalizzate e lista predefinita “Attività”;
- viste intelligenti: La mia giornata, Importante, Pianificato, Tutte le attività;
- creazione, modifica, completamento ed eliminazione attività;
- scadenze, ricorrenze, note e passaggi;
- spostamento attività tra liste;
- ricerca su titolo e note;
- ordinamento manuale con drag and drop;
- riordino passaggi con drag and drop;
- importazione automatica di modifiche esterne tramite polling;
- tema chiaro/scuro persistito;
- finestra Impostazioni con versione applicazione;
- backup completi, export portabile e restore sicuro in ZIP;
- badge scadenze;
- server MCP locale in sola lettura su stdio;
- interfaccia localizzata in italiano, spagnolo, inglese, tedesco e francese con rilevamento lingua di sistema;
- controllo aggiornamenti tramite GitHub Releases;
- changelog in `CHANGELOG.md`;
- packaging Linux e Windows con GitHub Release attivata dai tag di versione.

Test automatici attuali: 46, tutti superati.

Il repository locale non è inizializzato come repository Git. Non eseguire operazioni Git senza prima verificare.

## Stack e vincoli

- Linguaggio: Rust 2024.
- Toolchain fissata in `rust-toolchain.toml`: **1.100.1**.
- UI: `gpui-kit = "=0.13.0"`.
- Piattaforme supportate: Linux e Windows.
- Linux: `zbus` per il badge.
- Windows: crate `windows` e `raw-window-handle`.
- MCP: `rmcp = "=3.13.0"` con trasporto stdio e runtime `tokio`.
- Packaging Windows: MSIX.

Non aggiornare `gpui-kit` senza una verifica accurata: l'API degli input, menu, dialoghi e icone è cambiata tra versioni.

## Comandi di sviluppo

Esegui sempre i controlli prima di considerare concluso un intervento:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Cross-check Windows senza linker MSVC:

```bash
rustup target add x86_64-pc-windows-msvc --toolchain 1.100.1
cargo check --target x86_64-pc-windows-msvc
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

Il warning `GNU compiler is not supported for this target` durante il check Windows proviene da `embed-resource` ed è innocuo in questa fase. Il cross-check Windows non esegue il linking: errori come `LNK1181` compaiono solo nella build MSVC reale.

La build Linux richiede anche `fontconfig` e `freetype`; il job release installa `libfontconfig1-dev` e `libfreetype-dev`.

Per eseguire l'app con dati temporanei, non usare solo `HOME`: il crate `dirs` rispetta anche `XDG_DATA_HOME` e `XDG_CONFIG_HOME`.

```bash
mkdir -p /tmp/opencode/open-to-do-home/.local/share/OpenToDo/Liste
mkdir -p /tmp/opencode/open-to-do-home/.config/OpenToDo
HOME=/tmp/opencode/open-to-do-home \
XDG_DATA_HOME=/tmp/opencode/open-to-do-home/.local/share \
XDG_CONFIG_HOME=/tmp/opencode/open-to-do-home/.config \
cargo run
```

Per provare il server MCP senza un client:

```bash
cargo run -- --mcp --data-dir /tmp/opencode/open-to-do-mcp-data
```

Il processo resta in attesa di messaggi JSON-RPC su stdin/stdout.

## Architettura

| File | Responsabilità |
| --- | --- |
| `src/main.rs` | dispatch `--mcp`, bootstrap GPUI, finestra 1280x800, `app_id = "dev.opentodo.OpenToDo"` |
| `src/mcp.rs` | server MCP stdio in sola lettura con tool `list_lists`, `list_tasks`, `get_task` |
| `src/i18n.rs` | stringhe localizzate IT/ES/EN/DE/FR e rilevamento lingua di sistema |
| `src/updates.rs` | controllo versione tramite GitHub Releases con timeout e confronto semver |
| `src/ui.rs` | tutta la UI, viste, dettagli, menu contestuale, drag/drop, watcher, dialoghi |
| `src/model.rs` | `Task`, `Step`, `Recurrence`, `TaskList`, `ViewFilter`, lista predefinita |
| `src/todo_txt.rs` | parsing e serializzazione `todo.txt` e note/passaggi |
| `src/storage.rs` | I/O atomico, snapshot, conflitti, trash, impostazioni |
| `src/transfer.rs` | manifest, hash, backup/export e restore sicuro in ZIP |
| `src/ordering.rs` | modello ordinamento manuale e funzione `move_item_before` |
| `src/badge.rs` | conteggio badge e backend Linux/Windows |
| `assets/` | desktop entry, icone e risorsa finestra Windows |
| `packaging/linux/` | installazione locale, `AppRun` e build AppImage |
| `packaging/windows/` | manifest MSIX, asset e script PowerShell |
| `.github/workflows/release.yml` | build e pubblicazione release GitHub |
| `build.rs` | incorpora `assets/open-to-do.rc` solo su target Windows |
| `CHANGELOG.md` | cronologia versioni e note release |
| `RELEASING.md` | procedura di release e segreti richiesti |
| `README.md` | panoramica, installazione e istruzioni di sviluppo |

Punti di ingresso principali in `src/ui.rs`:

- `OpenToDoApp::new`: carica impostazioni/lista/ordine, crea input e sottoscrizioni;
- `start_watcher`: polling ogni 2 secondi per modifiche esterne e aggiornamento badge;
- `task_row`: riga attività, drag/drop e menu contestuale;
- `details_panel`: pannello destro con scadenza, ricorrenza, passaggi e note;
- `Render::render`: sidebar, lista centrale, stato e pannello dettagli.

## Persistenza

### Percorsi predefiniti

Linux:

- dati: `$XDG_DATA_HOME/OpenToDo/Liste`, normalmente `~/.local/share/OpenToDo/Liste`;
- impostazioni: `$XDG_CONFIG_HOME/OpenToDo/settings.json`, normalmente `~/.config/OpenToDo/settings.json`.

Windows:

- dati: `%LOCALAPPDATA%\OpenToDo\Liste`;
- impostazioni: `%LOCALAPPDATA%\OpenToDo\settings.json`.

La cartella dati può essere cambiata dall'utente con il pulsante “Scegli cartella…”. Il percorso scelto viene salvato in `settings.json`. Se l'apertura della cartella configurata fallisce, l'app ripiega sulla cartella predefinita e scrive l'errore su stderr.

Per compatibilità con il nome precedente, l'app legge ancora impostazioni e cartella dati da `Giorno` quando `OpenToDo` non contiene dati; i nuovi salvataggi usano sempre i percorsi `OpenToDo`. Gli archivi ZIP con manifest `giorno-backup` sono accettati dal restore.

### File dentro la cartella dati

- `<Lista>.txt`: attività in formato todo.txt.
- `<Lista>.notes.md`: note e passaggi indicizzati per ID attività.
- `ordering.json`: ordinamento manuale delle viste intelligenti.
- `.trash/`: liste eliminate, rinominate con timestamp.
- `*.local-conflict-<timestamp>.*`: copia locale creata quando viene rilevato un conflitto.

Ogni file `.txt` non nascosto è considerato una lista. Le liste sono ordinate per nome, senza distinzione tra maiuscole e minuscole.

### Formato attività

Formato supportato:

```text
x 2026-12-11 (A) 2026-12-10 Titolo +progetto @contesto id:... due:2026-12-12 myday:2026-12-11 star:1 rec:1w chiave:valore
```

Campi gestiti dalla UI:

- completamento e data di completamento;
- priorità solo preservata/parsata, non modificabile dalla UI;
- data di creazione;
- titolo;
- progetti `+...` e contesti `@...` solo preservati, non modificabili dalla UI;
- `id`;
- `due`;
- `myday`;
- `star:1`;
- `rec:1d`, `rec:1w`, `rec:1m`, `rec:1y`;
- metadata sconosciuti conservati in `extra`.

L'ID è la chiave delle note. Se un file esterno viene modificato cambiando l'ID di un'attività, le note associate a quell'ID non vengono più collegate.

### Note e passaggi

Formato:

```markdown
<!-- task:ID_ATTIVITA -->

Testo libero della nota.

- [ ] Passaggio aperto
- [x] Passaggio completato
```

Le note vengono serializzate solo per attività che hanno note o passaggi.

### Ordinamento

- Nelle liste personalizzate l'ordine è l'ordine fisico delle righe nel file `.txt`.
- Nelle viste intelligenti l'ordine manuale è in `ordering.json` con chiavi `my-day`, `important`, `planned`, `all`.
- Il drag su una vista intelligente imposta `manual = true` e salva la sequenza di ID.
- “Ordine automatico” ripristina l'ordinamento predefinito.
- Il drag è disabilitato quando la ricerca non è vuota.

### Concorrenza e conflitti

`Storage` mantiene hash degli ultimi contenuti letti/scritti.

Prima di scrivere:

1. confronta il contenuto corrente con l'hash noto;
2. se il file è cambiato esternamente, salva la versione locale in un file `.local-conflict-<timestamp>.*` e restituisce errore;
3. non sovrascrive silenziosamente la modifica esterna.

Gli spostamenti tra liste usano `save_list_pair`, che preflighta entrambi i file e tenta il rollback se una delle scritture fallisce.

Il watcher esterno ricarica liste e ordinamento quando rileva modifiche, ma non fa merge automatico.

## UI e comportamenti da mantenere

- La lista predefinita “Attività” non è eliminabile, né dalla UI né da `Storage`.
- Solo le liste personalizzate mostrano “Elimina lista”.
- L'eliminazione lista usa un alert dialog modale con pulsanti “Annulla” ed “Elimina”; non usare più la conferma “premi di nuovo”.
- Il menu contestuale delle attività deve mantenere icone coerenti con l'operazione.
- “Elimina attività” è un'azione distruttiva e usa lo stile danger.
- Nel pannello passaggi l'area di drop finale è sopra l'input “Aggiungi un passaggio”, non ha testo visibile, è alta 36 px ed è presente solo quando ci sono passaggi.
- Il pannello dettagli è visibile solo con un'attività selezionata e occupa 350 px.
- Un'attività ricorrente completata genera una nuova occorrenza aperta con nuovo ID, scadenza successiva, passaggi azzerati e `myday` vuoto.
- Il testo “OneDrive” è stato rimosso dalla UI per scelta esplicita. Usare formule generiche come “Scegli cartella…”.
- Titolo e note vengono salvati su Invio o blur.
- La finestra Impostazioni mostra nome e versione da `CARGO_PKG_NAME`/`CARGO_PKG_VERSION` nel footer fisso, sempre visibile, gestisce tema e cartella dati, ed espone backup, export portabile e restore.
- Il restore è consentito solo in una cartella nuova o vuota e non sovrascrive mai la cartella dati attiva.

## Badge

Conteggio: tutte le attività non completate con `due <= oggi`, aggregate su tutte le liste.

Linux:

- backend `zbus`;
- interfaccia `com.canonical.Unity.LauncherEntry`;
- URI `application://dev.opentodo.OpenToDo.desktop`;
- thread dedicato con heartbeat di 5 secondi;
- `count-visible` è `false` quando il conteggio è zero.

Windows:

- con identità MSIX usa `BadgeUpdateManager`;
- senza identità MSIX usa `ITaskbarList3::SetOverlayIcon` con icona generata via GDI;
- l'icona overlay usa maschera monocolore e canale alpha;
- il badge nativo viene azzerato al `Drop`.

Altre piattaforme: implementazione no-op.

L'ID desktop deve restare sincronizzato in tutti questi punti:

- `WindowOptions.app_id` in `src/main.rs`;
- nome del file `assets/dev.opentodo.OpenToDo.desktop`;
- `StartupWMClass`;
- `DESKTOP_FILE_ID` in `src/badge.rs`;
- file installato in `~/.local/share/applications/`.

### Verifica badge Linux

```bash
timeout 12s dbus-monitor --session "interface='com.canonical.Unity.LauncherEntry'" \
  > /tmp/opencode/badge-monitor.log 2>&1 &

HOME=/tmp/opencode/open-to-do-home \
XDG_DATA_HOME=/tmp/opencode/open-to-do-home/.local/share \
XDG_CONFIG_HOME=/tmp/opencode/open-to-do-home/.config \
timeout 7s ./target/debug/open-to-do

rg 'application://|int64|boolean' /tmp/opencode/badge-monitor.log
```

Per vedere il badge in KDE, il desktop entry deve essere installato e registrato. La verifica D-Bus conferma l'emissione, non la resa grafica.

## Server MCP

Il server MCP è integrato nello stesso binario e nella stessa AppImage:

```bash
open-to-do --mcp
open-to-do --mcp --data-dir /percorso/cartella/dati
```

- trasporto stdio, nessuna porta e nessuna rete;
- sola lettura: non crea, modifica o elimina file;
- usa `Storage::open_read_only`, che non crea la cartella dati se manca;
- senza `--data-dir` usa la cartella configurata in `settings.json`, con il consueto fallback legacy;
- ogni chiamata rilegge i dati correnti, senza cache persistente.

Tool:

- `list_lists`: elenco liste e conteggi;
- `list_tasks`: filtro per `list`, `view`, `query`, `include_completed`, `limit`;
- `get_task`: dettaglio con note e passaggi.

Le viste accettate sono `my-day`, `important`, `planned`, `all`; `today` è un parametro opzionale in formato ISO. Gli output sono JSON strutturati con annotazione `read_only_hint`.

L'AppImage può essere usata come `command` in un client MCP aggiungendo `--mcp` agli argomenti. Il server non apre finestre né richiede un display e termina quando stdin viene chiuso.

## Build e installazione Linux

Installazione locale usata su questa macchina:

```bash
cargo build --release
mkdir -p /tmp/open-to-do-linux
install -m755 target/release/open-to-do /tmp/open-to-do-linux/open-to-do
install -m644 assets/dev.opentodo.OpenToDo.desktop /tmp/open-to-do-linux/
install -m644 assets/icon.svg /tmp/open-to-do-linux/open-to-do.svg
install -m644 assets/icon.png /tmp/open-to-do-linux/open-to-do.png
install -m755 packaging/linux/install.sh /tmp/open-to-do-linux/install.sh
./tmp/open-to-do-linux/install.sh
```

Lo script installa binario, desktop entry e icone sotto `$HOME/.local`; un altro prefisso può essere passato come primo argomento. Se `kbuildsycoca6` è disponibile, aggiorna la cache KDE.

### AppImage

`packaging/linux/build-appimage.sh` crea un AppDir sotto `target/appimage/`, copia binario, `AppRun`, desktop entry e icona, quindi genera `dist/open-to-do-X.Y.Z-linux-x86_64.AppImage`.

```bash
VERSION=1.3.2 APPIMAGETOOL=/percorso/appimagetool packaging/linux/build-appimage.sh
```

La workflow scarica `appimagetool-x86_64.AppImage` dalla release `continuous` ufficiale e lo esegue con `APPIMAGE_EXTRACT_AND_RUN=1`, così non richiede FUSE nel runner. L'AppImage usa le librerie grafiche e di sistema della distribuzione host.

## Release

La versione corrente è `1.3.2`. Il tag deve essere `vX.Y.Z` e deve corrispondere a `Cargo.toml` e al manifest MSIX `X.Y.Z.0`. La procedura completa è in `RELEASING.md`.

Il push di un tag `vX.Y.Z` avvia `.github/workflows/release.yml`, che verifica l'allineamento di tag, Cargo, MSIX e changelog, esegue i test sul job Linux e pubblica:

- `open-to-do-X.Y.Z-linux-x86_64.AppImage`;
- `open-to-do-X.Y.Z-linux-x86_64.tar.gz`;
- `open-to-do-X.Y.Z-windows-x86_64.zip`;
- `open-to-do-X.Y.Z-windows-x86_64.msix`.

La workflow Windows usa i segreti opzionali `OPEN_TODO_CERTIFICATE_BASE64` e `OPEN_TODO_CERTIFICATE_PASSWORD` per firmare il MSIX. Senza di essi il pacchetto viene comunque creato ma non è attendibile.

## Packaging Windows

File presenti:

- `packaging/windows/AppxManifest.xml`;
- `packaging/windows/Assets/*.png`;
- `packaging/windows/package.ps1`.

Lo script, eseguito su Windows:

1. compila la release;
2. crea il layout MSIX;
3. esegue `makeappx.exe pack`;
4. firma con `signtool.exe` se viene fornito un certificato.

Esempio:

```powershell
.\packaging\windows\package.ps1 -CertificatePath C:\cert\open-to-do.pfx -CertificatePassword "..."
```

Limiti attuali:

- il packaging non è mai stato eseguito su Windows;
- il runtime Windows, incluso il badge nativo e il fallback GDI, è stato solo compilato in cross-check, non provato;
- `Publisher="CN=OpenToDo"` nel manifest deve corrispondere al certificato usato per la firma;
- senza certificato attendibile il pacchetto non è installabile normalmente.

## Test manuali consigliati

Usa sempre dati temporanei per non toccare i dati reali.

1. Creazione lista, rinomina non supportata, eliminazione lista custom con alert.
2. Verifica che “Attività” non mostri il pulsante di eliminazione.
3. Aggiunta attività in ogni vista intelligente e controllo dei campi assegnati.
4. Completamento attività semplice e ricorrente.
5. Drag attività in lista e in vista intelligente; “Ordine automatico”.
6. Drag passaggi, incluso drop finale sopra l'input.
7. Modifica esterna di un `.txt` mentre l'app è aperta: deve comparire la sincronizzazione.
8. Conflitto: modifica esterna e tentativo di salvataggio locale; deve nascere `.local-conflict-*`.
9. Eliminazione lista: file e note devono finire in `.trash`.
10. Badge: valori 0, scadenze odierne, scadute, attività completate escluse.
11. Cambio cartella dati con “Scegli cartella…” e persistenza dopo riavvio.
12. Tema scuro e sua persistenza.
13. Backup completo e export portabile: il backup deve includere `.trash` e copie di conflitto, l'export no.
14. Restore rifiutato su cartella attiva o non vuota e accettato su cartella nuova o vuota.
15. Installazione Linux da archivio con `install.sh` in un prefisso temporaneo.
16. Avvio dell'AppImage su Linux, con e senza FUSE tramite `--appimage-extract-and-run`.
17. MCP: `initialize`, `tools/list` e le tre tool con un client o JSON-RPC manuale; verificare che non vengano creati file e che `--data-dir` abbia precedenza.

## Insidie note

- L'enum `IconName` importato da `gpui_kit::component` contiene solo il set di icone predefinito, non l'intero catalogo Lucide. Se serve un'icona non presente, aggiungere una dipendenza diretta a `gpui-kit-assets` e usare il suo enum completo, oppure scegliere un'icona del set predefinito. Non assumere che tutti i nomi Lucide esistano.
- Non impostare solo `HOME` nei test: `dirs` usa anche le variabili XDG.
- Non aggiornare manualmente `ordering.json` mentre l'app è aperta senza aspettarsi un rilevamento esterno.
- La lista predefinita viene creata automaticamente solo quando la cartella dati non contiene alcun `.txt`. Se viene cancellata esternamente mentre esistono altre liste, non viene ricreata automaticamente.
- Non ci sono rename di lista, account, sync cloud o merge dei conflitti.
- La ricerca considera titolo e note, non passaggi, progetti o contesti.
- Il server MCP è deliberatamente in sola lettura; non aggiungere scritture senza introdurre preflight e gestione conflitti coerenti con `Storage`.
- L'app non è un repository Git in questa workspace.

## Prossimi passi plausibili

1. Provare davvero il pacchetto MSIX su Windows, inclusi badge nativo e fallback.
2. Aggiungere un certificato di firma e istruzioni di distribuzione Windows.
3. Valutare supporto badge su GNOME o ambienti senza `Unity.LauncherEntry`.
4. Valutare rename lista e merge assistito dei conflitti.
5. Valutare packaging Linux alternativo (Flatpak o pacchetto distro).
6. Valutare tool MCP di scrittura con conferma, preflight e gestione dei conflitti.
