use std::fmt::Write;

use crate::scenario_expect::Kind;
use crate::scenario_judge::citations;
use crate::scenario_report::{Row, Status};

const QUOTE_CHARS: usize = 60;

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Repro => "재현",
        Kind::Synthetic => "합성",
        Kind::Operation => "운영",
    }
}

pub(crate) fn render(rows: &[Row]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# 분석기 시나리오 결과\n");
    summary(&mut out, rows);
    listing(&mut out, rows);
    notes(&mut out, rows);
    out
}

fn summary(out: &mut String, rows: &[Row]) {
    let _ = writeln!(
        out,
        "| 출처 | 시나리오 | 전부 일치 | 정답 인용 | 틀린 인용 | 놓침 | 정답 없음 맞춤 | 알려진 한계 |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|");
    for kind in [Kind::Repro, Kind::Synthetic, Kind::Operation] {
        let selected: Vec<&Row> = rows.iter().filter(|r| r.expect.kind == kind).collect();
        if selected.is_empty() {
            continue;
        }
        let pairs: Vec<_> = selected.iter().map(|r| (&r.expect, &r.actual)).collect();
        let counted = citations(&pairs);
        let with_status = |status| selected.iter().filter(|r| r.status() == status).count();
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            kind_label(kind),
            selected.len(),
            with_status(Status::Passed),
            counted.right,
            counted.wrong,
            counted.missed,
            counted.correctly_none,
            with_status(Status::KnownGap)
        );
    }
}

fn listing(out: &mut String, rows: &[Row]) {
    let _ = writeln!(out, "\n## 시나리오별\n");
    let _ = writeln!(
        out,
        "| 시나리오 | 출처 | 문서 | 결과 | 어긋난 항목 | 안내에 실릴 조치 인용 |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for row in rows {
        let _ = writeln!(out, "{}", row_line(row));
    }
}

fn notes(out: &mut String, rows: &[Row]) {
    let lines: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            Some(format!(
                "- {}: {}",
                row.expect.name,
                row.expect.note.as_ref()?
            ))
        })
        .collect();
    if !lines.is_empty() {
        let _ = writeln!(
            out,
            "\n## 기대 메모 (수정 기록 포함)\n\n{}",
            lines.join("\n")
        );
    }
}

fn row_line(row: &Row) -> String {
    let mismatches: Vec<String> = row
        .checks
        .iter()
        .filter(|check| !check.ok)
        .map(|check| {
            format!(
                "{}: 기대 {}, 실제 {}",
                check.item, check.expected, check.actual
            )
        })
        .collect();
    let quote = row.actual.action.as_deref().map_or(String::new(), |text| {
        let flat: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        flat.chars().take(QUOTE_CHARS).collect()
    });
    format!(
        "| {} | {} | {} → {} | {} | {} | {} |",
        row.expect.name,
        kind_label(row.expect.kind),
        row.expect.document,
        row.actual.document,
        row.status().label(),
        mismatches.join("; "),
        quote
    )
}
