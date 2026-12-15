use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::i18n::{Key, tr, trf};

const FORMAT: &str = "open-to-do-backup";
const LEGACY_FORMAT: &str = "giorno-backup";
const FORMAT_VERSION: u32 = 1;
const MAX_ENTRIES: usize = 4096;
const MAX_ENTRY_SIZE: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_SIZE: u64 = 512 * 1024 * 1024;
const MAX_MANIFEST_SIZE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchiveKind {
    Backup,
    Export,
}

impl ArchiveKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Backup => tr(Key::ArchiveKindBackup),
            Self::Export => tr(Key::ArchiveKindExport),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArchiveOptions {
    pub kind: ArchiveKind,
    pub include_recovery: bool,
    pub dark_theme: bool,
}

#[derive(Clone, Debug)]
pub struct ArchivePreview {
    pub kind: ArchiveKind,
    pub list_count: usize,
    pub task_count: usize,
    pub file_count: usize,
    pub dark_theme: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: String,
    format_version: u32,
    app_version: String,
    created_at: String,
    source_os: String,
    kind: ArchiveKind,
    entries: Vec<ManifestEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestEntry {
    path: String,
    size: u64,
    sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Preferences {
    dark_theme: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceEntry {
    source: PathBuf,
    archive_path: String,
    size: u64,
    sha256: String,
}

#[derive(Debug)]
struct RawEntry {
    name: String,
    size: u64,
}

#[derive(Debug)]
struct ProcessedArchive {
    preview: ArchivePreview,
    manifest: Manifest,
}

pub fn create_archive(
    root: &Path,
    destination: &Path,
    options: ArchiveOptions,
) -> Result<ArchivePreview> {
    let sources = collect_sources(root, options)?;
    let parent = usable_parent(destination)?;
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        created_at: Utc::now().to_rfc3339(),
        source_os: std::env::consts::OS.into(),
        kind: options.kind,
        entries: sources
            .iter()
            .map(|source| ManifestEntry {
                path: source.archive_path.clone(),
                size: source.size,
                sha256: source.sha256.clone(),
            })
            .collect(),
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    let preferences_bytes = serde_json::to_vec_pretty(&Preferences {
        dark_theme: options.dark_theme,
    })?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_SIZE {
        bail!("{}", tr(Key::ManifestTooLarge));
    }

    {
        let file = temporary.reopen()?;
        let mut archive = ZipWriter::new(file);
        let zip_options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(0o600);
        write_bytes(&mut archive, "manifest.json", &manifest_bytes, zip_options)?;
        write_bytes(
            &mut archive,
            "preferences.json",
            &preferences_bytes,
            zip_options,
        )?;
        for source in &sources {
            let bytes = fs::read(&source.source).with_context(|| {
                trf(
                    Key::CannotReadPath,
                    &[("path", &source.source.display().to_string())],
                )
            })?;
            if bytes.len() as u64 != source.size || hash(&bytes) != source.sha256 {
                bail!(
                    "{}",
                    trf(
                        Key::FileChangedDuringArchive,
                        &[("path", &source.source.display().to_string())]
                    )
                );
            }
            write_bytes(&mut archive, &source.archive_path, &bytes, zip_options)?;
        }
        archive.finish()?.sync_all()?;
    }

    let current = collect_sources(root, options)?;
    if current != sources {
        bail!("{}", tr(Key::DataChangedRetry));
    }
    let processed = process_archive(temporary.path(), None)?;
    temporary.as_file_mut().sync_all()?;
    temporary
        .persist_noclobber(destination)
        .map_err(|error| error.error)
        .with_context(|| {
            trf(
                Key::CannotSavePath,
                &[("path", &destination.display().to_string())],
            )
        })?;
    Ok(processed.preview)
}

pub fn inspect_archive(archive: &Path) -> Result<ArchivePreview> {
    Ok(process_archive(archive, None)?.preview)
}

pub fn restore_archive(archive: &Path, destination: &Path) -> Result<ArchivePreview> {
    ensure_empty_destination(destination)?;
    let parent = usable_parent(destination)?;
    let staging = tempfile::Builder::new()
        .prefix(".open-to-do-restore-")
        .tempdir_in(parent)?;
    let processed = process_archive(archive, Some(staging.path()))?;
    verify_restored(&staging.path().join("data"), &processed.manifest)?;
    ensure_empty_destination(destination)?;
    let existed = destination.exists();
    if existed {
        fs::remove_dir(destination).with_context(|| {
            trf(
                Key::PrepareDestination,
                &[("path", &destination.display().to_string())],
            )
        })?;
    }
    if let Err(error) = fs::rename(staging.path().join("data"), destination) {
        if existed {
            fs::create_dir(destination).ok();
        }
        return Err(error).with_context(|| {
            trf(
                Key::PublishRestore,
                &[("path", &destination.display().to_string())],
            )
        });
    }
    Ok(processed.preview)
}

fn write_bytes(
    archive: &mut ZipWriter<File>,
    path: &str,
    bytes: &[u8],
    options: SimpleFileOptions,
) -> Result<()> {
    archive.start_file(path, options)?;
    archive.write_all(bytes)?;
    Ok(())
}

fn collect_sources(root: &Path, options: ArchiveOptions) -> Result<Vec<SourceEntry>> {
    let mut sources = Vec::new();
    let mut included = HashSet::new();
    let mut root_files = Vec::new();
    for entry in fs::read_dir(root).with_context(|| {
        trf(
            Key::CannotReadPath,
            &[("path", &root.display().to_string())],
        )
    })? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let path = entry.path();
        if file_type.is_symlink() && is_managed_data_file(&path) {
            bail!(
                "{}",
                trf(
                    Key::SymlinkUnsupportedPath,
                    &[("path", &path.display().to_string())]
                )
            );
        }
        if file_type.is_file() {
            root_files.push(path);
        }
    }

    let lists = root_files
        .iter()
        .filter(|path| is_list_file(path))
        .cloned()
        .collect::<Vec<_>>();
    if lists.is_empty() {
        bail!("{}", tr(Key::NoListsToArchive));
    }
    for list in &lists {
        add_source(root, list, &mut sources, &mut included)?;
        let notes = list.with_extension("notes.md");
        if notes.is_file() {
            add_source(root, &notes, &mut sources, &mut included)?;
        }
    }
    let ordering = root.join("ordering.json");
    if ordering.is_file() {
        add_source(root, &ordering, &mut sources, &mut included)?;
    }

    if options.kind == ArchiveKind::Backup && options.include_recovery {
        for path in root_files {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let managed_recovery = name.contains(".local-conflict-")
                || name.contains(".conflict-")
                || (name.ends_with(".notes.md") && !included.contains(&path));
            if managed_recovery && !included.contains(&path) {
                add_source(root, &path, &mut sources, &mut included)?;
            }
        }
        let trash = root.join(".trash");
        if trash.is_dir() {
            add_directory_sources(root, &trash, &mut sources, &mut included)?;
        }
    }

    sources.sort_by(|left, right| left.archive_path.cmp(&right.archive_path));
    let total = sources.iter().map(|source| source.size).sum::<u64>();
    if sources.len() + 2 > MAX_ENTRIES || total > MAX_TOTAL_SIZE {
        bail!("{}", tr(Key::DataTooLargeForArchive));
    }
    Ok(sources)
}

fn add_directory_sources(
    root: &Path,
    directory: &Path,
    sources: &mut Vec<SourceEntry>,
    included: &mut HashSet<PathBuf>,
) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            bail!(
                "{}",
                trf(
                    Key::SymlinkUnsupportedPath,
                    &[("path", &entry.path().display().to_string())]
                )
            );
        } else if file_type.is_dir() {
            add_directory_sources(root, &entry.path(), sources, included)?;
        } else if file_type.is_file() {
            add_source(root, &entry.path(), sources, included)?;
        }
    }
    Ok(())
}

fn add_source(
    root: &Path,
    path: &Path,
    sources: &mut Vec<SourceEntry>,
    included: &mut HashSet<PathBuf>,
) -> Result<()> {
    let relative = path.strip_prefix(root).with_context(|| {
        trf(
            Key::InvalidDataPath,
            &[("path", &path.display().to_string())],
        )
    })?;
    let relative = relative
        .components()
        .map(|component| {
            component
                .as_os_str()
                .to_str()
                .context(tr(Key::ArchiveNamesUtf8))
        })
        .collect::<Result<Vec<_>>>()?
        .join("/");
    let archive_path = format!("data/{relative}");
    validate_archive_path(&archive_path)?;
    let bytes = fs::read(path).with_context(|| {
        trf(
            Key::CannotReadPath,
            &[("path", &path.display().to_string())],
        )
    })?;
    if bytes.len() as u64 > MAX_ENTRY_SIZE {
        bail!(
            "{}",
            trf(Key::FileTooLarge, &[("path", &path.display().to_string())])
        );
    }
    sources.push(SourceEntry {
        source: path.to_path_buf(),
        archive_path,
        size: bytes.len() as u64,
        sha256: hash(&bytes),
    });
    included.insert(path.to_path_buf());
    Ok(())
}

fn process_archive(path: &Path, staging: Option<&Path>) -> Result<ProcessedArchive> {
    let file = File::open(path).with_context(|| {
        trf(
            Key::CannotOpenPath,
            &[("path", &path.display().to_string())],
        )
    })?;
    let mut archive = ZipArchive::new(file).context(tr(Key::InvalidZip))?;
    if archive.len() > MAX_ENTRIES {
        bail!("{}", tr(Key::TooManyFiles));
    }
    let mut raw_entries = Vec::new();
    let mut names = HashMap::new();
    let mut folded_names = HashMap::new();
    let mut total_size = 0_u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_owned();
        validate_archive_path(&name)?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            bail!("{}", tr(Key::SymlinksUnsupported));
        }
        let size = entry.size();
        if size > MAX_ENTRY_SIZE {
            bail!("{}", trf(Key::FileExceedsMaxSize, &[("name", &name)]));
        }
        total_size = total_size
            .checked_add(size)
            .context(tr(Key::InvalidArchiveSize))?;
        if total_size > MAX_TOTAL_SIZE {
            bail!("{}", tr(Key::ArchiveTooLarge));
        }
        if names.insert(name.clone(), index).is_some()
            || folded_names
                .insert(name.to_uppercase(), name.clone())
                .is_some()
        {
            bail!("{}", tr(Key::DuplicateOrAmbiguousPaths));
        }
        raw_entries.push(RawEntry { name, size });
    }

    let manifest_index = required_index(&names, "manifest.json")?;
    let manifest_bytes = read_entry(&mut archive, manifest_index, MAX_MANIFEST_SIZE)?;
    let manifest: Manifest =
        serde_json::from_slice(&manifest_bytes).context(tr(Key::InvalidManifest))?;
    if !matches!(manifest.format.as_str(), FORMAT | LEGACY_FORMAT)
        || manifest.format_version != FORMAT_VERSION
    {
        bail!("{}", tr(Key::UnsupportedArchiveFormat));
    }
    let preferences_index = required_index(&names, "preferences.json")?;
    let preferences: Preferences = serde_json::from_slice(&read_entry(
        &mut archive,
        preferences_index,
        MAX_MANIFEST_SIZE,
    )?)
    .context(tr(Key::InvalidArchivePreferences))?;

    let mut expected = HashSet::from(["manifest.json".to_owned(), "preferences.json".to_owned()]);
    for entry in &manifest.entries {
        validate_archive_path(&entry.path)?;
        if !entry.path.starts_with("data/") || !expected.insert(entry.path.clone()) {
            bail!("{}", tr(Key::ManifestInvalidOrDuplicatePath));
        }
    }
    for raw in &raw_entries {
        if !expected.contains(&raw.name) {
            bail!("{}", trf(Key::FileNotInManifest, &[("name", &raw.name)]));
        }
        let expected_entry = manifest.entries.iter().find(|entry| entry.path == raw.name);
        if let Some(expected_entry) = expected_entry
            && expected_entry.size != raw.size
        {
            bail!("{}", trf(Key::FileSizeMismatch, &[("name", &raw.name)]));
        }
    }
    if raw_entries.len() != expected.len() {
        bail!("{}", tr(Key::IncompleteArchive));
    }

    let mut list_count = 0;
    let mut task_count = 0;
    let mut missing_ids = 0_usize;
    let mut ids = HashSet::new();
    let mut duplicate_ids = 0_usize;
    let mut processed_size = 0_u64;
    for entry in &manifest.entries {
        let index = required_index(&names, &entry.path)?;
        let bytes = read_entry(&mut archive, index, MAX_ENTRY_SIZE)?;
        if bytes.len() as u64 != entry.size || hash(&bytes) != entry.sha256 {
            bail!("{}", trf(Key::ChecksumMismatch, &[("name", &entry.path)]));
        }
        processed_size = processed_size
            .checked_add(bytes.len() as u64)
            .context(tr(Key::InvalidArchiveSize))?;
        if processed_size > MAX_TOTAL_SIZE {
            bail!("{}", tr(Key::ArchiveTooLarge));
        }
        validate_data_entry(&entry.path, &bytes, &mut list_count)?;
        if is_active_list_archive_path(&entry.path) {
            let content = std::str::from_utf8(&bytes)?;
            for line in content.lines().filter(|line| !line.trim().is_empty()) {
                task_count += 1;
                let line_ids = line
                    .split_whitespace()
                    .filter_map(|token| token.strip_prefix("id:"))
                    .filter(|id| !id.is_empty())
                    .collect::<Vec<_>>();
                if line_ids.is_empty() {
                    missing_ids += 1;
                }
                for id in line_ids {
                    if !ids.insert(id.to_owned()) {
                        duplicate_ids += 1;
                    }
                }
            }
        }
        if let Some(staging) = staging {
            let output = staging.join(&entry.path);
            let parent = output.parent().context(tr(Key::InvalidRestorePath))?;
            fs::create_dir_all(parent)?;
            fs::write(&output, bytes)
                .with_context(|| trf(Key::ExtractEntryFailed, &[("name", &entry.path)]))?;
        }
    }
    if list_count == 0 {
        bail!("{}", tr(Key::NoRestorableLists));
    }
    let mut warnings = Vec::new();
    if missing_ids > 0 {
        warnings.push(trf(
            Key::TasksWithoutExplicitId,
            &[("count", &missing_ids.to_string())],
        ));
    }
    if duplicate_ids > 0 {
        warnings.push(trf(
            Key::DuplicateIdReferences,
            &[("count", &duplicate_ids.to_string())],
        ));
    }

    Ok(ProcessedArchive {
        preview: ArchivePreview {
            kind: manifest.kind,
            list_count,
            task_count,
            file_count: manifest.entries.len(),
            dark_theme: preferences.dark_theme,
            warnings,
        },
        manifest,
    })
}

fn validate_data_entry(path: &str, bytes: &[u8], list_count: &mut usize) -> Result<()> {
    if is_active_list_archive_path(path) {
        *list_count += 1;
    }
    let relative = path.strip_prefix("data/").unwrap_or(path);
    let is_root_file = !relative.contains('/');
    let is_text = relative.ends_with(".txt") || relative.ends_with(".notes.md");
    if (is_root_file && is_text) || relative == "ordering.json" {
        std::str::from_utf8(bytes).with_context(|| trf(Key::NotUtf8, &[("path", path)]))?;
    }
    if relative == "ordering.json" {
        serde_json::from_slice::<crate::ordering::Ordering>(bytes)
            .context(tr(Key::InvalidOrderingFile))?;
    }
    Ok(())
}

fn read_entry(archive: &mut ZipArchive<File>, index: usize, limit: u64) -> Result<Vec<u8>> {
    let entry = archive.by_index(index)?;
    let mut bytes = Vec::with_capacity(entry.size().min(limit) as usize);
    entry
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .context(tr(Key::ReadArchiveEntry))?;
    if bytes.len() as u64 > limit {
        bail!("{}", tr(Key::EntryTooLarge));
    }
    Ok(bytes)
}

fn required_index(names: &HashMap<String, usize>, name: &str) -> Result<usize> {
    names
        .get(name)
        .copied()
        .with_context(|| anyhow!("{}", trf(Key::MissingArchiveEntry, &[("name", name)])))
}

fn verify_restored(destination: &Path, manifest: &Manifest) -> Result<()> {
    for entry in &manifest.entries {
        let relative = entry.path.strip_prefix("data/").unwrap_or(&entry.path);
        let path = destination.join(relative);
        let bytes = fs::read(&path).with_context(|| {
            trf(
                Key::CannotVerifyPath,
                &[("path", &path.display().to_string())],
            )
        })?;
        if bytes.len() as u64 != entry.size || hash(&bytes) != entry.sha256 {
            bail!(
                "{}",
                trf(
                    Key::RestoreVerificationFailed,
                    &[("path", &path.display().to_string())]
                )
            );
        }
    }
    Ok(())
}

fn ensure_empty_destination(destination: &Path) -> Result<()> {
    if destination.exists() {
        if !destination.is_dir() {
            bail!("{}", tr(Key::DestinationNotFolder));
        }
        if fs::read_dir(destination)?.next().is_some() {
            bail!("{}", tr(Key::DestinationNotEmpty));
        }
    } else {
        let parent = usable_parent(destination)?;
        if !parent.is_dir() {
            bail!("{}", tr(Key::DestinationParentMissing));
        }
    }
    Ok(())
}

fn usable_parent(path: &Path) -> Result<&Path> {
    let parent = path.parent().context(tr(Key::InvalidDestinationPath))?;
    Ok(if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    })
}

fn validate_archive_path(path: &str) -> Result<()> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains('\0')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        bail!("{}", trf(Key::InvalidArchivePath, &[("path", path)]));
    }
    let candidate = Path::new(path);
    if candidate.is_absolute()
        || candidate
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        bail!("{}", trf(Key::InvalidArchivePath, &[("path", path)]));
    }
    for part in path.split('/') {
        if part.ends_with([' ', '.'])
            || part
                .chars()
                .any(|character| character.is_control() || "<>:\"|?*".contains(character))
            || is_reserved_windows_name(part)
        {
            bail!("{}", trf(Key::IncompatibleFileName, &[("part", part)]));
        }
    }
    Ok(())
}

fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem[3..]
                .chars()
                .all(|character| ('1'..='9').contains(&character)))
}

fn is_managed_data_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name == "ordering.json"
            || name.ends_with(".notes.md")
            || name.contains(".local-conflict-")
            || name.contains(".conflict-")
    }) || is_list_file(path)
}

fn is_list_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "txt")
        && path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            !name.starts_with('.')
                && !name.contains(".local-conflict-")
                && !name.contains(".conflict-")
        })
}

fn is_active_list_archive_path(path: &str) -> bool {
    let Some(relative) = path.strip_prefix("data/") else {
        return false;
    };
    !relative.contains('/')
        && relative.ends_with(".txt")
        && !relative.starts_with('.')
        && !relative.contains(".local-conflict-")
        && !relative.contains(".conflict-")
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(kind: ArchiveKind) -> ArchiveOptions {
        ArchiveOptions {
            kind,
            include_recovery: kind == ArchiveKind::Backup,
            dark_theme: true,
        }
    }

    fn fixture(root: &Path) {
        fs::create_dir_all(root.join(".trash")).unwrap();
        fs::write(
            root.join("Attività.txt"),
            "2026-12-10  Comprare   latte +casa id:task-1 custom:value\n",
        )
        .unwrap();
        fs::write(
            root.join("Attività.notes.md"),
            "<!-- task:task-1 -->\n\nNota  con spazi\n\n- [ ] Passaggio\n",
        )
        .unwrap();
        fs::write(root.join("ordering.json"), "{\"views\":{}}").unwrap();
        fs::write(root.join("Attività.local-conflict-1.txt"), "Conflitto\n").unwrap();
        fs::write(root.join(".trash/vecchia.txt"), "Eliminata\n").unwrap();
    }

    #[test]
    fn backup_round_trip_preserves_raw_files_and_recovery() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive = directory.path().join("backup.zip");
        let preview = create_archive(&source, &archive, options(ArchiveKind::Backup)).unwrap();
        assert_eq!(preview.list_count, 1);
        assert_eq!(preview.task_count, 1);
        assert!(preview.dark_theme);

        let restored = directory.path().join("restored");
        restore_archive(&archive, &restored).unwrap();
        for relative in [
            "Attività.txt",
            "Attività.notes.md",
            "ordering.json",
            "Attività.local-conflict-1.txt",
            ".trash/vecchia.txt",
        ] {
            assert_eq!(
                fs::read(source.join(relative)).unwrap(),
                fs::read(restored.join(relative)).unwrap()
            );
        }
    }

    #[test]
    fn portable_export_excludes_trash_and_conflicts() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive = directory.path().join("export.zip");
        let preview = create_archive(&source, &archive, options(ArchiveKind::Export)).unwrap();
        assert_eq!(preview.kind, ArchiveKind::Export);
        assert_eq!(preview.file_count, 3);
        let restored = directory.path().join("restored");
        restore_archive(&archive, &restored).unwrap();
        assert!(!restored.join(".trash").exists());
        assert!(!restored.join("Attività.local-conflict-1.txt").exists());
        assert_eq!(
            fs::read(source.join("Attività.txt")).unwrap(),
            fs::read(restored.join("Attività.txt")).unwrap()
        );
    }

    #[test]
    fn legacy_giorno_archives_remain_readable() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive_path = directory.path().join("backup.zip");
        create_archive(&source, &archive_path, options(ArchiveKind::Backup)).unwrap();
        let mut input = ZipArchive::new(File::open(&archive_path).unwrap()).unwrap();
        let legacy_path = directory.path().join("legacy.zip");
        let mut output = ZipWriter::new(File::create(&legacy_path).unwrap());
        let zip_options = SimpleFileOptions::default();
        for index in 0..input.len() {
            let mut entry = input.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            if name == "manifest.json" {
                let mut manifest: Manifest = serde_json::from_slice(&bytes).unwrap();
                manifest.format = LEGACY_FORMAT.into();
                bytes = serde_json::to_vec_pretty(&manifest).unwrap();
            }
            write_bytes(&mut output, &name, &bytes, zip_options).unwrap();
        }
        output.finish().unwrap();

        let preview = inspect_archive(&legacy_path).unwrap();
        assert_eq!(preview.list_count, 1);
        assert_eq!(preview.task_count, 1);
    }

    #[test]
    fn restore_does_not_touch_a_non_empty_destination() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive = directory.path().join("backup.zip");
        create_archive(&source, &archive, options(ArchiveKind::Backup)).unwrap();
        let destination = directory.path().join("destination");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("keep.txt"), "originale").unwrap();

        let error = restore_archive(&archive, &destination)
            .unwrap_err()
            .to_string();
        assert!(error.contains("must be empty"));
        assert_eq!(
            fs::read_to_string(destination.join("keep.txt")).unwrap(),
            "originale"
        );
    }

    #[test]
    fn archive_rejects_parent_traversal() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("malicious.zip");
        let file = File::create(&path).unwrap();
        let mut archive = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        let manifest = Manifest {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            app_version: "test".into(),
            created_at: Utc::now().to_rfc3339(),
            source_os: "test".into(),
            kind: ArchiveKind::Export,
            entries: vec![ManifestEntry {
                path: "data/../outside.txt".into(),
                size: 4,
                sha256: hash(b"test"),
            }],
        };
        write_bytes(
            &mut archive,
            "manifest.json",
            &serde_json::to_vec(&manifest).unwrap(),
            options,
        )
        .unwrap();
        write_bytes(
            &mut archive,
            "preferences.json",
            b"{\"dark_theme\":false}",
            options,
        )
        .unwrap();
        write_bytes(&mut archive, "data/../outside.txt", b"test", options).unwrap();
        archive.finish().unwrap();

        let error = inspect_archive(&path).unwrap_err().to_string();
        assert!(error.contains("Invalid archive path"));
        assert!(!directory.path().join("outside.txt").exists());
    }

    #[test]
    fn archive_rejects_a_checksum_mismatch() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive_path = directory.path().join("backup.zip");
        create_archive(&source, &archive_path, options(ArchiveKind::Backup)).unwrap();
        let input = File::open(&archive_path).unwrap();
        let mut input = ZipArchive::new(input).unwrap();
        let output_path = directory.path().join("tampered.zip");
        let mut output = ZipWriter::new(File::create(&output_path).unwrap());
        let zip_options = SimpleFileOptions::default();
        for index in 0..input.len() {
            let mut entry = input.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            if name == "data/Attività.txt" {
                bytes.push(b'\n');
            }
            write_bytes(&mut output, &name, &bytes, zip_options).unwrap();
        }
        output.finish().unwrap();

        let error = inspect_archive(&output_path).unwrap_err().to_string();
        assert!(error.contains("size") || error.contains("checksum"));
    }

    #[test]
    fn highly_compressible_lists_are_supported() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fs::create_dir(&source).unwrap();
        let content = "a".repeat(2 * 1024 * 1024);
        fs::write(source.join("Attività.txt"), &content).unwrap();
        let archive = directory.path().join("backup.zip");
        create_archive(&source, &archive, options(ArchiveKind::Backup)).unwrap();
        let restored = directory.path().join("restored");
        restore_archive(&archive, &restored).unwrap();
        assert_eq!(
            fs::read_to_string(restored.join("Attività.txt")).unwrap(),
            content
        );
    }

    #[test]
    fn restore_accepts_an_existing_empty_directory() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        let archive = directory.path().join("backup.zip");
        create_archive(&source, &archive, options(ArchiveKind::Backup)).unwrap();
        let restored = directory.path().join("restored");
        fs::create_dir(&restored).unwrap();
        restore_archive(&archive, &restored).unwrap();
        assert!(restored.join("Attività.txt").is_file());
    }

    #[test]
    fn invalid_ordering_schema_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        fs::write(source.join("ordering.json"), "{\"views\":[]}").unwrap();
        let archive = directory.path().join("backup.zip");
        let error = create_archive(&source, &archive, options(ArchiveKind::Backup))
            .unwrap_err()
            .to_string();
        assert!(error.contains("ordering.json"));
        assert!(!archive.exists());
    }

    #[cfg(unix)]
    #[test]
    fn unix_backslash_in_list_name_is_rejected_without_renaming() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        fs::write(source.join("Casa\\Test.txt"), "Attività\n").unwrap();
        let archive = directory.path().join("backup.zip");
        let error = create_archive(&source, &archive, options(ArchiveKind::Backup))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Incompatible file name") || error.contains("Invalid archive path"));
        assert!(!archive.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_list_links_are_rejected_explicitly() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fixture(&source);
        std::os::unix::fs::symlink(source.join("Attività.txt"), source.join("Collegamento.txt"))
            .unwrap();
        let archive = directory.path().join("backup.zip");
        let error = create_archive(&source, &archive, options(ArchiveKind::Backup))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Symbolic link"));
        assert!(!archive.exists());
    }
}
