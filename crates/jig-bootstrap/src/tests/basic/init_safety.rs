use super::*;

mod clippy;
mod generation_budget;
mod preflight;
mod publication;
mod rollback;
mod rust_only;

use publication::*;

fn collision_options(
    path: PathBuf,
    template: &Path,
    force: bool,
    frontend_apps: Vec<FrontendApp>,
) -> InitOpts {
    InitOpts {
        scaffold: ScaffoldOpts {
            preset: Some(ScaffoldPreset::RustReact),
            db: Some(ScaffoldDb::None),
            ..ScaffoldOpts::default()
        },
        force,
        defaults: false,
        answers: AnswerOpts {
            repo_name: Some("demo".into()),
            frontend_apps,
            ..AnswerOpts::default()
        },
        ..options::init_from(path, template)
    }
}
