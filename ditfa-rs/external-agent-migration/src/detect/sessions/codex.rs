use super::common::SessionFileCandidate;
use super::common::detect_recent_sessions;
use crate::model::ExternalAgentSessionImportLimits;
use crate::sessions::ExternalAgentSessionMigration;
use std::fs;
use std::io;
use std::path::Path;

pub fn detect_recent_codex_sessions(
    external_agent_home: &Path,
    ditfa_home: &Path,
) -> io::Result<Vec<ExternalAgentSessionMigration>> {
    detect_recent_codex_sessions_with_limits(
        external_agent_home,
        ditfa_home,
        ExternalAgentSessionImportLimits::default(),
    )
}

pub(crate) fn detect_recent_codex_sessions_with_limits(
    external_agent_home: &Path,
    ditfa_home: &Path,
    limits: ExternalAgentSessionImportLimits,
) -> io::Result<Vec<ExternalAgentSessionMigration>> {
    let sessions_root = external_agent_home.join("sessions");
    if !sessions_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut candidates = Vec::new();
    collect_session_files(&sessions_root, &mut candidates);
    detect_recent_sessions(
        ditfa_home, candidates, /*require_existing_cwd*/ true, limits,
    )
}

fn collect_session_files(directory: &Path, candidates: &mut Vec<SessionFileCandidate>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_session_files(&path, candidates);
        } else if file_type.is_file() && is_codex_session_file(&path) {
            candidates.push(SessionFileCandidate {
                path,
                fallback_cwd: None,
            });
        }
    }
}

pub(crate) fn is_codex_session_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
}

#[cfg(test)]
#[path = "codex_tests.rs"]
mod tests;
