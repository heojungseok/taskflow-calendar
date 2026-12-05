use crate::prometheus::MetricSpec;

pub(crate) const METRICS: [MetricSpec; 10] = [
    MetricSpec {
        name: "backend_up",
        query: r#"min(up{job="taskflow"})"#,
        floor: 1.0,
        rises_only: false,
    },
    MetricSpec {
        name: "outbox_oldest_age_seconds",
        query: "max(outbox_oldest_processable_age_seconds)",
        floor: 60.0,
        rises_only: false,
    },
    MetricSpec {
        name: "pg_connection_ratio",
        query: "sum(pg_stat_activity_count) / max(pg_settings_max_connections)",
        floor: 0.8,
        rises_only: false,
    },
    MetricSpec {
        name: "llm_failures_5m",
        query: r#"sum(increase(taskflow_llm_calls_total{outcome="failure"}[5m]))"#,
        floor: 3.0,
        rises_only: false,
    },
    MetricSpec {
        name: "demo_cleanup_failures_15m",
        query: "sum(increase(demo_cleanup_failures_total[15m]))",
        floor: 1.0,
        rises_only: false,
    },
    MetricSpec {
        name: "http_5xx_per_second",
        query: r#"sum(rate(http_server_requests_seconds_count{status=~"5.."}[5m]))"#,
        floor: 0.05,
        rises_only: true,
    },
    MetricSpec {
        name: "http_p95_seconds",
        query: r#"histogram_quantile(0.95, sum by (le) (rate(http_server_requests_seconds_bucket{uri!~"/api/search/tasks|/api/projects/.+/(weekly-summary|task-recommendations)|UNKNOWN"}[5m])))"#,
        floor: 1.0,
        rises_only: true,
    },
    MetricSpec {
        name: "hikari_pending",
        query: "max(hikaricp_connections_pending)",
        floor: 1.0,
        rises_only: true,
    },
    MetricSpec {
        name: "jvm_heap_ratio",
        query: r#"sum(jvm_memory_used_bytes{area="heap"}) / sum(jvm_memory_max_bytes{area="heap"})"#,
        floor: 0.8,
        rises_only: true,
    },
    MetricSpec {
        name: "backend_memory_bytes",
        query: r#"max(taskflow_container_memory_bytes{service="backend"})"#,
        floor: 1.0e9,
        rises_only: true,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    const LLM_EXCLUDED: &str = r#"uri!~"/api/search/tasks|/api/projects/.+/(weekly-summary|task-recommendations)|UNKNOWN""#;

    #[test]
    fn g3_p95는_grafana_지연_알림과_같은_llm_경로를_뺀다() {
        let p95 = METRICS
            .iter()
            .find(|spec| spec.name == "http_p95_seconds")
            .unwrap();
        let alerts = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/grafana/provisioning/alerting/taskflow.yml"
        ))
        .unwrap();

        assert!(p95.query.contains(LLM_EXCLUDED), "{}", p95.query);
        assert!(alerts.contains(LLM_EXCLUDED));
    }

    #[test]
    fn db_연결_비율_floor는_grafana_db_연결_알림_기준과_같다() {
        let ratio = METRICS
            .iter()
            .find(|spec| spec.name == "pg_connection_ratio")
            .unwrap();
        let alerts = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/grafana/provisioning/alerting/taskflow.yml"
        ))
        .unwrap();
        let after_query = alerts.split(ratio.query).nth(1).unwrap();
        let threshold: f64 = after_query
            .split("params: [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap()
            .parse()
            .unwrap();

        assert_eq!(ratio.floor, threshold);
    }
}
