use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::{
    i18n::{Key, tr, trf},
    model::TaskList,
    ordering::Ordering,
    todo_txt::{parse_notes, parse_tasks, serialize_notes, serialize_tasks},
};

#[derive(Clone, Debug)]
pub struct Storage {
    root: PathBuf,
    snapshots: HashMap<PathBuf, String>,
    ordering_snapshot: Option<String>,
}

struct PendingWrite {
    path: PathBuf,
    content: String,
    original: String,
}

impl Storage {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).with_context(|| {
            trf(
                Key::CannotCreatePath,
                &[("path", &root.display().to_string())],
            )
        })?;
        let mut storage = Self {
            root,
            snapshots: HashMap::new(),
            ordering_snapshot: None,
        };
        if storage.list_paths()?.is_empty() {
            storage.save_new(&TaskList::default_list())?;
        }
        storage.load_lists()?;
        Ok(storage)
    }

    pub fn open_read_only(root: PathBuf) -> Result<Self> {
        if !root.is_dir() {
            bail!(
                "{}",
                trf(
                    Key::DataFolderMissing,
                    &[("path", &root.display().to_string())]
                )
            );
        }
        let mut storage = Self {
            root,
            snapshots: HashMap::new(),
            ordering_snapshot: None,
        };
        storage.load_lists()?;
        Ok(storage)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn load_ordering(&mut self) -> Result<Ordering> {
        let path = self.ordering_path();
        let content = read_optional(&path)?;
        let ordering = if content.is_empty() {
            Ordering::default()
        } else {
            serde_json::from_str(&content).with_context(|| {
                trf(
                    Key::CannotReadPath,
                    &[("path", &path.display().to_string())],
                )
            })?
        };
        self.ordering_snapshot = Some(hash(&content));
        Ok(ordering)
    }

    pub fn save_ordering(&mut self, ordering: &Ordering) -> Result<()> {
        let path = self.ordering_path();
        let content = serde_json::to_string_pretty(ordering)?;
        Self::preflight_write(
            &path,
            &read_optional(&path)?,
            &content,
            self.ordering_snapshot.as_deref(),
        )?;
        atomic_write(&path, &content)?;
        self.ordering_snapshot = Some(hash(&content));
        Ok(())
    }

    pub fn load_lists(&mut self) -> Result<Vec<TaskList>> {
        let mut lists = Vec::new();
        let mut snapshots = HashMap::new();
        for path in self.list_paths()? {
            let content = read_optional(&path)?;
            let notes_path = notes_path_for(&path);
            let notes_content = read_optional(&notes_path)?;
            let mut notes = parse_notes(&notes_content);
            let file_name = path
                .file_name()
                .context(tr(Key::InvalidListName))?
                .to_string_lossy()
                .into_owned();
            let name = path
                .file_stem()
                .context(tr(Key::InvalidListName))?
                .to_string_lossy()
                .into_owned();
            let mut tasks = parse_tasks(&content);
            for task in &mut tasks {
                if let Some((task_notes, steps)) = notes.remove(&task.id) {
                    task.notes = task_notes;
                    task.steps = steps;
                }
            }
            snapshots.insert(path.clone(), hash(&content));
            snapshots.insert(notes_path, hash(&notes_content));
            lists.push(TaskList {
                name,
                file_name,
                tasks,
            });
        }
        lists.sort_by_key(|list| list.name.to_lowercase());
        self.snapshots = snapshots;
        Ok(lists)
    }

    pub fn save_list(&mut self, list: &TaskList) -> Result<()> {
        let path = self.root.join(&list.file_name);
        let notes_path = notes_path_for(&path);
        let content = serialize_tasks(&list.tasks);
        let notes = serialize_notes(&list.tasks);
        self.guarded_write(&path, &content)?;
        self.guarded_write(&notes_path, &notes)?;
        Ok(())
    }

    pub fn save_list_pair(&mut self, first: &TaskList, second: &TaskList) -> Result<()> {
        let mut writes = self.prepare_list_writes(first)?;
        writes.extend(self.prepare_list_writes(second)?);

        for write in &writes {
            Self::preflight_write(
                &write.path,
                &write.original,
                &write.content,
                self.snapshots.get(&write.path).map(String::as_str),
            )?;
        }

        let mut completed = Vec::new();
        for write in &writes {
            if let Err(error) = write_content(&write.path, &write.content) {
                self.rollback_writes(&completed);
                return Err(error);
            }
            self.snapshots
                .insert(write.path.clone(), hash(&write.content));
            completed.push(write);
        }
        Ok(())
    }

    pub fn create_list(&mut self, name: &str) -> Result<TaskList> {
        let name = sanitize_name(name);
        if name.is_empty() {
            bail!("{}", tr(Key::EmptyListName));
        }
        let mut candidate = name.clone();
        let mut counter = 2;
        while self.root.join(format!("{candidate}.txt")).exists() {
            candidate = format!("{name} {counter}");
            counter += 1;
        }
        let list = TaskList::new(candidate);
        self.save_new(&list)?;
        Ok(list)
    }

    pub fn delete_list(&mut self, list: &TaskList) -> Result<()> {
        if list.is_default() {
            bail!("{}", tr(Key::DefaultListUndeletable));
        }
        let trash = self.root.join(".trash");
        fs::create_dir_all(&trash)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        for path in [
            self.root.join(&list.file_name),
            notes_path_for(&self.root.join(&list.file_name)),
        ] {
            if path.exists() {
                let file_name = path
                    .file_name()
                    .context(tr(Key::InvalidFileName))?
                    .to_string_lossy();
                fs::rename(&path, trash.join(format!("{stamp}-{file_name}")))?;
            }
            self.snapshots.remove(&path);
        }
        Ok(())
    }

    pub fn has_external_changes(&self) -> Result<bool> {
        if self.current_signature()? != self.snapshot_signature() {
            return Ok(true);
        }
        if let Some(previous) = &self.ordering_snapshot {
            return Ok(hash(&read_optional(&self.ordering_path())?) != *previous);
        }
        Ok(false)
    }

    fn ordering_path(&self) -> PathBuf {
        self.root.join("ordering.json")
    }

    fn prepare_list_writes(&self, list: &TaskList) -> Result<Vec<PendingWrite>> {
        let path = self.root.join(&list.file_name);
        let notes_path = notes_path_for(&path);
        [
            (path, serialize_tasks(&list.tasks)),
            (notes_path, serialize_notes(&list.tasks)),
        ]
        .into_iter()
        .map(|(path, content)| {
            Ok(PendingWrite {
                original: read_optional(&path)?,
                path,
                content,
            })
        })
        .collect()
    }

    fn rollback_writes(&mut self, writes: &[&PendingWrite]) {
        for write in writes.iter().rev() {
            if write_content(&write.path, &write.original).is_ok() {
                self.snapshots
                    .insert(write.path.clone(), hash(&write.original));
            } else {
                self.snapshots.remove(&write.path);
            }
        }
    }

    fn save_new(&mut self, list: &TaskList) -> Result<()> {
        let path = self.root.join(&list.file_name);
        if path.exists() {
            bail!("{}", trf(Key::ListExists, &[("name", &list.name)]));
        }
        atomic_write(&path, &serialize_tasks(&list.tasks))?;
        self.snapshots
            .insert(path, hash(&serialize_tasks(&list.tasks)));
        Ok(())
    }

    fn guarded_write(&mut self, path: &Path, content: &str) -> Result<()> {
        Self::preflight_write(
            path,
            &read_optional(path)?,
            content,
            self.snapshots.get(path).map(String::as_str),
        )?;
        write_content(path, content)?;
        self.snapshots.insert(path.to_path_buf(), hash(content));
        Ok(())
    }

    fn preflight_write(
        path: &Path,
        current: &str,
        content: &str,
        previous: Option<&str>,
    ) -> Result<()> {
        let changed_externally = match previous {
            Some(previous) => hash(current) != previous,
            None => !current.is_empty(),
        };
        if changed_externally {
            let conflict = conflict_path(path);
            atomic_write(&conflict, content)?;
            return Err(anyhow!(
                "{}",
                trf(
                    Key::ConflictSaved,
                    &[("path", &conflict.display().to_string())]
                )
            ));
        }
        Ok(())
    }

    fn list_paths(&self) -> Result<Vec<PathBuf>> {
        let mut paths = fs::read_dir(&self.root)
            .with_context(|| {
                trf(
                    Key::CannotReadPath,
                    &[("path", &self.root.display().to_string())],
                )
            })?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension().is_some_and(|extension| extension == "txt")
                    && path.file_name().is_some_and(|name| {
                        let name = name.to_string_lossy();
                        !name.starts_with('.')
                            && !name.contains(".local-conflict-")
                            && !name.contains(".conflict-")
                    })
            })
            .collect::<Vec<_>>();
        paths.sort();
        Ok(paths)
    }

    fn current_signature(&self) -> Result<String> {
        let mut entries = Vec::new();
        for path in self.list_paths()? {
            entries.push(signature_entry(&path)?);
            let notes = notes_path_for(&path);
            entries.push(signature_entry(&notes)?);
        }
        entries.sort();
        Ok(entries.join("|"))
    }

    fn snapshot_signature(&self) -> String {
        let mut entries = self
            .snapshots
            .iter()
            .filter(|(path, _)| {
                path.extension().is_some_and(|extension| extension == "txt")
                    && path.file_name().is_some_and(|name| {
                        let name = name.to_string_lossy();
                        !name.starts_with('.') && !name.contains(".local-conflict-")
                    })
            })
            .flat_map(|(path, hash)| {
                [
                    format!("{}:{hash}", path.display()),
                    format!(
                        "{}:{}",
                        notes_path_for(path).display(),
                        self.snapshots
                            .get(&notes_path_for(path))
                            .map_or("", String::as_str)
                    ),
                ]
            })
            .collect::<Vec<_>>();
        entries.sort();
        entries.join("|")
    }
}

fn default_check_updates() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub storage_root: PathBuf,
    #[serde(default)]
    pub dark_theme: bool,
    #[serde(default = "default_check_updates")]
    pub check_updates: bool,
}

impl AppSettings {
    pub fn load() -> Self {
        load_settings(
            &settings_path(),
            &legacy_settings_path(),
            default_storage_root(),
            legacy_storage_root(),
        )
    }

    pub fn save(&self) -> Result<()> {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write(&path, &serde_json::to_string_pretty(self)?)
    }
}

pub fn default_storage_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("OpenToDo")
        .join("Liste")
}

pub fn fallback_storage_root() -> PathBuf {
    choose_storage_root(default_storage_root(), legacy_storage_root())
}

fn legacy_storage_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Giorno")
        .join("Liste")
}

fn settings_path() -> PathBuf {
    dirs::config_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("OpenToDo")
        .join("settings.json")
}

fn legacy_settings_path() -> PathBuf {
    dirs::config_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Giorno")
        .join("settings.json")
}

fn load_settings(
    current_path: &Path,
    legacy_path: &Path,
    current_root: PathBuf,
    legacy_root: PathBuf,
) -> AppSettings {
    read_settings(current_path)
        .or_else(|| read_settings(legacy_path))
        .unwrap_or_else(|| AppSettings {
            storage_root: choose_storage_root(current_root, legacy_root),
            dark_theme: false,
            check_updates: true,
        })
}

fn read_settings(path: &Path) -> Option<AppSettings> {
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
}

fn choose_storage_root(current_root: PathBuf, legacy_root: PathBuf) -> PathBuf {
    if !current_root.exists() && legacy_root.exists() {
        legacy_root
    } else {
        current_root
    }
}

fn notes_path_for(path: &Path) -> PathBuf {
    path.with_extension("notes.md")
}

fn read_optional(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| {
            trf(
                Key::CannotReadPath,
                &[("path", &path.display().to_string())],
            )
        }),
    }
}

fn write_content(path: &Path, content: &str) -> Result<()> {
    if content.is_empty() && path.extension().is_some_and(|ext| ext == "md") {
        if path.exists() {
            fs::remove_file(path)?;
        }
    } else {
        atomic_write(path, content)?;
    }
    Ok(())
}

fn atomic_write(path: &Path, content: &str) -> Result<()> {
    let parent = path.parent().context(tr(Key::InvalidSavePath))?;
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(content.as_bytes())?;
    temporary.as_file_mut().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| {
            trf(
                Key::CannotSavePath,
                &[("path", &path.display().to_string())],
            )
        })?;
    Ok(())
}

fn conflict_path(path: &Path) -> PathBuf {
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("txt");
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("lista");
    path.with_file_name(format!("{stem}.local-conflict-{stamp}.{extension}"))
}

fn sanitize_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            character => character,
        })
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_owned()
}

fn hash(content: &str) -> String {
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

fn signature_entry(path: &Path) -> Result<String> {
    Ok(format!(
        "{}:{}",
        path.display(),
        hash(&read_optional(path)?)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Task;

    #[test]
    fn storage_round_trip_includes_notes_and_steps() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        let mut list = storage.create_list("Casa").unwrap();
        let mut task = Task::new("Comprare latte");
        task.notes = "Intero".into();
        task.steps
            .push(crate::model::Step::new("Andare al supermercato"));
        list.tasks.push(task);
        storage.save_list(&list).unwrap();

        let lists = storage.load_lists().unwrap();
        let loaded = lists.iter().find(|list| list.name == "Casa").unwrap();
        assert_eq!(loaded.tasks[0].title, "Comprare latte");
        assert_eq!(loaded.tasks[0].notes, "Intero");
        assert_eq!(loaded.tasks[0].steps.len(), 1);
    }

    #[test]
    fn default_list_cannot_be_deleted_but_custom_can() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        let default = storage
            .load_lists()
            .unwrap()
            .into_iter()
            .find(|list| list.is_default())
            .unwrap();

        let error = storage.delete_list(&default).unwrap_err().to_string();
        assert!(error.contains("cannot be deleted"));
        assert!(directory.path().join(&default.file_name).exists());

        let custom = storage.create_list("Casa").unwrap();
        storage.delete_list(&custom).unwrap();
        assert!(!directory.path().join(&custom.file_name).exists());
    }

    #[test]
    fn external_change_is_not_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        let mut lists = storage.load_lists().unwrap();
        let path = directory.path().join(&lists[0].file_name);
        fs::write(&path, "Modifica da Android\n").unwrap();
        lists[0].tasks.push(Task::new("Modifica desktop"));
        let error = storage.save_list(&lists[0]).unwrap_err().to_string();
        assert!(error.contains("Conflict"));
        assert_eq!(fs::read_to_string(path).unwrap(), "Modifica da Android\n");
        assert!(storage.has_external_changes().unwrap());
    }

    #[test]
    fn ordering_defaults_and_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        assert_eq!(storage.load_ordering().unwrap(), Ordering::default());

        let mut ordering = Ordering::default();
        for view in ["my-day", "important", "planned", "all"] {
            ordering.views.insert(view.into(), Default::default());
        }
        ordering.views.insert(
            "my-day".into(),
            crate::ordering::ViewOrdering {
                manual: true,
                task_ids: vec!["task-1".into(), "task-2".into()],
            },
        );
        storage.save_ordering(&ordering).unwrap();
        storage.load_lists().unwrap();
        storage.save_ordering(&ordering).unwrap();

        assert_eq!(storage.load_ordering().unwrap(), ordering);
        assert!(!storage.has_external_changes().unwrap());
    }

    #[test]
    fn external_ordering_change_is_detected_and_not_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        storage.load_ordering().unwrap();
        storage.load_lists().unwrap();
        assert!(!storage.has_external_changes().unwrap());

        let path = directory.path().join("ordering.json");
        let external = r#"{"views":{"all":{"manual":true,"task_ids":["external"]}}}"#;
        fs::write(&path, external).unwrap();
        assert!(storage.has_external_changes().unwrap());

        let error = storage
            .save_ordering(&Ordering::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("Conflict"));
        assert_eq!(fs::read_to_string(path).unwrap(), external);
    }

    #[test]
    fn save_list_pair_saves_both_lists() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        let mut first = storage.create_list("Prima").unwrap();
        let mut second = storage.create_list("Seconda").unwrap();
        first.tasks.push(Task::new("Attività prima"));
        second.tasks.push(Task::new("Attività seconda"));

        storage.save_list_pair(&first, &second).unwrap();

        let lists = storage.load_lists().unwrap();
        assert_eq!(
            lists
                .iter()
                .find(|list| list.file_name == first.file_name)
                .unwrap()
                .tasks[0]
                .title,
            "Attività prima"
        );
        assert_eq!(
            lists
                .iter()
                .find(|list| list.file_name == second.file_name)
                .unwrap()
                .tasks[0]
                .title,
            "Attività seconda"
        );
    }

    #[test]
    fn save_list_pair_preflights_both_lists() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(directory.path().to_path_buf()).unwrap();
        let mut first = storage.create_list("Prima").unwrap();
        let mut second = storage.create_list("Seconda").unwrap();
        let first_path = directory.path().join(&first.file_name);
        let second_path = directory.path().join(&second.file_name);
        let first_original = fs::read_to_string(&first_path).unwrap();
        fs::write(&second_path, "Modifica esterna\n").unwrap();
        first.tasks.push(Task::new("Modifica prima"));
        second.tasks.push(Task::new("Modifica seconda"));

        let error = storage
            .save_list_pair(&first, &second)
            .unwrap_err()
            .to_string();

        assert!(error.contains("Conflict"));
        assert_eq!(fs::read_to_string(first_path).unwrap(), first_original);
        assert_eq!(
            fs::read_to_string(second_path).unwrap(),
            "Modifica esterna\n"
        );
    }

    #[test]
    fn read_only_open_does_not_create_a_missing_root() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("missing");
        assert!(Storage::open_read_only(root.clone()).is_err());
        assert!(!root.exists());
    }

    #[test]
    fn existing_settings_default_to_light_theme() {
        let settings: AppSettings =
            serde_json::from_str(r#"{"storage_root":"/tmp/liste"}"#).unwrap();
        assert_eq!(settings.storage_root, PathBuf::from("/tmp/liste"));
        assert!(!settings.dark_theme);
        assert!(settings.check_updates);
    }

    #[test]
    fn invalid_list_characters_are_sanitized() {
        assert_eq!(sanitize_name(" Casa / lavoro: "), "Casa - lavoro-");
    }

    #[test]
    fn legacy_settings_preserve_custom_storage_and_theme() {
        let directory = tempfile::tempdir().unwrap();
        let current = directory.path().join("current.json");
        let legacy = directory.path().join("legacy.json");
        let custom = directory.path().join("synchronized");
        fs::write(
            &legacy,
            serde_json::to_string(&AppSettings {
                storage_root: custom.clone(),
                dark_theme: true,
                check_updates: true,
            })
            .unwrap(),
        )
        .unwrap();

        let settings = load_settings(
            &current,
            &legacy,
            directory.path().join("new"),
            directory.path().join("old"),
        );
        assert_eq!(settings.storage_root, custom);
        assert!(settings.dark_theme);
    }

    #[test]
    fn current_settings_take_precedence_over_legacy_settings() {
        let directory = tempfile::tempdir().unwrap();
        let current = directory.path().join("current.json");
        let legacy = directory.path().join("legacy.json");
        let current_root = directory.path().join("new-custom");
        fs::write(
            &current,
            serde_json::to_string(&AppSettings {
                storage_root: current_root.clone(),
                dark_theme: false,
                check_updates: true,
            })
            .unwrap(),
        )
        .unwrap();
        fs::write(
            &legacy,
            serde_json::to_string(&AppSettings {
                storage_root: directory.path().join("old-custom"),
                dark_theme: true,
                check_updates: true,
            })
            .unwrap(),
        )
        .unwrap();

        let settings = load_settings(
            &current,
            &legacy,
            directory.path().join("new"),
            directory.path().join("old"),
        );
        assert_eq!(settings.storage_root, current_root);
        assert!(!settings.dark_theme);
    }

    #[test]
    fn legacy_default_storage_is_used_only_when_new_storage_is_absent() {
        let directory = tempfile::tempdir().unwrap();
        let current = directory.path().join("new");
        let legacy = directory.path().join("old");
        let current_settings = directory.path().join("current.json");
        let legacy_settings = directory.path().join("legacy.json");
        fs::create_dir(&legacy).unwrap();
        assert_eq!(
            load_settings(
                &current_settings,
                &legacy_settings,
                current.clone(),
                legacy.clone()
            )
            .storage_root,
            legacy
        );

        fs::create_dir(&current).unwrap();
        assert_eq!(
            load_settings(
                &current_settings,
                &legacy_settings,
                current.clone(),
                legacy.clone()
            )
            .storage_root,
            current
        );
    }
}
