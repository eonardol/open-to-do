use std::collections::BTreeMap;

use chrono::{Duration, Local, Months, NaiveDate};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub title: String,
    pub completed: bool,
}

impl Step {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            completed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recurrence {
    Daily(u32),
    Weekly(u32),
    Monthly(u32),
    Yearly(u32),
}

impl Recurrence {
    pub fn parse(value: &str) -> Option<Self> {
        let split_at = value.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        let (amount, unit) = value.split_at(split_at);
        let interval = if amount.is_empty() {
            1
        } else {
            amount.parse::<u32>().ok()?.max(1)
        };

        match unit {
            "d" => Some(Self::Daily(interval)),
            "w" => Some(Self::Weekly(interval)),
            "m" => Some(Self::Monthly(interval)),
            "y" => Some(Self::Yearly(interval)),
            _ => None,
        }
    }

    pub fn as_tag(self) -> String {
        match self {
            Self::Daily(n) => format!("{n}d"),
            Self::Weekly(n) => format!("{n}w"),
            Self::Monthly(n) => format!("{n}m"),
            Self::Yearly(n) => format!("{n}y"),
        }
    }

    pub fn label(self) -> String {
        let (n, singular, plural) = match self {
            Self::Daily(n) => (n, "giorno", "giorni"),
            Self::Weekly(n) => (n, "settimana", "settimane"),
            Self::Monthly(n) => (n, "mese", "mesi"),
            Self::Yearly(n) => (n, "anno", "anni"),
        };
        if n == 1 {
            format!("Ogni {singular}")
        } else {
            format!("Ogni {n} {plural}")
        }
    }

    pub fn next(self, date: NaiveDate) -> NaiveDate {
        match self {
            Self::Daily(n) => date + Duration::days(i64::from(n)),
            Self::Weekly(n) => date + Duration::weeks(i64::from(n)),
            Self::Monthly(n) => date
                .checked_add_months(Months::new(n))
                .unwrap_or(date + Duration::days(i64::from(n) * 30)),
            Self::Yearly(n) => date
                .checked_add_months(Months::new(n * 12))
                .unwrap_or(date + Duration::days(i64::from(n) * 365)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub completed: bool,
    pub completion_date: Option<NaiveDate>,
    pub creation_date: Option<NaiveDate>,
    pub priority: Option<char>,
    pub due: Option<NaiveDate>,
    pub my_day: Option<NaiveDate>,
    pub starred: bool,
    pub recurrence: Option<Recurrence>,
    pub projects: Vec<String>,
    pub contexts: Vec<String>,
    pub extra: BTreeMap<String, String>,
    pub notes: String,
    pub steps: Vec<Step>,
}

impl Task {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            title: title.into(),
            completed: false,
            completion_date: None,
            creation_date: Some(Local::now().date_naive()),
            priority: None,
            due: None,
            my_day: None,
            starred: false,
            recurrence: None,
            projects: Vec::new(),
            contexts: Vec::new(),
            extra: BTreeMap::new(),
            notes: String::new(),
            steps: Vec::new(),
        }
    }

    pub fn toggle_my_day(&mut self, today: NaiveDate) {
        self.my_day = if self.my_day == Some(today) {
            None
        } else {
            Some(today)
        };
    }

    /// Completes a task and returns the next open occurrence, when recurring.
    pub fn set_completed(&mut self, completed: bool, today: NaiveDate) -> Option<Task> {
        if self.completed == completed {
            return None;
        }

        self.completed = completed;
        self.completion_date = completed.then_some(today);
        if !completed || self.recurrence.is_none() {
            return None;
        }

        let recurrence = self.recurrence.expect("checked above");
        let mut next = self.clone();
        next.id = Uuid::new_v4().simple().to_string();
        next.completed = false;
        next.completion_date = None;
        next.creation_date = Some(today);
        next.due = Some(recurrence.next(self.due.unwrap_or(today)));
        next.my_day = None;
        next.steps
            .iter_mut()
            .for_each(|step| step.completed = false);
        Some(next)
    }
}

pub const DEFAULT_LIST_NAME: &str = "Attività";
pub const DEFAULT_LIST_FILE_NAME: &str = "Attività.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskList {
    pub name: String,
    pub file_name: String,
    pub tasks: Vec<Task>,
}

impl TaskList {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            file_name: format!("{name}.txt"),
            name,
            tasks: Vec::new(),
        }
    }

    pub fn default_list() -> Self {
        Self::new(DEFAULT_LIST_NAME)
    }

    pub fn is_default(&self) -> bool {
        self.file_name == DEFAULT_LIST_FILE_NAME
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }

    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewFilter {
    MyDay,
    Important,
    Planned,
    All,
    List(String),
}

impl ViewFilter {
    pub fn title(&self) -> &str {
        match self {
            Self::MyDay => "La mia giornata",
            Self::Important => "Importante",
            Self::Planned => "Pianificato",
            Self::All => "Attività",
            Self::List(name) => name,
        }
    }

    pub fn matches(&self, task: &Task, list: &TaskList, today: NaiveDate) -> bool {
        match self {
            Self::MyDay => task.my_day == Some(today),
            Self::Important => task.starred,
            Self::Planned => task.due.is_some(),
            Self::All => true,
            Self::List(file_name) => &list.file_name == file_name,
        }
    }
}
