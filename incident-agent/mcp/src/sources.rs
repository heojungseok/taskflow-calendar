use std::path::PathBuf;

use analyzer::Knowledge;

pub struct Sources {
    pub db_path: PathBuf,
    pub knowledge: Knowledge,
    pub drafts_dir: PathBuf,
    pub journal_path: PathBuf,
}
