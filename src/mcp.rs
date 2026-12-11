use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, anyhow};
use chrono::{Local, NaiveDate};
use rmcp::{
    Json, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{Implementation, ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router,
    transport::stdio_pipes,
};
use serde::{Deserialize, Serialize};

use crate::{AppSettings, Storage, Task, TaskList, ViewFilter};

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
enum TaskView {
    MyDay,
    Important,
    Planned,
    All,
}

impl TaskView {
    fn filter(self) -> ViewFilter {
        match self {
            Self::MyDay => ViewFilter::MyDay,
            Self::Important => ViewFilter::Important,
            Self::Planned => ViewFilter::Planned,
            Self::All => ViewFilter::All,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
struct ListTasksRequest {
    #[schemars(
        description = "Optional list name or file name, for example Attività or Attività.txt"
    )]
    list: Option<String>,
    #[schemars(
        description = "Optional smart view: my-day, important, planned or all. Defaults to all"
    )]
    view: Option<TaskView>,
    #[schemars(description = "Case-insensitive text search on task title and notes")]
    query: Option<String>,
    #[schemars(description = "Include completed tasks. Defaults to false")]
    #[serde(default)]
    include_completed: bool,
    #[schemars(description = "Maximum number of tasks to return, from 1 to 500. Defaults to 100")]
    limit: Option<usize>,
    #[schemars(
        description = "Optional reference date in YYYY-MM-DD format. Defaults to the local date"
    )]
    today: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
struct GetTaskRequest {
    #[schemars(description = "List name or file name")]
    list: String,
    #[schemars(description = "Stable task ID from the todo.txt id: field")]
    id: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct ListInfo {
    name: String,
    file_name: String,
    total_tasks: usize,
    open_tasks: usize,
    completed_tasks: usize,
    due_tasks: usize,
    overdue_tasks: usize,
    my_day_tasks: usize,
    important_tasks: usize,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct TaskSummary {
    list: String,
    id: String,
    title: String,
    completed: bool,
    due: Option<String>,
    my_day: Option<String>,
    starred: bool,
    priority: Option<String>,
    recurrence: Option<String>,
    projects: Vec<String>,
    contexts: Vec<String>,
    steps_done: usize,
    steps_total: usize,
    has_notes: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct TaskPage {
    total: usize,
    returned: usize,
    truncated: bool,
    tasks: Vec<TaskSummary>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct StepInfo {
    title: String,
    completed: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct TaskDetail {
    list: String,
    file_name: String,
    id: String,
    title: String,
    completed: bool,
    completion_date: Option<String>,
    creation_date: Option<String>,
    due: Option<String>,
    my_day: Option<String>,
    starred: bool,
    priority: Option<String>,
    recurrence: Option<String>,
    projects: Vec<String>,
    contexts: Vec<String>,
    notes: String,
    steps: Vec<StepInfo>,
    extra: BTreeMap<String, String>,
}

impl TaskSummary {
    fn from_task(list: &TaskList, task: &Task) -> Self {
        Self {
            list: list.name.clone(),
            id: task.id.clone(),
            title: task.title.clone(),
            completed: task.completed,
            due: format_date(task.due),
            my_day: format_date(task.my_day),
            starred: task.starred,
            priority: task.priority.map(|priority| priority.to_string()),
            recurrence: task.recurrence.map(|recurrence| recurrence.as_tag()),
            projects: task.projects.clone(),
            contexts: task.contexts.clone(),
            steps_done: task.steps.iter().filter(|step| step.completed).count(),
            steps_total: task.steps.len(),
            has_notes: !task.notes.trim().is_empty(),
        }
    }
}

impl TaskDetail {
    fn from_task(list: &TaskList, task: &Task) -> Self {
        Self {
            list: list.name.clone(),
            file_name: list.file_name.clone(),
            id: task.id.clone(),
            title: task.title.clone(),
            completed: task.completed,
            completion_date: format_date(task.completion_date),
            creation_date: format_date(task.creation_date),
            due: format_date(task.due),
            my_day: format_date(task.my_day),
            starred: task.starred,
            priority: task.priority.map(|priority| priority.to_string()),
            recurrence: task.recurrence.map(|recurrence| recurrence.as_tag()),
            projects: task.projects.clone(),
            contexts: task.contexts.clone(),
            notes: task.notes.clone(),
            steps: task
                .steps
                .iter()
                .map(|step| StepInfo {
                    title: step.title.clone(),
                    completed: step.completed,
                })
                .collect(),
            extra: task.extra.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct OpenToDoMcp {
    root: Arc<PathBuf>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl OpenToDoMcp {
    fn new(root: PathBuf) -> Self {
        Self {
            root: Arc::new(root),
            tool_router: Self::tool_router(),
        }
    }

    fn load_lists(&self) -> std::result::Result<Vec<TaskList>, String> {
        let root = (*self.root).clone();
        Storage::open_read_only(root)
            .and_then(|mut storage| storage.load_lists())
            .map_err(|error| format!("{error:#}"))
    }

    #[tool(
        name = "list_lists",
        description = "List all task lists with open, completed, due, overdue, My Day and important counts. Read-only.",
        annotations(title = "List task lists", read_only_hint = true)
    )]
    async fn list_lists(&self) -> std::result::Result<Json<Vec<ListInfo>>, String> {
        let lists = self.load_lists()?;
        Ok(Json(build_list_infos(&lists, Local::now().date_naive())))
    }

    #[tool(
        name = "list_tasks",
        description = "List tasks in file order, optionally filtered by list, smart view, text query and completion state. Read-only.",
        annotations(title = "List tasks", read_only_hint = true)
    )]
    async fn list_tasks(
        &self,
        Parameters(request): Parameters<ListTasksRequest>,
    ) -> std::result::Result<Json<TaskPage>, String> {
        let lists = self.load_lists()?;
        let today = request
            .today
            .as_deref()
            .map(parse_date)
            .transpose()?
            .unwrap_or_else(|| Local::now().date_naive());
        build_task_page(&lists, &request, today).map(Json)
    }

    #[tool(
        name = "get_task",
        description = "Get a task by list and ID, including notes, steps and extra todo.txt metadata. Read-only.",
        annotations(title = "Get task", read_only_hint = true)
    )]
    async fn get_task(
        &self,
        Parameters(request): Parameters<GetTaskRequest>,
    ) -> std::result::Result<Json<TaskDetail>, String> {
        let lists = self.load_lists()?;
        build_task_detail(&lists, &request).map(Json)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for OpenToDoMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "open-to-do",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Read-only access to the local Open To Do data. Use list_lists to discover lists, list_tasks to query tasks, and get_task for full notes and steps. This server never modifies data.",
            )
    }
}

pub fn run_from_args(args: &[String]) -> Result<()> {
    let root = data_dir_from_args(args)?.unwrap_or_else(|| AppSettings::load().storage_root);
    run(root)
}

fn data_dir_from_args(args: &[String]) -> Result<Option<PathBuf>> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--data-dir=") {
            if value.is_empty() {
                return Err(anyhow!("--data-dir richiede un percorso"));
            }
            return Ok(Some(PathBuf::from(value)));
        }
        if arg == "--data-dir" {
            let value = args.next().context("--data-dir richiede un percorso")?;
            if value.is_empty() {
                return Err(anyhow!("--data-dir richiede un percorso"));
            }
            return Ok(Some(PathBuf::from(value)));
        }
    }
    Ok(None)
}

fn run(root: PathBuf) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("Impossibile avviare il runtime MCP")?;
    runtime.block_on(async move {
        let server = OpenToDoMcp::new(root);
        let service = server
            .serve(stdio_pipes())
            .await
            .context("Impossibile avviare il server MCP")?;
        service
            .waiting()
            .await
            .context("Server MCP terminato con errore")?;
        Ok(())
    })
}

fn build_list_infos(lists: &[TaskList], today: NaiveDate) -> Vec<ListInfo> {
    lists
        .iter()
        .map(|list| {
            let open_tasks = list.tasks.iter().filter(|task| !task.completed);
            ListInfo {
                name: list.name.clone(),
                file_name: list.file_name.clone(),
                total_tasks: list.tasks.len(),
                open_tasks: open_tasks.clone().count(),
                completed_tasks: list.tasks.iter().filter(|task| task.completed).count(),
                due_tasks: open_tasks
                    .clone()
                    .filter(|task| task.due.is_some_and(|due| due <= today))
                    .count(),
                overdue_tasks: open_tasks
                    .clone()
                    .filter(|task| task.due.is_some_and(|due| due < today))
                    .count(),
                my_day_tasks: open_tasks
                    .clone()
                    .filter(|task| task.my_day == Some(today))
                    .count(),
                important_tasks: open_tasks.filter(|task| task.starred).count(),
            }
        })
        .collect()
}

fn build_task_page(
    lists: &[TaskList],
    request: &ListTasksRequest,
    today: NaiveDate,
) -> std::result::Result<TaskPage, String> {
    let selected_list = request
        .list
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| find_list(lists, name).map(|list| list.file_name.clone()))
        .transpose()?;

    let query = request
        .query
        .as_deref()
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .map(str::to_lowercase);
    let view = request.view.unwrap_or(TaskView::All).filter();

    let mut matched = Vec::new();
    for list in lists {
        if selected_list
            .as_ref()
            .is_some_and(|file_name| file_name != &list.file_name)
        {
            continue;
        }
        for task in &list.tasks {
            if !request.include_completed && task.completed {
                continue;
            }
            if !view.matches(task, list, today) {
                continue;
            }
            if let Some(query) = &query {
                let title = task.title.to_lowercase();
                let notes = task.notes.to_lowercase();
                if !title.contains(query) && !notes.contains(query) {
                    continue;
                }
            }
            matched.push((list, task));
        }
    }

    let total = matched.len();
    let limit = request.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let tasks: Vec<_> = matched
        .into_iter()
        .take(limit)
        .map(|(list, task)| TaskSummary::from_task(list, task))
        .collect();

    Ok(TaskPage {
        total,
        returned: tasks.len(),
        truncated: total > tasks.len(),
        tasks,
    })
}

fn build_task_detail(
    lists: &[TaskList],
    request: &GetTaskRequest,
) -> std::result::Result<TaskDetail, String> {
    let list = find_list(lists, &request.list)?;
    let task = list
        .task(&request.id)
        .ok_or_else(|| format!("Attività non trovata: {}", request.id))?;
    Ok(TaskDetail::from_task(list, task))
}

fn find_list<'a>(lists: &'a [TaskList], name: &str) -> std::result::Result<&'a TaskList, String> {
    let name = name.trim().to_lowercase();
    lists
        .iter()
        .find(|list| list.name.to_lowercase() == name || list.file_name.to_lowercase() == name)
        .ok_or_else(|| format!("Lista non trovata: {name}"))
}

fn parse_date(value: &str) -> std::result::Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .map_err(|_| format!("Data non valida: {value}. Usa il formato YYYY-MM-DD"))
}

fn format_date(date: Option<NaiveDate>) -> Option<String> {
    date.map(|date| date.format("%Y-%m-%d").to_string())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use rmcp::ServerHandler;

    use super::*;
    use crate::Step;

    fn date(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
    }

    fn task(id: &str, title: &str) -> Task {
        let mut task = Task::new(title);
        task.id = id.to_string();
        task
    }

    fn lists() -> Vec<TaskList> {
        let today = date("2026-12-11");
        let mut work = TaskList::new("Lavoro");
        let mut first = task("a1", "Preparare report");
        first.due = Some(today);
        first.starred = true;
        first.notes = "Includere i dati MCP".into();
        first.steps = vec![
            Step {
                title: "Raccogliere i dati".into(),
                completed: true,
            },
            Step {
                title: "Scrivere".into(),
                completed: false,
            },
        ];
        let mut second = task("a2", "Comprare pane");
        second.completed = true;
        second.my_day = Some(today);
        work.tasks = vec![first, second];

        let mut home = TaskList::new("Casa");
        let mut third = task("b1", "Pagare bolletta");
        third.due = Some(date("2026-12-10"));
        third.my_day = Some(today);
        home.tasks = vec![third];

        vec![work, home]
    }

    #[test]
    fn list_infos_count_open_due_and_views() {
        let infos = build_list_infos(&lists(), date("2026-12-11"));
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].name, "Lavoro");
        assert_eq!(infos[0].open_tasks, 1);
        assert_eq!(infos[0].completed_tasks, 1);
        assert_eq!(infos[0].due_tasks, 1);
        assert_eq!(infos[0].overdue_tasks, 0);
        assert_eq!(infos[0].important_tasks, 1);
        assert_eq!(infos[1].due_tasks, 1);
        assert_eq!(infos[1].overdue_tasks, 1);
    }

    #[test]
    fn list_tasks_filters_by_list_view_and_completion() {
        let request = ListTasksRequest {
            list: Some("Casa".into()),
            view: Some(TaskView::MyDay),
            ..Default::default()
        };
        let page = build_task_page(&lists(), &request, date("2026-12-11")).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.tasks[0].id, "b1");

        let request = ListTasksRequest {
            include_completed: true,
            ..Default::default()
        };
        let page = build_task_page(&lists(), &request, date("2026-12-11")).unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.returned, 3);
    }

    #[test]
    fn list_tasks_searches_title_and_notes_and_limits_output() {
        let request = ListTasksRequest {
            query: Some("mcp".into()),
            ..Default::default()
        };
        let page = build_task_page(&lists(), &request, date("2026-12-11")).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.tasks[0].id, "a1");

        let request = ListTasksRequest {
            limit: Some(1),
            ..Default::default()
        };
        let page = build_task_page(&lists(), &request, date("2026-12-11")).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.returned, 1);
        assert!(page.truncated);
    }

    #[test]
    fn task_detail_includes_notes_and_steps() {
        let detail = build_task_detail(
            &lists(),
            &GetTaskRequest {
                list: "Lavoro.txt".into(),
                id: "a1".into(),
            },
        )
        .unwrap();
        assert_eq!(detail.notes, "Includere i dati MCP");
        assert_eq!(detail.steps.len(), 2);
        assert_eq!(detail.steps.iter().filter(|step| step.completed).count(), 1);
        assert_eq!(detail.priority, None);
    }

    #[test]
    fn data_dir_argument_supports_both_forms_and_rejects_empty_values() {
        let args = vec![
            "--mcp".to_string(),
            "--data-dir".to_string(),
            "/tmp/dati".to_string(),
        ];
        assert_eq!(
            data_dir_from_args(&args).unwrap(),
            Some(PathBuf::from("/tmp/dati"))
        );

        let args = vec!["--data-dir=/tmp/altri".to_string(), "--mcp".to_string()];
        assert_eq!(
            data_dir_from_args(&args).unwrap(),
            Some(PathBuf::from("/tmp/altri"))
        );

        assert!(data_dir_from_args(&["--data-dir=".to_string()]).is_err());
        assert!(data_dir_from_args(&["--data-dir".to_string()]).is_err());
    }

    #[test]
    fn reference_date_requires_iso_format() {
        assert_eq!(parse_date("2026-12-11").unwrap(), date("2026-12-11"));
        assert!(parse_date("11/12/2026").is_err());
    }

    #[test]
    fn unknown_list_and_task_are_reported() {
        let error = build_task_detail(
            &lists(),
            &GetTaskRequest {
                list: "Mancante".into(),
                id: "a1".into(),
            },
        )
        .unwrap_err();
        assert!(error.contains("Lista non trovata"));

        let error = build_task_detail(
            &lists(),
            &GetTaskRequest {
                list: "Lavoro".into(),
                id: "missing".into(),
            },
        )
        .unwrap_err();
        assert!(error.contains("Attività non trovata"));
    }

    #[test]
    fn server_exposes_only_read_only_tools() {
        let server = OpenToDoMcp::new(PathBuf::from("/tmp/open-to-do-mcp-test"));
        let tools = server.tool_router.list_all();
        let mut names: Vec<_> = tools.iter().map(|tool| tool.name.as_ref()).collect();
        names.sort_unstable();
        assert_eq!(names, ["get_task", "list_lists", "list_tasks"]);
        assert!(tools.iter().all(|tool| {
            tool.annotations
                .as_ref()
                .and_then(|annotations| annotations.read_only_hint)
                == Some(true)
        }));
        assert_eq!(server.get_info().server_info.name, "open-to-do");
    }
}
