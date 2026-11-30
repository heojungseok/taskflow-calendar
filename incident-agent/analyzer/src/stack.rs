use crate::logline::LogEntry;

const SEGMENT_SEPARATOR: &str = " | ";
const APP_PACKAGE_FRAME: &str = "at com.taskflow.";

pub(crate) struct StackSummary {
    pub(crate) exception: String,
    pub(crate) origin_class: Option<String>,
    pub(crate) origin_method: Option<String>,
}

pub(crate) fn summarize(entry: &LogEntry<'_>) -> Option<StackSummary> {
    let mut segments = entry.rest.split(SEGMENT_SEPARATOR).skip(1);
    let exception = exception_name(segments.next()?)?;
    let origin = segments
        .find_map(|segment| segment.trim().strip_prefix(APP_PACKAGE_FRAME))
        .and_then(origin_of);
    let (origin_class, origin_method) = origin.unzip();
    Some(StackSummary {
        exception,
        origin_class,
        origin_method,
    })
}

impl StackSummary {
    pub(crate) fn label(&self) -> String {
        match (&self.origin_class, &self.origin_method) {
            (Some(class), Some(method)) => format!("{} @ {class}.{method}", self.exception),
            _ => self.exception.clone(),
        }
    }
}

fn exception_name(segment: &str) -> Option<String> {
    let qualified = segment.split([':', ' ']).next()?;
    let simple = qualified.rsplit('.').next()?;
    let is_name = !simple.is_empty()
        && simple
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        && (simple.ends_with("Exception") || simple.ends_with("Error"));
    is_name.then(|| simple.to_owned())
}

fn origin_of(frame: &str) -> Option<(String, String)> {
    let path = frame.split('(').next()?;
    let (class_path, method) = path.rsplit_once('.')?;
    let class = class_path.rsplit('.').next()?.split('$').next()?;
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    };
    (valid(class) && valid(method)).then(|| (class.to_owned(), method.to_owned()))
}
