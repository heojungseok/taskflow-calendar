mod cases;
mod eval_cases;
mod report;
mod retrieval;
mod retrieval_report;
mod retrieval_score;
mod run;
mod scenarios;
mod score;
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
    if args.first().is_some_and(|mode| mode == "retrieval") {
        let model = args.get(1).map_or(DEFAULT_EMBEDDING_MODEL, String::as_str);
        return retrieval_report(&url, model);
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

fn retrieval_report(url: &str, model: &str) -> ExitCode {
    let mut scenarios = scenarios::all();
    match cases::load(Path::new(cases::CASES_DIR)) {
        Ok(cases) => scenarios.extend(cases),
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    let cases = eval_cases::build(&scenarios);
    let knowledge = match retrieval::repository_knowledge() {
        Ok(knowledge) => knowledge,
        Err(error) => {
            eprintln!("knowledge: {error}");
            return ExitCode::FAILURE;
        }
    };
    let embedder = ollama::Ollama::new(url, model).keep_alive("2m");
    match retrieval::observe(&embedder, &knowledge, &cases) {
        Ok(observed) => {
            print!("{}", retrieval_report::render(model, &cases, &observed));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("embedding: {error}");
            ExitCode::FAILURE
        }
    }
}
