use super::*;

pub(super) fn normalize_generated_gate_root(value: &str, label: &str) -> Result<String> {
    let normalized = normalize_portable_repo_path(value, label)?;
    if normalized.chars().any(|character| {
        character.is_control() || matches!(character, '*' | '?' | '[' | ']' | '{' | '}')
    }) {
        bail!(
            "{label} '{value}' cannot be represented safely as a literal generated gate path; control characters and glob metacharacters (*, ?, [, ], {{, }}) are unsupported"
        );
    }
    if normalized.starts_with(char::is_whitespace) {
        bail!("{label} '{value}' cannot start with whitespace");
    }
    if normalized.split('/').any(|component| component == ".agent") {
        bail!("{label} '{value}' must be outside .agent");
    }
    Ok(normalized)
}

pub fn frontend_gate_key(name: &str) -> String {
    name.to_ascii_lowercase().replace('-', "_")
}
