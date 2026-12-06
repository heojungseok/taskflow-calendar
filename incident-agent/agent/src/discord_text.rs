use analyzer::{
    Analysis, Blame, Confidence, ErrorGroup, KnowledgeOrigin, KnownMatch, Missing, Nature,
    SkipReason, Suspect, Trail, Window,
};

const MARKDOWN: &str = "\\*_~`|#[]()<>@";
const ACTION_QUOTE_CHARS: usize = 400;

pub(crate) fn safe(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' | '\r' => escaped.push(' '),
            ch if MARKDOWN.contains(ch) => {
                escaped.push('\\');
                escaped.push(ch);
            }
            ch => escaped.push(ch),
        }
    }
    escaped
}

pub(crate) fn known_incident_text(known: &KnownMatch) -> String {
    let origin = match known.origin {
        KnowledgeOrigin::Operation => "운영 확인",
        KnowledgeOrigin::Repro => "재현만 확인, 운영에서는 검증 전",
    };
    format!(
        "알려진 장애: {} ({origin})\n문서의 조치(인용): {}",
        safe(&known.source),
        quoted(&known.action)
    )
}

fn quoted(action: &str) -> String {
    let action = action.trim();
    let kept: String = action.chars().take(ACTION_QUOTE_CHARS).collect();
    let cut = if action.chars().count() > ACTION_QUOTE_CHARS {
        "…"
    } else {
        ""
    };
    format!("{}{cut}", safe(&kept))
}

pub(crate) fn missing_text(missing: &[Missing]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let names: Vec<&str> = missing
        .iter()
        .map(|gap| match gap {
            Missing::Evidence => "증거 전체",
            Missing::Logs => "로그",
            Missing::Baseline => "패턴 기록",
        })
        .collect();
    Some(format!("누락 증거: {}", names.join(", ")))
}

pub(crate) fn suspect_text(suspect: &Suspect) -> String {
    match suspect {
        Suspect::NewError { first, .. } => error_text("새 오류", first),
        Suspect::IncreasedError { group, .. } => error_text("늘어난 오류", group),
        Suspect::NewWarning { group } => error_text("새 경고", group),
        Suspect::IncreasedWarning { group, .. } => error_text("늘어난 경고", group),
        Suspect::FirstChangedMetric { name, .. } => format!("먼저 바뀐 지표: {}", safe(name)),
        Suspect::RelatedCommit { sha } => {
            format!(
                "관련 커밋: {}",
                safe(&sha.chars().take(7).collect::<String>())
            )
        }
    }
}

pub(crate) fn degraded_text() -> &'static str {
    "기능 저하: 복구 조치 없이 안내만 합니다. 반복되는 WARN 문구의 외부 의존부터 확인하세요"
}

pub(crate) fn nature_text(nature: Nature) -> &'static str {
    match nature {
        Nature::Burst => "장애 성격: 폭발형(여러 요청에서 오류가 남)",
        Nature::Periodic => {
            "장애 성격: 주기형(요청 없이 일정 간격으로 반복). 재시작으로 나아질 가능성이 낮아 고칠 거리로 남깁니다"
        }
        Nature::Unknown => "장애 성격: 모름",
    }
}

fn error_text(label: &str, group: &ErrorGroup) -> String {
    let line = format!("{label}: {} ({}건)", safe(&group.logger), group.count);
    if group.trace_ids.is_empty() {
        return line;
    }
    let ids: Vec<String> = group.trace_ids.iter().map(|id| safe(id)).collect();
    format!("{line} · traceId {}", ids.join(", "))
}

fn confidence_name(confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::High => "높음",
        Confidence::Medium => "중간",
    }
}

fn skip_reason(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::ModelTimeout => "모델 응답 시간 초과",
        SkipReason::ModelUnavailable => "모델 사용 불가",
        SkipReason::InvalidAnswer => "모델 답이 형식에 맞지 않음",
        SkipReason::UnsupportedCitation => "모델 답의 근거를 확인하지 못함",
        SkipReason::NoEvidence => "증거 없음",
        SkipReason::KnownIncident => "알려진 장애",
        SkipReason::CallLimit => "분석 호출 한도",
    }
}

pub(crate) fn analysis_text(analysis: &Analysis) -> String {
    match analysis {
        Analysis::Guess(guess) => format!(
            "모델 추정(확인 필요)\n원인: {}\n근거: {}\n신뢰도: {}",
            safe(guess.cause()),
            safe(guess.evidence()),
            confidence_name(guess.confidence())
        ),
        Analysis::Unknown => "모델 추정: 원인을 추정하지 못했다".to_owned(),
        Analysis::Skipped(reason) => format!("모델 분석 건너뜀: {}", skip_reason(*reason)),
    }
}

const KST_OFFSET_SECS: u64 = 9 * 3600;
const DAY_SECS: u64 = 86_400;

fn kst_day(unix: u64) -> u64 {
    (unix + KST_OFFSET_SECS) / DAY_SECS
}

fn kst_clock(unix: u64) -> String {
    let seconds = (unix + KST_OFFSET_SECS) % DAY_SECS;
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

fn month_day(days_since_epoch: u64) -> String {
    let (month, day) = crate::rfc3339::month_day(days_since_epoch);
    format!("{month:02}-{day:02}")
}

fn kst_range(window: &Window) -> String {
    let (from, to) = (window.from_unix, window.to_unix);
    if kst_day(from) == kst_day(to) {
        return format!("{}~{} KST", kst_clock(from), kst_clock(to));
    }
    format!(
        "{} {}~{} {} KST",
        month_day(kst_day(from)),
        kst_clock(from),
        month_day(kst_day(to)),
        kst_clock(to)
    )
}

pub(crate) fn trail_text(trail: &Trail) -> String {
    let sent = if trail.sent_lines == 0 {
        "모델에 보내지 않음".to_owned()
    } else {
        format!(
            "모델에 보낸 증거 {}줄(같은 오류는 한 줄로)",
            trail.sent_lines
        )
    };
    format!(
        "증거: ERROR·WARN 로그 {}줄 · {sent} · {}",
        trail.log_lines,
        kst_range(&trail.window)
    )
}

const BACKEND_ERRORS: &str = r#"{service="backend"} |~ "^(ERROR|WARN) ""#;

pub(crate) fn log_links(base: &str, window: &Window, trace_id: Option<&str>) -> String {
    let mut line = format!(
        "로그 보기: [ERROR·WARN](<{}>)",
        loki_link(base, window, BACKEND_ERRORS)
    );
    if let Some(id) = trace_id {
        let expr = format!(r#"{{service="backend"}} |= "traceId={id}""#);
        let short: String = id.chars().take(8).collect();
        line.push_str(&format!(
            " · [첫 요청 {short}](<{}>)",
            loki_link(base, window, &expr)
        ));
    }
    line
}

fn loki_link(base: &str, window: &Window, expr: &str) -> String {
    let panes = serde_json::json!({
        "a": {
            "datasource": "loki",
            "queries": [{"refId": "A", "expr": expr}],
            "range": {
                "from": (window.from_unix * 1000).to_string(),
                "to": (window.to_unix * 1000).to_string(),
            },
        }
    });
    format!(
        "{}/explore?schemaVersion=1&orgId=1&panes={}",
        base.trim_end_matches('/'),
        query_escape(&panes.to_string())
    )
}

fn query_escape(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

pub(crate) fn blame_text(blame: &Blame, summary: Option<&str>) -> Vec<String> {
    let head = match blame {
        Blame::NotDeploy => return Vec::new(),
        Blame::Certain => "배포 탓: 확실. 재시작 없이 되돌리기를 제안합니다".to_owned(),
        Blame::Pending { .. } => "배포 탓: 관찰이 끝나면 판정합니다".to_owned(),
        Blame::Ambiguous { unmet } => {
            let names: Vec<&str> = unmet.iter().map(|c| c.label()).collect();
            format!("배포 탓: 애매(못 넘은 조건: {})", names.join(", "))
        }
    };
    let mut lines = vec![head];
    lines.extend(summary.map(|text| format!("모델 요약: {}", safe(text))));
    lines
}
