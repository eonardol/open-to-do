# Changelog

## [1.2.0] - 2026-12-14

### Modifiche

- Rimosso "Apri dettagli" dal menu contestuale delle attività: il pannello dettagli si apre selezionando direttamente l'attività.

## [1.1.0] - 2026-12-14

### Modifiche

- Rinnovata l'icona dell'applicazione con una spunta stilizzata, ispirata a Microsoft To Do ma con colori, proporzioni e smussi originali.
- Aggiornati gli asset Windows (tile MSIX e icona) e il colore di sfondo del pacchetto.
- La versione portabile per Windows non apre più una finestra console (DOS) all'avvio: il binario usa il sottosistema grafico e la modalità MCP su stdio continua a funzionare.

## [1.0.0] - 2026-12-11

### Aggiunte

- Prima release pubblica con il nome Open To Do.
- Gestione locale di liste e attività in formato todo.txt, con note e passaggi Markdown.
- Viste intelligenti, ricerca, scadenze, ricorrenze, importanza e ordinamento manuale.
- Tema chiaro e scuro, cartella dati configurabile e badge delle scadenze.
- Finestra Impostazioni con numero di versione.
- Backup completi ed esportazioni portabili in ZIP con manifest e checksum SHA-256.
- Ripristino verificato in una cartella nuova o vuota, senza sovrascrivere i dati correnti.
- Compatibilità con archivi, impostazioni e dati delle precedenti installazioni Giorno.
- Server MCP locale in sola lettura su stdio, integrato nel binario e nell'AppImage.
- Pacchetti release per Linux x86_64 e Windows x86_64: AppImage, archivio con installer, ZIP portabile e MSIX con firma opzionale.
