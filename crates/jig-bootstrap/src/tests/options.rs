//! Non-interactive bootstrap fixtures. Tests override the options they exercise
//! with struct update syntax. These defaults apply only to the test suite.

use std::path::{Path, PathBuf};

use jig_execution::progress::CliProgress;

use crate::sync::{ApplyRenderConflictPolicy, ApplyRenderOptions};
use crate::{AdoptOpts, AnswerOpts, FrontendApp, InitOpts, ScaffoldOpts, UpdateOpts};

pub(super) fn answers_without_sqlx(repo_name: &str) -> AnswerOpts {
    AnswerOpts {
        repo_name: Some(repo_name.into()),
        sqlx_enabled: Some(false),
        ..AnswerOpts::default()
    }
}

pub(super) fn answers_from_file(path: PathBuf) -> AnswerOpts {
    AnswerOpts {
        answers_file: Some(path),
        ..AnswerOpts::default()
    }
}

pub(super) fn vite_spa(name: &str, dir: &str) -> FrontendApp {
    FrontendApp {
        name: name.into(),
        dir: dir.into(),
        coverage_threshold: 80,
        kind: "vite".into(),
        role: "spa".into(),
    }
}

pub(super) fn init(path: PathBuf) -> InitOpts {
    InitOpts {
        path,
        scaffold: ScaffoldOpts::default(),
        template: None,
        template_mode: None,
        vcs_ref: None,
        force: false,
        defaults: true,
        no_input: true,
        no_vault: true,
        answers: AnswerOpts::default(),
    }
}

pub(super) fn init_from(path: PathBuf, template: &Path) -> InitOpts {
    InitOpts {
        template: Some(template.display().to_string()),
        ..init(path)
    }
}

/// Write the full footprint unless the test requests a preview or minimal adoption.
pub(super) fn adopt(path: PathBuf) -> AdoptOpts {
    AdoptOpts {
        components: Default::default(),
        path,
        template: None,
        template_mode: None,
        vcs_ref: None,
        force: false,
        write: true,
        minimal: false,
        defaults: true,
        no_input: true,
        no_vault: true,
        answers: AnswerOpts::default(),
    }
}

pub(super) fn adopt_from(path: PathBuf, template: &Path) -> AdoptOpts {
    AdoptOpts {
        template: Some(template.display().to_string()),
        ..adopt(path)
    }
}

pub(super) fn update(path: PathBuf) -> UpdateOpts {
    UpdateOpts {
        path,
        template: None,
        template_mode: None,
        recopy: false,
        launcher_only: false,
        add_openapi_check: false,
        force: false,
        vcs_ref: None,
        defaults: true,
        no_input: true,
    }
}

pub(super) fn forced_update(path: PathBuf) -> UpdateOpts {
    UpdateOpts {
        force: true,
        ..update(path)
    }
}

pub(super) fn apply_render<'a, 'lock>() -> ApplyRenderOptions<'a, 'lock> {
    ApplyRenderOptions {
        conflict_policy: ApplyRenderConflictPolicy::Accept,
        dry_run: false,
        allow_answers_overwrite: false,
        allow_contract_overwrite: false,
        allow_manifest_overwrite: false,
        backup_root: None,
        progress: CliProgress::new("test"),
        init_transaction: None,
        update_transaction: None,
    }
}
