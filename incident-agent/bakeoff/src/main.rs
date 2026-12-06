mod cases;
mod eval_cases;
mod prefixed_embedder;
mod report;
mod retrieval;
mod retrieval_report;
mod retrieval_score;
mod run;
mod scenario_expect;
mod scenario_judge;
mod scenario_render;
mod scenario_report;
mod scenario_run;
mod scenario_set;
mod scenarios;
mod score;
mod synthetic;
mod variants;

use std::env;
use std::path::Path;
use std::process::ExitCode;

const DEFAULT_URL: &str = "http://127.0.0.1:11434";
const DEFAULT_EMBEDDING_MODEL: &str = "embeddinggemma";
const DEFAULT_MODELS: [&str; 3] = [
    "hf.co/unsloth/Qwen3.5-4B-GGUF:Q4_K_M",
    "hf.co/unsloth/gemma-4-E2B-it-GGUF:Q4_K_M",
    "hf.co/unsloth/Phi-4-mini-instruct-GGUF:Q4_K_M",
];

fn main() -> ExitCode {
    let url = env::var("OLLAMA_URL").unwrap_or_else(|_| DEFAULT_URL.to_owned());
    let think = env::var("BAKEOFF_THINK").is_ok_and(|value| value == "1");
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|mode| mode == "scenarios") {
        return scenario_report_command();
    }
    if args.first().is_some_and(|mode| mode == "retrieval") {
        let model = args.get(1).map_or(DEFAULT_EMBEDDING_MODEL, String::as_str);
        let prefixed = args.get(2).is_some_and(|flag| flag == "prefixed");
        return retrieval_report(&url, model, prefixed);
    }
    let models: Vec<String> = if args.is_empty() {
        DEFAULT_MODELS.iter().map(|m| (*m).to_owned()).collect()
    } else {
        args
    };
    let mut scenarios = scenarios::all();
    match cases::load(Path::new(cases::CASES_DIR)) {
        Ok(cases) => scenarios.extend(cases),
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    let results: Vec<run::ModelRun> = models
        .iter()
        .map(|model| {
            eprintln!("bake-off: {model} (think={think})");
            run::run_model(&url, model, think, &scenarios)
        })
        .collect();
    print!("{}", report::render(&results, &scenarios, think));
    ExitCode::SUCCESS
}

fn retrieval_report(url: &str, model: &str, prefixed: bool) -> ExitCode {
    let mut scenarios = scenarios::all();
    match cases::load(Path::new(cases::CASES_DIR)) {
        Ok(cases) => scenarios.extend(cases),
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    let cases = match eval_cases::build(&scenarios) {
        Ok(cases) => cases,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let knowledge = match retrieval::repository_knowledge() {
        Ok(knowledge) => knowledge,
        Err(error) => {
            eprintln!("knowledge: {error}");
            return ExitCode::FAILURE;
        }
    };
    let embedder = ollama::Ollama::new(url, model).keep_alive("2m");
    let observed = if prefixed {
        retrieval::observe(&prefixed_embedder::Prefixed(embedder), &knowledge, &cases)
    } else {
        retrieval::observe(&embedder, &knowledge, &cases)
    };
    let label = if prefixed {
        format!("{model} + 질의·문서 접두")
    } else {
        model.to_owned()
    };
    match observed {
        Ok(observed) => {
            print!("{}", retrieval_report::render(&label, &cases, &observed));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("embedding: {error}");
            ExitCode::FAILURE
        }
    }
}

fn scenario_report_command() -> ExitCode {
    let result = scenario_set::load_scenarios().and_then(|scenarios| {
        let expectations = scenario_set::load_expectations()?;
        let knowledge = retrieval::repository_knowledge()?;
        scenario_report::evaluate(&scenarios, &expectations, &knowledge)
    });
    match result {
        Ok(rows) => {
            print!("{}", scenario_render::render(&rows));
            if scenario_report::problems(&rows).is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
