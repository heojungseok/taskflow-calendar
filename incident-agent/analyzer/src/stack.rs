use crate::logline::{Level, LogEntry, replace_quoted};

const SEGMENT_SEPARATOR: &str = " | ";
const APP_PACKAGE_FRAME: &str = "at com.taskflow.";
const MAX_QUALIFIED_NAME: usize = 120;
const MAX_NAME: usize = 60;

pub(crate) struct StackSummary {
    exception: String,
    origin: Option<Origin>,
}

struct Origin {
    class: String,
    method: String,
}

pub(crate) fn summarize(entry: &LogEntry<'_>) -> Option<StackSummary> {
    if entry.level != Level::Error {
        return None;
    }
    let unquoted = replace_quoted(entry.rest, |_, _, _| "\"*\"".to_owned());
    let mut segments = unquoted.split(SEGMENT_SEPARATOR).skip(1);
    let exception = exception_name(segments.next()?)?;
    let origin =
        segments.find_map(|segment| origin_of(segment.trim().strip_prefix(APP_PACKAGE_FRAME)?));
    Some(StackSummary { exception, origin })
}

impl StackSummary {
    pub(crate) fn exception(&self) -> &str {
        &self.exception
    }

    pub(crate) fn origin_class(&self) -> Option<&str> {
        self.origin.as_ref().map(|origin| origin.class.as_str())
    }

    pub(crate) fn label(&self) -> String {
        match &self.origin {
            Some(origin) => format!("{} @ {}.{}", self.exception, origin.class, origin.method),
            None => self.exception.clone(),
        }
    }
}

fn is_name(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= MAX_NAME
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn exception_name(segment: &str) -> Option<String> {
    let qualified = segment.split([':', ' ']).next()?;
    let (_, simple) = qualified.rsplit_once('.')?;
    let looks_like_exception = simple
        .split('$')
        .any(|part| part.ends_with("Exception") || part.ends_with("Error"));
    (qualified.len() <= MAX_QUALIFIED_NAME && is_name(simple) && looks_like_exception)
        .then(|| simple.to_owned())
}

// `planning.task.TaskService.listTasks(TaskService.java:230)` 꼴만 받고 파일 이름이 클래스와 다르면 버린다.
fn origin_of(frame: &str) -> Option<Origin> {
    let (path, location) = frame.split_once('(')?;
    let (class_path, method) = path.rsplit_once('.')?;
    let class = class_path.rsplit('.').next()?.split('$').next()?;
    let line = location
        .strip_prefix(class)?
        .strip_prefix(".java:")?
        .strip_suffix(')')?;
    let valid = !line.is_empty() && line.chars().all(|c| c.is_ascii_digit());
    (valid && is_name(class) && is_name(method)).then(|| Origin {
        class: class.to_owned(),
        method: method.to_owned(),
    })
}
