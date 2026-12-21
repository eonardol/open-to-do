use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

static ACTIVE_LANG: OnceLock<Lang> = OnceLock::new();

#[cfg(test)]
fn initial_language() -> Lang {
    Lang::En
}

#[cfg(not(test))]
fn initial_language() -> Lang {
    Lang::detect()
}

pub fn set_language(lang: Lang) {
    let _ = ACTIVE_LANG.set(lang);
}

pub fn current() -> Lang {
    *ACTIVE_LANG.get_or_init(initial_language)
}

pub fn tr(key: Key) -> &'static str {
    current().t(key)
}

pub fn trf(key: Key, args: &[(&str, &str)]) -> String {
    current().tf(key, args)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    It,
    Es,
    #[default]
    En,
    De,
    Fr,
}

impl Lang {
    pub fn detect() -> Self {
        if let Ok(value) = std::env::var("OPEN_TO_DO_LANG")
            && let Some(lang) = Self::from_locale(&value)
        {
            return lang;
        }
        sys_locale::get_locale()
            .as_deref()
            .and_then(Self::from_locale)
            .unwrap_or(Self::En)
    }

    pub fn from_locale(locale: &str) -> Option<Self> {
        let primary = locale
            .split(['-', '_', '.', '@'])
            .next()?
            .to_ascii_lowercase();
        match primary.as_str() {
            "it" => Some(Self::It),
            "es" => Some(Self::Es),
            "en" => Some(Self::En),
            "de" => Some(Self::De),
            "fr" => Some(Self::Fr),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::It => "it",
            Self::Es => "es",
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::It => "Italiano",
            Self::Es => "Español",
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Fr => "Français",
        }
    }

    pub fn t(self, key: Key) -> &'static str {
        text(self, key)
    }

    pub fn tf(self, key: Key, args: &[(&str, &str)]) -> String {
        let mut value = self.t(key).to_owned();
        for (name, replacement) in args {
            value = value.replace(&format!("{{{name}}}"), replacement);
        }
        value
    }

    pub fn date_format(self) -> &'static str {
        match self {
            Self::En => "%m/%d/%Y",
            _ => "%d/%m/%Y",
        }
    }
}

macro_rules! messages {
    ($( $variant:ident => [$it:literal, $es:literal, $en:literal, $de:literal, $fr:literal $(,)?] ),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key {
            $($variant),*
        }

        fn text(lang: Lang, key: Key) -> &'static str {
            match (lang, key) {
                $(
                    (Lang::It, Key::$variant) => $it,
                    (Lang::Es, Key::$variant) => $es,
                    (Lang::En, Key::$variant) => $en,
                    (Lang::De, Key::$variant) => $de,
                    (Lang::Fr, Key::$variant) => $fr,
                )*
            }
        }
    };
}

messages! {
    Ready => ["Pronto", "Listo", "Ready", "Bereit", "Prêt"],
    AddTaskPlaceholder => ["Aggiungi un'attività…", "Agrega una tarea…", "Add a task…", "Aufgabe hinzufügen…", "Ajouter une tâche…"],
    SearchPlaceholder => ["Cerca…", "Buscar…", "Search…", "Suchen…", "Rechercher…"],
    NewListPlaceholder => ["Nuova lista…", "Nueva lista…", "New list…", "Neue Liste…", "Nouvelle liste…"],
    AddStepPlaceholder => ["Aggiungi un passaggio…", "Agrega un paso…", "Add a step…", "Schritt hinzufügen…", "Ajouter une étape…"],
    StepTitlePlaceholder => ["Titolo passaggio", "Título del paso", "Step title", "Schritttitel", "Titre de l'étape"],
    StepTitleEmpty => [
        "Il titolo del passaggio non può essere vuoto",
        "El título del paso no puede estar vacío",
        "Step title cannot be empty",
        "Der Schritttitel darf nicht leer sein",
        "Le titre de l'étape ne peut pas être vide",
    ],
    TaskTitlePlaceholder => ["Titolo attività", "Título de la tarea", "Task title", "Aufgabentitel", "Titre de la tâche"],
    NotePlaceholder => ["Aggiungi una nota…", "Agrega una nota…", "Add a note…", "Notiz hinzufügen…", "Ajouter une note…"],

    RecurrenceNone => ["Nessuna ripetizione", "Sin repetición", "No repeat", "Keine Wiederholung", "Aucune répétition"],
    RecurrenceEveryDay => ["Ogni giorno", "Cada día", "Every day", "Jeden Tag", "Chaque jour"],
    RecurrenceEveryWeek => ["Ogni settimana", "Cada semana", "Every week", "Jede Woche", "Chaque semaine"],
    RecurrenceEveryMonth => ["Ogni mese", "Cada mes", "Every month", "Jeden Monat", "Chaque mois"],
    RecurrenceEveryYear => ["Ogni anno", "Cada año", "Every year", "Jedes Jahr", "Chaque année"],
    RecurrenceEveryNDays => ["Ogni {n} giorni", "Cada {n} días", "Every {n} days", "Alle {n} Tage", "Tous les {n} jours"],
    RecurrenceEveryNWeeks => ["Ogni {n} settimane", "Cada {n} semanas", "Every {n} weeks", "Alle {n} Wochen", "Toutes les {n} semaines"],
    RecurrenceEveryNMonths => ["Ogni {n} mesi", "Cada {n} meses", "Every {n} months", "Alle {n} Monate", "Tous les {n} mois"],
    RecurrenceEveryNYears => ["Ogni {n} anni", "Cada {n} años", "Every {n} years", "Alle {n} Jahre", "Toutes les {n} années"],

    ViewMyDay => ["La mia giornata", "Mi día", "My Day", "Mein Tag", "Ma journée"],
    ViewImportant => ["Importante", "Importante", "Important", "Wichtig", "Important"],
    ViewPlanned => ["Pianificato", "Planificado", "Planned", "Geplant", "Planifié"],
    ViewAll => ["Attività", "Tareas", "Tasks", "Aufgaben", "Tâches"],
    NavAll => ["Tutte le attività", "Todas las tareas", "All tasks", "Alle Aufgaben", "Toutes les tâches"],
    MyLists => ["LE MIE LISTE", "MIS LISTAS", "MY LISTS", "MEINE LISTEN", "MES LISTES"],
    Settings => ["Impostazioni", "Configuración", "Settings", "Einstellungen", "Paramètres"],
    AutoOrder => ["Ordine automatico", "Orden automático", "Automatic order", "Automatische Reihenfolge", "Ordre automatique"],
    Remaining => ["{count} da completare", "{count} por completar", "{count} to complete", "{count} offen", "{count} à terminer"],
    DeleteList => ["Elimina lista", "Eliminar lista", "Delete list", "Liste löschen", "Supprimer la liste"],
    Add => ["Aggiungi", "Agregar", "Add", "Hinzufügen", "Ajouter"],
    NoTasks => ["Nessuna attività da mostrare", "No hay tareas para mostrar", "No tasks to show", "Keine Aufgaben anzuzeigen", "Aucune tâche à afficher"],
    CompletedHeading => ["COMPLETATE ({count})", "COMPLETADAS ({count})", "COMPLETED ({count})", "ERLEDIGT ({count})", "TERMINÉES ({count})"],
    HideCompleted => ["Nascondi completate ({count})", "Ocultar completadas ({count})", "Hide completed ({count})", "Erledigte ausblenden ({count})", "Masquer les terminées ({count})"],
    ShowCompleted => ["Mostra completate ({count})", "Mostrar completadas ({count})", "Show completed ({count})", "Erledigte anzeigen ({count})", "Afficher les terminées ({count})"],

    Details => ["Dettagli", "Detalles", "Details", "Details", "Détails"],
    DueLabel => ["SCADENZA", "VENCIMIENTO", "DUE DATE", "FÄLLIGKEIT", "ÉCHÉANCE"],
    RepetitionLabel => ["RIPETIZIONE", "REPETICIÓN", "REPEAT", "WIEDERHOLUNG", "RÉPÉTITION"],
    StepsLabel => ["PASSAGGI", "PASOS", "STEPS", "SCHRITTE", "ÉTAPES"],
    NotesLabel => ["NOTE", "NOTAS", "NOTES", "NOTIZEN", "NOTES"],
    SelectDatePlaceholder => ["Seleziona una data…", "Selecciona una fecha…", "Select a date…", "Datum auswählen…", "Sélectionner une date…"],
    StepsProgress => ["{done}/{total} passaggi", "{done}/{total} pasos", "{done}/{total} steps", "{done}/{total} Schritte", "{done}/{total} étapes"],
    DetailsHint => [
        "Titolo e note vengono salvati con Invio o uscendo dal campo. Fai clic su un passaggio per modificarlo e trascinalo per riordinarlo.",
        "El título y las notas se guardan con Intro o al salir del campo. Haz clic en un paso para editarlo y arrástralo para reordenarlo.",
        "Title and notes are saved on Enter or when leaving the field. Click a step to edit it and drag it to reorder.",
        "Titel und Notizen werden mit Eingabetaste oder beim Verlassen des Feldes gespeichert. Klicke auf einen Schritt, um ihn zu bearbeiten, und ziehe ihn zum Umsortieren.",
        "Le titre et les notes sont enregistrés avec Entrée ou en quittant le champ. Cliquez sur une étape pour la modifier et faites-la glisser pour la réordonner.",
    ],
    DeleteTask => ["Elimina attività", "Eliminar tarea", "Delete task", "Aufgabe löschen", "Supprimer la tâche"],
    AddMyDay => ["Aggiungi a La mia giornata", "Agregar a Mi día", "Add to My Day", "Zu Mein Tag hinzufügen", "Ajouter à Ma journée"],
    RemoveMyDay => ["Rimuovi da La mia giornata", "Quitar de Mi día", "Remove from My Day", "Aus Mein Tag entfernen", "Retirer de Ma journée"],
    MarkImportant => ["Segna come importante", "Marcar como importante", "Mark as important", "Als wichtig markieren", "Marquer comme important"],
    RemoveImportant => ["Rimuovi da Importante", "Quitar de Importante", "Remove from Important", "Aus Wichtig entfernen", "Retirer de Important"],
    MarkCompleted => ["Segna come completata", "Marcar como completada", "Mark as completed", "Als erledigt markieren", "Marquer comme terminée"],
    MarkIncomplete => ["Segna come non completata", "Marcar como no completada", "Mark as not completed", "Als nicht erledigt markieren", "Marquer comme non terminée"],
    DueMenu => ["Scadenza", "Vencimiento", "Due date", "Fälligkeit", "Échéance"],
    Today => ["Oggi", "Hoy", "Today", "Heute", "Aujourd'hui"],
    Tomorrow => ["Domani", "Mañana", "Tomorrow", "Morgen", "Demain"],
    PickDate => ["Seleziona data…", "Seleccionar fecha…", "Select date…", "Datum auswählen…", "Sélectionner une date…"],
    RemoveDue => ["Rimuovi scadenza", "Quitar vencimiento", "Remove due date", "Fälligkeit entfernen", "Supprimer l'échéance"],
    MoveTo => ["Sposta in…", "Mover a…", "Move to…", "Verschieben nach…", "Déplacer vers…"],
    SelectDueTitle => ["Seleziona la scadenza", "Selecciona el vencimiento", "Select due date", "Fälligkeit auswählen", "Sélectionner l'échéance"],

    ExternalSynced => ["Modifiche esterne sincronizzate", "Cambios externos sincronizados", "External changes synced", "Externe Änderungen synchronisiert", "Modifications externes synchronisées"],
    OrderingReadError => ["Errore lettura ordinamento: {error}", "Error al leer el orden: {error}", "Error reading ordering: {error}", "Fehler beim Lesen der Reihenfolge: {error}", "Erreur de lecture de l'ordre : {error}"],
    ReloadError => ["Errore ricaricamento: {error}", "Error al recargar: {error}", "Error reloading: {error}", "Fehler beim Neuladen: {error}", "Erreur de rechargement : {error}"],
    SyncError => ["Errore sincronizzazione: {error}", "Error de sincronización: {error}", "Sync error: {error}", "Synchronisierungsfehler: {error}", "Erreur de synchronisation : {error}"],
    TitleEmpty => ["Il titolo non può essere vuoto", "El título no puede estar vacío", "Title cannot be empty", "Der Titel darf nicht leer sein", "Le titre ne peut pas être vide"],
    CreateListFirst => ["Crea prima una lista", "Crea primero una lista", "Create a list first", "Zuerst eine Liste erstellen", "Créez d'abord une liste"],
    ListCreated => ["Lista {name} creata", "Lista {name} creada", "List {name} created", "Liste {name} erstellt", "Liste {name} créée"],
    TaskMoved => ["Attività spostata in {name}", "Tarea movida a {name}", "Task moved to {name}", "Aufgabe nach {name} verschoben", "Tâche déplacée vers {name}"],
    DefaultListUndeletable => [
        "La lista predefinita Attività non può essere eliminata",
        "La lista predeterminada Attività no se puede eliminar",
        "The default Attività list cannot be deleted",
        "Die Standardliste Attività kann nicht gelöscht werden",
        "La liste par défaut Attività ne peut pas être supprimée",
    ],
    ListDeleted => ["Lista spostata nella cartella .trash", "Lista movida a la carpeta .trash", "List moved to the .trash folder", "Liste in den Ordner .trash verschoben", "Liste déplacée dans le dossier .trash"],
    Saved => ["Salvato", "Guardado", "Saved", "Gespeichert", "Enregistré"],
    OrderSaved => ["Ordine salvato", "Orden guardado", "Order saved", "Reihenfolge gespeichert", "Ordre enregistré"],

    DeleteListTitle => ["Eliminare la lista “{name}”?", "¿Eliminar la lista «{name}»?", "Delete the list “{name}”?", "Liste „{name}“ löschen?", "Supprimer la liste « {name} » ?"],
    DeleteListDescription => [
        "La lista e i suoi passaggi verranno spostati nella cartella .trash.",
        "La lista y sus pasos se moverán a la carpeta .trash.",
        "The list and its steps will be moved to the .trash folder.",
        "Die Liste und ihre Schritte werden in den Ordner .trash verschoben.",
        "La liste et ses étapes seront déplacées dans le dossier .trash.",
    ],
    Delete => ["Elimina", "Eliminar", "Delete", "Löschen", "Supprimer"],
    Cancel => ["Annulla", "Cancelar", "Cancel", "Abbrechen", "Annuler"],

    Appearance => ["Aspetto", "Apariencia", "Appearance", "Darstellung", "Apparence"],
    AppTheme => ["Tema dell'applicazione", "Tema de la aplicación", "Application theme", "Design der Anwendung", "Thème de l'application"],
    DarkThemeActive => ["Tema scuro attivo", "Tema oscuro activo", "Dark theme active", "Dunkles Design aktiv", "Thème sombre actif"],
    LightThemeActive => ["Tema chiaro attivo", "Tema claro activo", "Light theme active", "Helles Design aktiv", "Thème clair actif"],
    UseLightTheme => ["Usa tema chiaro", "Usar tema claro", "Use light theme", "Helles Design verwenden", "Utiliser le thème clair"],
    UseDarkTheme => ["Usa tema scuro", "Usar tema oscuro", "Use dark theme", "Dunkles Design verwenden", "Utiliser le thème sombre"],
    LanguageLabel => ["Lingua", "Idioma", "Language", "Sprache", "Langue"],
    LanguageAutomatic => [
        "Rilevata dal sistema",
        "Detectado por el sistema",
        "Detected from the system",
        "Vom System erkannt",
        "Détectée par le système",
    ],
    StorageSection => ["Archiviazione", "Almacenamiento", "Storage", "Speicher", "Stockage"],
    CurrentDataFolder => ["Cartella dati corrente", "Carpeta de datos actual", "Current data folder", "Aktueller Datenordner", "Dossier de données actuel"],
    ChangeFolderWarning => [
        "Cambiare cartella non copia né sposta i dati esistenti.",
        "Cambiar de carpeta no copia ni mueve los datos existentes.",
        "Changing the folder does not copy or move existing data.",
        "Ein Ordnerwechsel kopiert oder verschiebt keine vorhandenen Daten.",
        "Changer de dossier ne copie ni ne déplace les données existantes.",
    ],
    ChooseFolder => ["Scegli cartella…", "Elegir carpeta…", "Choose folder…", "Ordner auswählen…", "Choisir un dossier…"],
    BackupSection => ["Backup ed esportazione", "Copia de seguridad y exportación", "Backup and export", "Sicherung und Export", "Sauvegarde et export"],
    BackupDescription => [
        "Il backup completo può includere dati eliminati e versioni in conflitto. L'esportazione contiene solo i dati attivi.",
        "La copia de seguridad completa puede incluir datos eliminados y versiones en conflicto. La exportación contiene solo los datos activos.",
        "A full backup can include deleted data and conflicting versions. Export contains only active data.",
        "Eine vollständige Sicherung kann gelöschte Daten und Konfliktversionen enthalten. Der Export enthält nur aktive Daten.",
        "Une sauvegarde complète peut inclure des données supprimées et des versions en conflit. L'export ne contient que les données actives.",
    ],
    IncludeRecovery => [
        "Includi cestino e conflitti nel backup completo",
        "Incluir papelera y conflictos en la copia de seguridad completa",
        "Include trash and conflicts in full backup",
        "Papierkorb und Konflikte in vollständige Sicherung einschließen",
        "Inclure la corbeille et les conflits dans la sauvegarde complète",
    ],
    CreateBackup => ["Crea backup completo…", "Crear copia de seguridad completa…", "Create full backup…", "Vollständige Sicherung erstellen…", "Créer une sauvegarde complète…"],
    ExportData => ["Esporta dati…", "Exportar datos…", "Export data…", "Daten exportieren…", "Exporter les données…"],
    ImportRestore => ["Importa o ripristina", "Importar o restaurar", "Import or restore", "Importieren oder wiederherstellen", "Importer ou restaurer"],
    RestoreDescription => [
        "L'archivio viene verificato e ripristinato solo in una cartella nuova o vuota. I dati correnti non vengono sovrascritti.",
        "El archivo se verifica y restaura solo en una carpeta nueva o vacía. Los datos actuales no se sobrescriben.",
        "The archive is verified and restored only into a new or empty folder. Current data is never overwritten.",
        "Das Archiv wird geprüft und nur in einen neuen oder leeren Ordner wiederhergestellt. Aktuelle Daten werden nicht überschrieben.",
        "L'archive est vérifié et restauré uniquement dans un dossier nouveau ou vide. Les données actuelles ne sont jamais écrasées.",
    ],
    ApplyImportedTheme => [
        "Applica il tema dell'archivio dopo il ripristino",
        "Aplicar el tema del archivo tras la restauración",
        "Apply the archive theme after restoring",
        "Design des Archivs nach der Wiederherstellung anwenden",
        "Appliquer le thème de l'archive après la restauration",
    ],
    ImportRestoreButton => ["Importa o ripristina…", "Importar o restaurar…", "Import or restore…", "Importieren oder wiederherstellen…", "Importer ou restaurer…"],
    Close => ["Chiudi", "Cerrar", "Close", "Schließen", "Fermer"],
    LastArchiveVerified => [
        "Ultimo archivio verificato: {lists} liste, {tasks} attività, {files} file{warnings}",
        "Último archivo verificado: {lists} listas, {tasks} tareas, {files} archivos{warnings}",
        "Last verified archive: {lists} lists, {tasks} tasks, {files} files{warnings}",
        "Zuletzt geprüftes Archiv: {lists} Listen, {tasks} Aufgaben, {files} Dateien{warnings}",
        "Dernière archive vérifiée : {lists} listes, {tasks} tâches, {files} fichiers{warnings}",
    ],

    ArchiveKindBackup => ["Backup", "Copia de seguridad", "Backup", "Sicherung", "Sauvegarde"],
    ArchiveKindExport => ["Esportazione", "Exportación", "Export", "Export", "Export"],
    ArchiveCreated => [
        "Archivio creato ({kind}): {path}",
        "Archivo creado ({kind}): {path}",
        "Archive created ({kind}): {path}",
        "Archiv erstellt ({kind}): {path}",
        "Archive créé ({kind}) : {path}",
    ],
    ArchiveFailed => [
        "Creazione archivio non riuscita: {error}",
        "Error al crear el archivo: {error}",
        "Archive creation failed: {error}",
        "Archiverstellung fehlgeschlagen: {error}",
        "Échec de la création de l'archive : {error}",
    ],
    OperationCancelled => ["Operazione annullata", "Operación cancelada", "Operation cancelled", "Vorgang abgebrochen", "Opération annulée"],
    SelectArchiveDestination => ["Seleziona la destinazione dell'archivio", "Selecciona el destino del archivo", "Select the archive destination", "Zielort des Archivs auswählen", "Sélectionner la destination de l'archive"],
    CreatingArchive => ["Creazione e verifica dell'archivio…", "Creando y verificando el archivo…", "Creating and verifying the archive…", "Archiv wird erstellt und geprüft…", "Création et vérification de l'archive…"],
    FileSelectionFailed => ["Selezione file non riuscita: {error}", "Error al seleccionar el archivo: {error}", "File selection failed: {error}", "Dateiauswahl fehlgeschlagen: {error}", "Échec de la sélection du fichier : {error}"],
    VerifyArchivePrompt => ["Verifica archivio", "Verificar archivo", "Verify archive", "Archiv prüfen", "Vérifier l'archive"],
    SelectZipArchive => ["Seleziona un archivio ZIP", "Selecciona un archivo ZIP", "Select a ZIP archive", "ZIP-Archiv auswählen", "Sélectionner une archive ZIP"],
    VerifyingArchive => ["Verifica dell'archivio…", "Verificando el archivo…", "Verifying the archive…", "Archiv wird geprüft…", "Vérification de l'archive…"],
    ArchiveVerified => ["Archivio verificato", "Archivo verificado", "Archive verified", "Archiv geprüft", "Archive vérifiée"],
    InvalidArchive => ["Archivio non valido: {error}", "Archivo no válido: {error}", "Invalid archive: {error}", "Ungültiges Archiv: {error}", "Archive non valide : {error}"],
    ArchiveSelectionFailed => ["Selezione archivio non riuscita: {error}", "Error al seleccionar el archivo: {error}", "Archive selection failed: {error}", "Archivauswahl fehlgeschlagen: {error}", "Échec de la sélection de l'archive : {error}"],
    RestoreConfirmDescription => [
        "{path}: {lists} liste, {tasks} attività e {files} file. Il ripristino richiederà una cartella nuova o vuota e non modificherà i dati correnti.",
        "{path}: {lists} listas, {tasks} tareas y {files} archivos. La restauración requerirá una carpeta nueva o vacía y no modificará los datos actuales.",
        "{path}: {lists} lists, {tasks} tasks and {files} files. Restoring will require a new or empty folder and will not modify current data.",
        "{path}: {lists} Listen, {tasks} Aufgaben und {files} Dateien. Für die Wiederherstellung ist ein neuer oder leerer Ordner erforderlich; aktuelle Daten werden nicht verändert.",
        "{path} : {lists} listes, {tasks} tâches et {files} fichiers. La restauration nécessite un dossier nouveau ou vide et ne modifiera pas les données actuelles.",
    ],
    RestoreWarnings => ["Avvisi: {warnings}", "Avisos: {warnings}", "Warnings: {warnings}", "Hinweise: {warnings}", "Avertissements : {warnings}"],
    RestoreConfirmTitle => ["Ripristinare questo archivio?", "¿Restaurar este archivo?", "Restore this archive?", "Dieses Archiv wiederherstellen?", "Restaurer cette archive ?"],
    RestoreDestinationPrompt => ["Ripristina in una cartella vuota", "Restaurar en una carpeta vacía", "Restore into an empty folder", "In einen leeren Ordner wiederherstellen", "Restaurer dans un dossier vide"],
    SelectEmptyFolder => ["Seleziona una cartella nuova o vuota", "Selecciona una carpeta nueva o vacía", "Select a new or empty folder", "Neuen oder leeren Ordner auswählen", "Sélectionner un dossier nouveau ou vide"],
    RestoringFiles => ["Ripristino e verifica dei file…", "Restaurando y verificando los archivos…", "Restoring and verifying files…", "Dateien werden wiederhergestellt und geprüft…", "Restauration et vérification des fichiers…"],
    RestoreExtractedOrderingError => [
        "Archivio estratto in {path}, ma ordinamento non valido: {error}",
        "Archivo extraído en {path}, pero el orden no es válido: {error}",
        "Archive extracted to {path}, but ordering is invalid: {error}",
        "Archiv nach {path} entpackt, aber die Reihenfolge ist ungültig: {error}",
        "Archive extraite dans {path}, mais l'ordre est invalide : {error}",
    ],
    RestoreCompleted => ["Ripristino completato in {path}", "Restauración completada en {path}", "Restore completed in {path}", "Wiederherstellung abgeschlossen in {path}", "Restauration terminée dans {path}"],
    RestoreCompletedSettingsError => [
        "Ripristino completato, impostazioni non salvate: {error}",
        "Restauración completada, configuración no guardada: {error}",
        "Restore completed, settings not saved: {error}",
        "Wiederherstellung abgeschlossen, Einstellungen nicht gespeichert: {error}",
        "Restauration terminée, paramètres non enregistrés : {error}",
    ],
    RestoreExtractedLoadError => [
        "Archivio estratto in {path}, ma caricamento non riuscito: {error}",
        "Archivo extraído en {path}, pero la carga falló: {error}",
        "Archive extracted to {path}, but loading failed: {error}",
        "Archiv nach {path} entpackt, aber das Laden ist fehlgeschlagen: {error}",
        "Archive extraite dans {path}, mais le chargement a échoué : {error}",
    ],
    RestoreExtractedOpenError => [
        "Archivio estratto in {path}, ma apertura non riuscita: {error}",
        "Archivo extraído en {path}, pero la apertura falló: {error}",
        "Archive extracted to {path}, but opening failed: {error}",
        "Archiv nach {path} entpackt, aber das Öffnen ist fehlgeschlagen: {error}",
        "Archive extraite dans {path}, mais l'ouverture a échoué : {error}",
    ],
    RestoreFailed => ["Ripristino non riuscito: {error}", "Error al restaurar: {error}", "Restore failed: {error}", "Wiederherstellung fehlgeschlagen: {error}", "Échec de la restauration : {error}"],
    RestoreCancelled => ["Ripristino annullato", "Restauración cancelada", "Restore cancelled", "Wiederherstellung abgebrochen", "Restauration annulée"],
    FolderSelectionFailed => ["Selezione cartella non riuscita: {error}", "Error al seleccionar la carpeta: {error}", "Folder selection failed: {error}", "Ordnerauswahl fehlgeschlagen: {error}", "Échec de la sélection du dossier : {error}"],
    UseThisFolderPrompt => ["Usa questa cartella", "Usar esta carpeta", "Use this folder", "Diesen Ordner verwenden", "Utiliser ce dossier"],
    SelectDataFolder => ["Seleziona la cartella dati", "Selecciona la carpeta de datos", "Select the data folder", "Datenordner auswählen", "Sélectionner le dossier de données"],
    DataFolderConfigured => ["Cartella dati configurata", "Carpeta de datos configurada", "Data folder configured", "Datenordner konfiguriert", "Dossier de données configuré"],
    FolderOpenedSettingsError => [
        "Cartella aperta, impostazioni non salvate: {error}",
        "Carpeta abierta, configuración no guardada: {error}",
        "Folder opened, settings not saved: {error}",
        "Ordner geöffnet, Einstellungen nicht gespeichert: {error}",
        "Dossier ouvert, paramètres non enregistrés : {error}",
    ],
    ThemePreferenceSaved => ["Preferenza tema salvata", "Preferencia de tema guardada", "Theme preference saved", "Design-Einstellung gespeichert", "Préférence de thème enregistrée"],
    ThemeSaveError => [
        "Tema modificato, impostazione non salvata: {error}",
        "Tema cambiado, configuración no guardada: {error}",
        "Theme changed, setting not saved: {error}",
        "Design geändert, Einstellung nicht gespeichert: {error}",
        "Thème modifié, paramètre non enregistré : {error}",
    ],

    UpdatesSection => ["Aggiornamenti", "Actualizaciones", "Updates", "Updates", "Mises à jour"],
    UpdateDescription => [
        "La verifica contatta GitHub e non invia dati personali.",
        "La comprobación contacta con GitHub y no envía datos personales.",
        "The check contacts GitHub and does not send personal data.",
        "Die Prüfung kontaktiert GitHub und sendet keine persönlichen Daten.",
        "La vérification contacte GitHub et n'envoie aucune donnée personnelle.",
    ],
    UpdateChecking => ["Controllo aggiornamenti…", "Buscando actualizaciones…", "Checking for updates…", "Suche nach Updates…", "Recherche de mises à jour…"],
    UpdateUpToDate => [
        "Applicazione aggiornata (v{version})",
        "Aplicación actualizada (v{version})",
        "Application is up to date (v{version})",
        "Anwendung ist aktuell (v{version})",
        "Application à jour (v{version})",
    ],
    UpdateAvailable => [
        "Nuova versione {version} disponibile",
        "Nueva versión {version} disponible",
        "New version {version} available",
        "Neue Version {version} verfügbar",
        "Nouvelle version {version} disponible",
    ],
    UpdateCurrentVersion => ["Versione corrente: {version}", "Versión actual: {version}", "Current version: {version}", "Aktuelle Version: {version}", "Version actuelle : {version}"],
    CheckUpdates => ["Controlla aggiornamenti", "Buscar actualizaciones", "Check for updates", "Nach Updates suchen", "Rechercher des mises à jour"],
    OpenReleasePage => ["Apri pagina release", "Abrir página de versiones", "Open release page", "Release-Seite öffnen", "Ouvrir la page des versions"],
    UpdateError => [
        "Impossibile verificare gli aggiornamenti",
        "No se pudieron buscar actualizaciones",
        "Unable to check for updates",
        "Updates konnten nicht geprüft werden",
        "Impossible de vérifier les mises à jour",
    ],

    ArchiveOpenError => [
        "Errore apertura archivio: {error}",
        "Error al abrir el archivo de datos: {error}",
        "Error opening archive: {error}",
        "Fehler beim Öffnen des Archivs: {error}",
        "Erreur d'ouverture de l'archive : {error}",
    ],
    ArchiveOpenFatal => [
        "impossibile aprire l'archivio locale",
        "no se pudo abrir el archivo local",
        "unable to open the local archive",
        "lokales Archiv kann nicht geöffnet werden",
        "impossible d'ouvrir l'archive locale",
    ],
    BadgeThreadStart => [
        "impossibile avviare il thread del badge",
        "no se pudo iniciar el hilo de la insignia",
        "unable to start the badge thread",
        "Badge-Thread kann nicht gestartet werden",
        "impossible de démarrer le thread du badge",
    ],
    McpServerError => [
        "Errore server MCP: {error}",
        "Error del servidor MCP: {error}",
        "MCP server error: {error}",
        "MCP-Serverfehler: {error}",
        "Erreur du serveur MCP : {error}",
    ],
    SettingSaveError => [
        "Impostazione non salvata: {error}",
        "Configuración no guardada: {error}",
        "Setting not saved: {error}",
        "Einstellung nicht gespeichert: {error}",
        "Paramètre non enregistré : {error}",
    ],
    AutoCheckUpdates => [
        "Controlla aggiornamenti all'avvio",
        "Buscar actualizaciones al iniciar",
        "Check for updates on startup",
        "Beim Start nach Updates suchen",
        "Rechercher les mises à jour au démarrage",
    ],
    CannotCreatePath => [
        "Impossibile creare {path}",
        "No se pudo crear {path}",
        "Unable to create {path}",
        "{path} konnte nicht erstellt werden",
        "Impossible de créer {path}",
    ],
    CannotReadPath => [
        "Impossibile leggere {path}",
        "No se pudo leer {path}",
        "Unable to read {path}",
        "{path} konnte nicht gelesen werden",
        "Impossible de lire {path}",
    ],
    CannotSavePath => [
        "Impossibile salvare {path}",
        "No se pudo guardar {path}",
        "Unable to save {path}",
        "{path} konnte nicht gespeichert werden",
        "Impossible d'enregistrer {path}",
    ],
    CannotOpenPath => [
        "Impossibile aprire {path}",
        "No se pudo abrir {path}",
        "Unable to open {path}",
        "{path} konnte nicht geöffnet werden",
        "Impossible d'ouvrir {path}",
    ],
    DataFolderMissing => [
        "La cartella dati non esiste: {path}",
        "La carpeta de datos no existe: {path}",
        "The data folder does not exist: {path}",
        "Der Datenordner existiert nicht: {path}",
        "Le dossier de données n'existe pas : {path}",
    ],
    InvalidListName => [
        "Nome lista non valido",
        "Nombre de lista no válido",
        "Invalid list name",
        "Ungültiger Listenname",
        "Nom de liste non valide",
    ],
    EmptyListName => [
        "Il nome della lista non può essere vuoto",
        "El nombre de la lista no puede estar vacío",
        "The list name cannot be empty",
        "Der Listenname darf nicht leer sein",
        "Le nom de la liste ne peut pas être vide",
    ],
    InvalidFileName => [
        "Nome file non valido",
        "Nombre de archivo no válido",
        "Invalid file name",
        "Ungültiger Dateiname",
        "Nom de fichier non valide",
    ],
    ListExists => [
        "La lista {name} esiste già",
        "La lista {name} ya existe",
        "The list {name} already exists",
        "Die Liste {name} existiert bereits",
        "La liste {name} existe déjà",
    ],
    ConflictSaved => [
        "Conflitto con una modifica esterna. La versione locale è stata salvata in {path}",
        "Conflicto con un cambio externo. La versión local se guardó en {path}",
        "Conflict with an external change. The local version was saved to {path}",
        "Konflikt mit einer externen Änderung. Die lokale Version wurde in {path} gespeichert",
        "Conflit avec une modification externe. La version locale a été enregistrée dans {path}",
    ],
    InvalidSavePath => [
        "Percorso di salvataggio non valido",
        "Ruta de guardado no válida",
        "Invalid save path",
        "Ungültiger Speicherpfad",
        "Chemin d'enregistrement non valide",
    ],
    ManifestTooLarge => [
        "Il manifest supera la dimensione massima supportata",
        "El manifiesto supera el tamaño máximo admitido",
        "The manifest exceeds the maximum supported size",
        "Das Manifest überschreitet die maximal unterstützte Größe",
        "Le manifeste dépasse la taille maximale prise en charge",
    ],
    FileChangedDuringArchive => [
        "Il file {path} è cambiato durante la creazione dell'archivio",
        "El archivo {path} cambió durante la creación del archivo comprimido",
        "The file {path} changed while creating the archive",
        "Die Datei {path} hat sich während der Archiverstellung geändert",
        "Le fichier {path} a changé pendant la création de l'archive",
    ],
    DataChangedRetry => [
        "I dati sono cambiati durante la creazione dell'archivio; riprova",
        "Los datos cambiaron mientras se creaba el archivo comprimido; inténtalo de nuevo",
        "Data changed while creating the archive; try again",
        "Die Daten haben sich während der Archiverstellung geändert; bitte erneut versuchen",
        "Les données ont changé pendant la création de l'archive ; réessayez",
    ],
    PrepareDestination => [
        "Impossibile preparare la destinazione {path}",
        "No se pudo preparar el destino {path}",
        "Unable to prepare destination {path}",
        "Ziel {path} konnte nicht vorbereitet werden",
        "Impossible de préparer la destination {path}",
    ],
    PublishRestore => [
        "Impossibile pubblicare il ripristino in {path}",
        "No se pudo publicar la restauración en {path}",
        "Unable to publish restore in {path}",
        "Wiederherstellung konnte nicht nach {path} veröffentlicht werden",
        "Impossible de publier la restauration dans {path}",
    ],
    SymlinkUnsupportedPath => [
        "Il collegamento simbolico {path} non è supportato negli archivi",
        "El enlace simbólico {path} no es compatible con los archivos",
        "Symbolic link {path} is not supported in archives",
        "Der symbolische Link {path} wird in Archiven nicht unterstützt",
        "Le lien symbolique {path} n'est pas pris en charge dans les archives",
    ],
    NoListsToArchive => [
        "Nessuna lista da includere nell'archivio",
        "No hay listas que incluir en el archivo",
        "No lists to include in the archive",
        "Keine Listen zum Aufnehmen in das Archiv",
        "Aucune liste à inclure dans l'archive",
    ],
    DataTooLargeForArchive => [
        "I dati superano i limiti supportati per un archivio",
        "Los datos superan los límites admitidos para un archivo",
        "Data exceeds the limits supported for an archive",
        "Die Daten überschreiten die für ein Archiv unterstützten Grenzen",
        "Les données dépassent les limites prises en charge pour une archive",
    ],
    InvalidDataPath => [
        "Percorso dati non valido: {path}",
        "Ruta de datos no válida: {path}",
        "Invalid data path: {path}",
        "Ungültiger Datenpfad: {path}",
        "Chemin de données non valide : {path}",
    ],
    ArchiveNamesUtf8 => [
        "I nomi dei file da archiviare devono essere UTF-8",
        "Los nombres de archivo que se van a archivar deben ser UTF-8",
        "File names to archive must be UTF-8",
        "Dateinamen für das Archiv müssen UTF-8 sein",
        "Les noms de fichiers à archiver doivent être en UTF-8",
    ],
    FileTooLarge => [
        "Il file {path} è troppo grande",
        "El archivo {path} es demasiado grande",
        "The file {path} is too large",
        "Die Datei {path} ist zu groß",
        "Le fichier {path} est trop volumineux",
    ],
    InvalidZip => [
        "Archivio ZIP non valido",
        "Archivo ZIP no válido",
        "Invalid ZIP archive",
        "Ungültiges ZIP-Archiv",
        "Archive ZIP non valide",
    ],
    TooManyFiles => [
        "L'archivio contiene troppi file",
        "El archivo contiene demasiados archivos",
        "The archive contains too many files",
        "Das Archiv enthält zu viele Dateien",
        "L'archive contient trop de fichiers",
    ],
    SymlinksUnsupported => [
        "I collegamenti simbolici non sono supportati",
        "Los enlaces simbólicos no son compatibles",
        "Symbolic links are not supported",
        "Symbolische Links werden nicht unterstützt",
        "Les liens symboliques ne sont pas pris en charge",
    ],
    FileExceedsMaxSize => [
        "Il file {name} supera la dimensione massima supportata",
        "El archivo {name} supera el tamaño máximo admitido",
        "The file {name} exceeds the maximum supported size",
        "Die Datei {name} überschreitet die maximal unterstützte Größe",
        "Le fichier {name} dépasse la taille maximale prise en charge",
    ],
    InvalidArchiveSize => [
        "Dimensione archivio non valida",
        "Tamaño de archivo no válido",
        "Invalid archive size",
        "Ungültige Archivgröße",
        "Taille d'archive non valide",
    ],
    ArchiveTooLarge => [
        "L'archivio supera la dimensione massima supportata",
        "El archivo supera el tamaño máximo admitido",
        "The archive exceeds the maximum supported size",
        "Das Archiv überschreitet die maximal unterstützte Größe",
        "L'archive dépasse la taille maximale prise en charge",
    ],
    DuplicateOrAmbiguousPaths => [
        "L'archivio contiene percorsi duplicati o ambigui",
        "El archivo contiene rutas duplicadas o ambiguas",
        "The archive contains duplicate or ambiguous paths",
        "Das Archiv enthält doppelte oder mehrdeutige Pfade",
        "L'archive contient des chemins en double ou ambigus",
    ],
    InvalidManifest => [
        "Manifest dell'archivio non valido",
        "Manifiesto del archivo no válido",
        "Invalid archive manifest",
        "Ungültiges Archivmanifest",
        "Manifeste de l'archive non valide",
    ],
    UnsupportedArchiveFormat => [
        "Versione o formato dell'archivio non supportato",
        "Versión o formato del archivo no compatible",
        "Unsupported archive version or format",
        "Nicht unterstützte Archivversion oder nicht unterstütztes Format",
        "Version ou format d'archive non pris en charge",
    ],
    InvalidArchivePreferences => [
        "Preferenze dell'archivio non valide",
        "Preferencias del archivo no válidas",
        "Invalid archive preferences",
        "Ungültige Archiveinstellungen",
        "Préférences de l'archive non valides",
    ],
    ManifestInvalidOrDuplicatePath => [
        "Il manifest contiene un percorso non valido o duplicato",
        "El manifiesto contiene una ruta no válida o duplicada",
        "The manifest contains an invalid or duplicate path",
        "Das Manifest enthält einen ungültigen oder doppelten Pfad",
        "Le manifeste contient un chemin non valide ou en double",
    ],
    FileNotInManifest => [
        "Il file {name} non è dichiarato nel manifest",
        "El archivo {name} no está declarado en el manifiesto",
        "The file {name} is not declared in the manifest",
        "Die Datei {name} ist nicht im Manifest deklariert",
        "Le fichier {name} n'est pas déclaré dans le manifeste",
    ],
    FileSizeMismatch => [
        "La dimensione di {name} non corrisponde al manifest",
        "El tamaño de {name} no coincide con el manifiesto",
        "The size of {name} does not match the manifest",
        "Die Größe von {name} stimmt nicht mit dem Manifest überein",
        "La taille de {name} ne correspond pas au manifeste",
    ],
    IncompleteArchive => [
        "L'archivio è incompleto",
        "El archivo está incompleto",
        "The archive is incomplete",
        "Das Archiv ist unvollständig",
        "L'archive est incomplète",
    ],
    ChecksumMismatch => [
        "Il checksum di {name} non corrisponde",
        "La suma de comprobación de {name} no coincide",
        "The checksum of {name} does not match",
        "Die Prüfsumme von {name} stimmt nicht überein",
        "La somme de contrôle de {name} ne correspond pas",
    ],
    InvalidRestorePath => [
        "Percorso di ripristino non valido",
        "Ruta de restauración no válida",
        "Invalid restore path",
        "Ungültiger Wiederherstellungspfad",
        "Chemin de restauration non valide",
    ],
    ExtractEntryFailed => [
        "Impossibile estrarre {name}",
        "No se pudo extraer {name}",
        "Unable to extract {name}",
        "{name} konnte nicht extrahiert werden",
        "Impossible d'extraire {name}",
    ],
    NoRestorableLists => [
        "L'archivio non contiene liste ripristinabili",
        "El archivo no contiene listas que se puedan restaurar",
        "The archive contains no restorable lists",
        "Das Archiv enthält keine wiederherstellbaren Listen",
        "L'archive ne contient aucune liste restaurable",
    ],
    TasksWithoutExplicitId => [
        "{count} attività senza ID esplicito",
        "{count} tareas sin ID explícito",
        "{count} tasks without an explicit ID",
        "{count} Aufgaben ohne explizite ID",
        "{count} tâches sans ID explicite",
    ],
    DuplicateIdReferences => [
        "{count} riferimenti a ID duplicati",
        "{count} referencias a ID duplicados",
        "{count} references to duplicate IDs",
        "{count} Verweise auf doppelte IDs",
        "{count} références à des ID en double",
    ],
    NotUtf8 => [
        "{path} non contiene testo UTF-8",
        "{path} no contiene texto UTF-8",
        "{path} does not contain UTF-8 text",
        "{path} enthält keinen UTF-8-Text",
        "{path} ne contient pas de texte UTF-8",
    ],
    InvalidOrderingFile => [
        "Il file ordering.json non è valido",
        "El archivo ordering.json no es válido",
        "The ordering.json file is invalid",
        "Die Datei ordering.json ist ungültig",
        "Le fichier ordering.json n'est pas valide",
    ],
    ReadArchiveEntry => [
        "Impossibile leggere una voce dell'archivio",
        "No se pudo leer una entrada del archivo",
        "Unable to read an archive entry",
        "Ein Archiveintrag konnte nicht gelesen werden",
        "Impossible de lire une entrée de l'archive",
    ],
    EntryTooLarge => [
        "Una voce dell'archivio supera la dimensione massima",
        "Una entrada del archivo supera el tamaño máximo",
        "An archive entry exceeds the maximum size",
        "Ein Archiveintrag überschreitet die maximale Größe",
        "Une entrée de l'archive dépasse la taille maximale",
    ],
    MissingArchiveEntry => [
        "Voce mancante nell'archivio: {name}",
        "Falta una entrada en el archivo: {name}",
        "Missing archive entry: {name}",
        "Fehlender Archiveintrag: {name}",
        "Entrée manquante dans l'archive : {name}",
    ],
    CannotVerifyPath => [
        "Impossibile verificare {path}",
        "No se pudo verificar {path}",
        "Unable to verify {path}",
        "{path} konnte nicht überprüft werden",
        "Impossible de vérifier {path}",
    ],
    RestoreVerificationFailed => [
        "Verifica del ripristino non riuscita per {path}",
        "Falló la verificación de la restauración para {path}",
        "Restore verification failed for {path}",
        "Wiederherstellungsprüfung für {path} fehlgeschlagen",
        "Échec de la vérification de la restauration pour {path}",
    ],
    DestinationNotFolder => [
        "La destinazione non è una cartella",
        "El destino no es una carpeta",
        "The destination is not a folder",
        "Das Ziel ist kein Ordner",
        "La destination n'est pas un dossier",
    ],
    DestinationNotEmpty => [
        "La cartella di destinazione deve essere vuota",
        "La carpeta de destino debe estar vacía",
        "The destination folder must be empty",
        "Der Zielordner muss leer sein",
        "Le dossier de destination doit être vide",
    ],
    DestinationParentMissing => [
        "La cartella genitrice della destinazione non esiste",
        "La carpeta principal del destino no existe",
        "The destination parent folder does not exist",
        "Der übergeordnete Zielordner existiert nicht",
        "Le dossier parent de la destination n'existe pas",
    ],
    InvalidDestinationPath => [
        "Percorso di destinazione non valido",
        "Ruta de destino no válida",
        "Invalid destination path",
        "Ungültiger Zielpfad",
        "Chemin de destination non valide",
    ],
    InvalidArchivePath => [
        "Percorso archivio non valido: {path}",
        "Ruta de archivo no válida: {path}",
        "Invalid archive path: {path}",
        "Ungültiger Archivpfad: {path}",
        "Chemin d'archive non valide : {path}",
    ],
    IncompatibleFileName => [
        "Nome file non compatibile nell'archivio: {part}",
        "Nombre de archivo no compatible en el archivo: {part}",
        "Incompatible file name in archive: {part}",
        "Ungeeigneter Dateiname im Archiv: {part}",
        "Nom de fichier incompatible dans l'archive : {part}",
    ],
    BadgeDescription => [
        "{count} attività in scadenza o scadute",
        "{count} tareas vencidas o próximas a vencer",
        "{count} tasks due or overdue",
        "{count} Aufgaben fällig oder überfällig",
        "{count} tâches à échéance ou en retard",
    ],
    DataDirRequiresPath => [
        "--data-dir richiede un percorso",
        "--data-dir requiere una ruta",
        "--data-dir requires a path",
        "--data-dir erfordert einen Pfad",
        "--data-dir nécessite un chemin",
    ],
    StartMcpRuntime => [
        "Impossibile avviare il runtime MCP",
        "No se pudo iniciar el runtime MCP",
        "Unable to start the MCP runtime",
        "MCP-Laufzeit konnte nicht gestartet werden",
        "Impossible de démarrer le runtime MCP",
    ],
    StartMcpServer => [
        "Impossibile avviare il server MCP",
        "No se pudo iniciar el servidor MCP",
        "Unable to start the MCP server",
        "MCP-Server konnte nicht gestartet werden",
        "Impossible de démarrer le serveur MCP",
    ],
    McpServerFailed => [
        "Server MCP terminato con errore",
        "El servidor MCP terminó con error",
        "MCP server terminated with an error",
        "MCP-Server wurde mit einem Fehler beendet",
        "Le serveur MCP s'est arrêté avec une erreur",
    ],
    TaskNotFound => [
        "Attività non trovata: {id}",
        "Tarea no encontrada: {id}",
        "Task not found: {id}",
        "Aufgabe nicht gefunden: {id}",
        "Tâche introuvable : {id}",
    ],
    ListNotFound => [
        "Lista non trovata: {name}",
        "Lista no encontrada: {name}",
        "List not found: {name}",
        "Liste nicht gefunden: {name}",
        "Liste introuvable : {name}",
    ],
    InvalidDate => [
        "Data non valida: {value}. Usa il formato YYYY-MM-DD",
        "Fecha no válida: {value}. Usa el formato YYYY-MM-DD",
        "Invalid date: {value}. Use the YYYY-MM-DD format",
        "Ungültiges Datum: {value}. Verwende das Format YYYY-MM-DD",
        "Date non valide : {value}. Utilisez le format YYYY-MM-DD",
    ],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_locales_and_falls_back_to_english() {
        assert_eq!(Lang::from_locale("it_IT.UTF-8"), Some(Lang::It));
        assert_eq!(Lang::from_locale("es-MX"), Some(Lang::Es));
        assert_eq!(Lang::from_locale("de_DE"), Some(Lang::De));
        assert_eq!(Lang::from_locale("fr_CA"), Some(Lang::Fr));
        assert_eq!(Lang::from_locale("en_US"), Some(Lang::En));
        assert_eq!(Lang::from_locale("ja_JP"), None);
    }

    #[test]
    fn templates_replace_named_arguments() {
        let message = Lang::En.tf(Key::Remaining, &[("count", "3")]);
        assert_eq!(message, "3 to complete");
        let message = Lang::De.tf(Key::RecurrenceEveryNDays, &[("n", "2")]);
        assert_eq!(message, "Alle 2 Tage");
    }
}
