use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::model::{Recurrence, Step, Task};

pub fn parse_tasks(input: &str) -> Vec<Task> {
    input
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_task)
        .collect()
}

pub fn parse_task(line: &str) -> Task {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut task = Task::new("");
    task.creation_date = None;
    let mut index = 0;

    if tokens.first() == Some(&"x") {
        task.completed = true;
        index += 1;
        if let Some(date) = tokens.get(index).and_then(|token| parse_date(token)) {
            task.completion_date = Some(date);
            index += 1;
        }
    }

    if let Some(priority) = tokens.get(index).and_then(|token| parse_priority(token)) {
        task.priority = Some(priority);
        index += 1;
    }

    if let Some(date) = tokens.get(index).and_then(|token| parse_date(token)) {
        task.creation_date = Some(date);
        index += 1;
    }

    let mut title = Vec::new();
    for token in &tokens[index..] {
        if let Some(value) = token.strip_prefix('+')
            && !value.is_empty()
        {
            task.projects.push(value.to_owned());
            continue;
        }
        if let Some(value) = token.strip_prefix('@')
            && !value.is_empty()
        {
            task.contexts.push(value.to_owned());
            continue;
        }

        if let Some((key, value)) = token.split_once(':') {
            match key {
                "id" if !value.is_empty() => {
                    task.id = value.to_owned();
                    continue;
                }
                "due" => {
                    if let Some(date) = parse_date(value) {
                        task.due = Some(date);
                        continue;
                    }
                }
                "myday" => {
                    if let Some(date) = parse_date(value) {
                        task.my_day = Some(date);
                        continue;
                    }
                }
                "star" if value == "1" => {
                    task.starred = true;
                    continue;
                }
                "rec" => {
                    if let Some(recurrence) = Recurrence::parse(value) {
                        task.recurrence = Some(recurrence);
                        continue;
                    }
                }
                _ => {}
            }
            if !key.is_empty() && !value.is_empty() {
                task.extra.insert(key.to_owned(), value.to_owned());
                continue;
            }
        }
        title.push(*token);
    }
    task.title = title.join(" ");
    task
}

pub fn serialize_tasks(tasks: &[Task]) -> String {
    let mut output = tasks
        .iter()
        .map(serialize_task)
        .collect::<Vec<_>>()
        .join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    output
}

pub fn serialize_task(task: &Task) -> String {
    let mut tokens = Vec::new();
    if task.completed {
        tokens.push("x".to_owned());
        if let Some(date) = task.completion_date {
            tokens.push(format_date(date));
        }
    }
    if let Some(priority) = task.priority {
        tokens.push(format!("({priority})"));
    }
    if let Some(date) = task.creation_date {
        tokens.push(format_date(date));
    }
    if !task.title.trim().is_empty() {
        tokens.push(task.title.trim().to_owned());
    }
    tokens.extend(task.projects.iter().map(|project| format!("+{project}")));
    tokens.extend(task.contexts.iter().map(|context| format!("@{context}")));
    tokens.push(format!("id:{}", task.id));
    if let Some(date) = task.due {
        tokens.push(format!("due:{}", format_date(date)));
    }
    if let Some(date) = task.my_day {
        tokens.push(format!("myday:{}", format_date(date)));
    }
    if task.starred {
        tokens.push("star:1".to_owned());
    }
    if let Some(recurrence) = task.recurrence {
        tokens.push(format!("rec:{}", recurrence.as_tag()));
    }
    tokens.extend(
        task.extra
            .iter()
            .map(|(key, value)| format!("{key}:{value}")),
    );
    tokens.join(" ")
}

pub fn parse_notes(input: &str) -> HashMap<String, (String, Vec<Step>)> {
    let mut sections = HashMap::new();
    let mut current_id: Option<String> = None;
    let mut notes = Vec::new();
    let mut steps = Vec::new();

    fn commit(
        sections: &mut HashMap<String, (String, Vec<Step>)>,
        id: &mut Option<String>,
        notes: &mut Vec<String>,
        steps: &mut Vec<Step>,
    ) {
        if let Some(id) = id.take() {
            let text = notes.join("\n").trim().to_owned();
            sections.insert(id, (text, std::mem::take(steps)));
        }
        notes.clear();
    }

    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(id) = trimmed
            .strip_prefix("<!-- task:")
            .and_then(|value| value.strip_suffix("-->"))
        {
            commit(&mut sections, &mut current_id, &mut notes, &mut steps);
            current_id = Some(id.trim().to_owned());
            continue;
        }
        if current_id.is_none() {
            continue;
        }
        if let Some(title) = trimmed
            .strip_prefix("- [ ] ")
            .map(|title| (title, false))
            .or_else(|| trimmed.strip_prefix("- [x] ").map(|title| (title, true)))
            .or_else(|| trimmed.strip_prefix("- [X] ").map(|title| (title, true)))
        {
            steps.push(Step {
                title: title.0.to_owned(),
                completed: title.1,
            });
        } else {
            notes.push(line.to_owned());
        }
    }
    commit(&mut sections, &mut current_id, &mut notes, &mut steps);
    sections
}

pub fn serialize_notes(tasks: &[Task]) -> String {
    let mut output = String::new();
    for task in tasks {
        if task.notes.trim().is_empty() && task.steps.is_empty() {
            continue;
        }
        output.push_str(&format!("<!-- task:{} -->\n\n", task.id));
        if !task.notes.trim().is_empty() {
            output.push_str(task.notes.trim());
            output.push_str("\n\n");
        }
        for step in &task.steps {
            output.push_str(if step.completed { "- [x] " } else { "- [ ] " });
            output.push_str(step.title.trim());
            output.push('\n');
        }
        output.push('\n');
    }
    output
}

pub fn ensure_ids(tasks: &mut [Task]) {
    for task in tasks {
        if task.id.trim().is_empty() {
            task.id = Uuid::new_v4().simple().to_string();
        }
    }
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn parse_priority(token: &str) -> Option<char> {
    let mut chars = token.chars();
    match (chars.next(), chars.next(), chars.next(), chars.next()) {
        (Some('('), Some(priority), Some(')'), None) if priority.is_ascii_uppercase() => {
            Some(priority)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_serializes_extended_task() {
        let line = "(A) 2026-12-01 Preparare relazione +Lavoro @ufficio id:abc due:2026-12-12 myday:2026-12-10 star:1 rec:2w owner:io";
        let task = parse_task(line);
        assert_eq!(task.title, "Preparare relazione");
        assert_eq!(task.id, "abc");
        assert_eq!(task.priority, Some('A'));
        assert_eq!(task.projects, ["Lavoro"]);
        assert_eq!(task.contexts, ["ufficio"]);
        assert_eq!(task.recurrence, Some(Recurrence::Weekly(2)));
        assert!(task.starred);
        assert_eq!(task.extra.get("owner").map(String::as_str), Some("io"));
        assert_eq!(parse_task(&serialize_task(&task)), task);
    }

    #[test]
    fn parses_completed_task() {
        let task = parse_task("x 2026-12-10 (B) 2026-12-01 Chiamare Mario id:done");
        assert!(task.completed);
        assert_eq!(task.completion_date, parse_date("2026-12-10"));
        assert_eq!(task.creation_date, parse_date("2026-12-01"));
        assert_eq!(task.priority, Some('B'));
        assert_eq!(
            serialize_task(&task),
            "x 2026-12-10 (B) 2026-12-01 Chiamare Mario id:done"
        );
    }

    #[test]
    fn accepts_plain_human_written_task() {
        let task = parse_task("Comprare pane e latte");
        assert_eq!(task.title, "Comprare pane e latte");
        assert!(!task.id.is_empty());
        assert!(!task.completed);
    }

    #[test]
    fn invalid_known_metadata_is_not_lost() {
        let task = parse_task("Data non valida due:domani id:test");
        assert_eq!(task.extra.get("due").map(String::as_str), Some("domani"));
        assert!(task.due.is_none());
        assert!(serialize_task(&task).contains("due:domani"));
    }

    #[test]
    fn notes_round_trip() {
        let mut first = Task::new("Prima");
        first.id = "first".into();
        first.notes = "Nota libera\nsu due righe".into();
        first.steps = vec![Step::new("Uno"), Step::new("Due")];
        first.steps[1].completed = true;
        let second = Task::new("Senza note");
        let serialized = serialize_notes(&[first.clone(), second]);
        let parsed = parse_notes(&serialized);
        let (notes, steps) = parsed.get("first").unwrap();
        assert_eq!(notes, &first.notes);
        assert_eq!(steps, &first.steps);
        assert_eq!(parsed.len(), 1);
    }

    #[test]
    fn recurrence_is_calculated_from_due_date() {
        let mut task = Task::new("Ricorrente");
        task.due = parse_date("2026-12-10");
        task.recurrence = Some(Recurrence::Weekly(1));
        let next = task
            .set_completed(true, parse_date("2026-12-11").unwrap())
            .unwrap();
        assert!(task.completed);
        assert!(!next.completed);
        assert_eq!(next.due, parse_date("2026-12-17"));
        assert_ne!(next.id, task.id);
    }

    #[test]
    fn monthly_recurrence_handles_short_month() {
        let recurrence = Recurrence::Monthly(1);
        assert_eq!(
            recurrence.next(parse_date("2026-01-31").unwrap()),
            parse_date("2026-02-28").unwrap()
        );
    }
}
