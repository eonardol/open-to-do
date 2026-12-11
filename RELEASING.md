# Release

La versione è mantenuta in tre punti sincronizzati:

- `Cargo.toml`, nel formato SemVer `X.Y.Z`;
- `packaging/windows/AppxManifest.xml`, nel formato MSIX `X.Y.Z.0`;
- `CHANGELOG.md`, con una sezione `## [X.Y.Z] - AAAA-MM-GG`.

La stessa versione è mostrata nella finestra Impostazioni tramite `CARGO_PKG_VERSION`.

## Preparare una release

1. Aggiornare la versione in Cargo e nel manifest MSIX.
2. Documentare tutte le novità nella sezione corrispondente del changelog.
3. Eseguire `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` e `cargo build --release`.
4. Eseguire anche `cargo check --target x86_64-pc-windows-msvc` e il Clippy per lo stesso target.
5. Verificare il server MCP con `open-to-do --mcp --data-dir <cartella temporanea>` e un client o JSON-RPC manuale.
6. Creare e pubblicare il tag `vX.Y.Z`.

Il push del tag avvia `.github/workflows/release.yml`. La workflow verifica che tag, Cargo, MSIX e changelog siano allineati, compila i due target e pubblica una GitHub Release usando la sezione del changelog come note.

## Artefatti

Per la versione `X.Y.Z` vengono pubblicati:

- `open-to-do-X.Y.Z-linux-x86_64.AppImage`: applicazione avviabile senza installazione;
- `open-to-do-X.Y.Z-linux-x86_64.tar.gz`: binario, desktop entry, icone e script `install.sh`;
- `open-to-do-X.Y.Z-windows-x86_64.zip`: eseguibile Windows portabile;
- `open-to-do-X.Y.Z-windows-x86_64.msix`: pacchetto MSIX.

L'AppImage può essere avviata direttamente, oppure con `--appimage-extract-and-run` se FUSE non è disponibile.

L'archivio Linux può essere installato per l'utente corrente con:

```bash
tar -xzf open-to-do-X.Y.Z-linux-x86_64.tar.gz
./open-to-do/install.sh
```

Il percorso predefinito è `$HOME/.local`; è possibile passare un altro prefisso come primo argomento di `install.sh`.

Per creare l'AppImage localmente:

```bash
cargo build --release --locked
VERSION=X.Y.Z APPIMAGETOOL=/percorso/appimagetool packaging/linux/build-appimage.sh
```

## Firma MSIX

Senza certificato la workflow genera comunque il MSIX, ma Windows non lo considera firmato e attendibile. Per firmarlo automaticamente configurare questi segreti GitHub Actions:

- `OPEN_TODO_CERTIFICATE_BASE64`: contenuto Base64 del certificato PFX;
- `OPEN_TODO_CERTIFICATE_PASSWORD`: password del certificato.

Il subject del certificato deve corrispondere a `Publisher="CN=OpenToDo"` nel manifest. Il certificato deve inoltre essere attendibile sui computer di destinazione.

Per creare il pacchetto localmente su Windows:

```powershell
.\packaging\windows\package.ps1 -CertificatePath C:\cert\open-to-do.pfx -CertificatePassword "..."
```

Omettere i due parametri per generare un MSIX senza firma.
