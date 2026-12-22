//! Stops a sandboxed command from moving a write boundary away from the path the policy names.
//!
//! Seatbelt matches paths, not files. Renaming a writable root, a directory above a protected
//! path, or a symlink that leads to it would leave the old pathname rule pointing at nothing.

use super::SeatbeltAccessRoot;
use super::normalize_path_for_sandbox;
use ditfa_utils_absolute_path::AbsolutePathBuf;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Resolves the roots, and gives a root that covers another one the inner root's exclusions,
/// because Seatbelt allows a write when any single root allows it.
pub(super) fn prepare_write_roots(mut roots: Vec<SeatbeltAccessRoot>) -> Vec<SeatbeltAccessRoot> {
    for access_root in &mut roots {
        let physical = normalize_path_for_sandbox(access_root.root.as_path())
            .unwrap_or_else(|| access_root.root.clone());
        for excluded in &mut access_root.excluded_subpaths {
            if let Ok(suffix) = excluded.as_path().strip_prefix(access_root.root.as_path())
                && !suffix.as_os_str().is_empty()
            {
                *excluded = physical.join(suffix);
            }
        }
        access_root.root = physical;
    }

    let inner_roots = roots.clone();
    for covering in &mut roots {
        for inner in &inner_roots {
            let Ok(relative) = inner.root.strip_prefix(covering.root.as_path()) else {
                continue;
            };
            if relative.as_os_str().is_empty() {
                continue;
            }
            for excluded in &inner.excluded_subpaths {
                if !covering.excluded_subpaths.contains(excluded) {
                    covering.excluded_subpaths.push(excluded.clone());
                }
            }
            covering.protected_metadata_names.extend(
                inner
                    .protected_metadata_names
                    .iter()
                    .map(|name| relative.join(name).to_string_lossy().into_owned()),
            );
        }
    }
    roots
}

/// Builds the denies that must come after every allow rule. `roots` must be the prepared roots,
/// in the order that numbers the `WRITABLE_ROOT_*` parameters.
pub(super) fn build_write_guard_policy(
    roots: &[SeatbeltAccessRoot],
) -> (String, Vec<(String, PathBuf)>) {
    let mut rules = Vec::new();
    let mut protected_ancestors = BTreeSet::new();
    for (index, access_root) in roots.iter().enumerate() {
        // A writable root may be a single file, which stays replaceable.
        rules.push(format!(
            r#"(deny file-write-unlink (require-all (vnode-type DIRECTORY) (literal (param "WRITABLE_ROOT_{index}"))))"#
        ));
        let metadata_paths = access_root
            .protected_metadata_names
            .iter()
            .map(|name| access_root.root.join(name));
        let resolved_paths = access_root
            .excluded_subpaths
            .iter()
            .filter_map(|path| normalize_path_for_sandbox(path.as_path()));
        for path in access_root
            .excluded_subpaths
            .iter()
            .cloned()
            .chain(resolved_paths)
            .chain(metadata_paths)
        {
            protected_ancestors.extend(
                path.ancestors()
                    .skip(1)
                    .take_while(|ancestor| {
                        ancestor != &access_root.root
                            && ancestor.starts_with(access_root.root.as_path())
                    })
                    .map(AbsolutePathBuf::into_path_buf),
            );
        }
    }

    let mut params = Vec::new();
    for (index, ancestor) in protected_ancestors.into_iter().enumerate() {
        // No vnode-type filter: the entry can be a symlink on the way to the protected path.
        let name = format!("PROTECTED_ANCESTOR_{index}");
        rules.push(format!(
            r#"(deny file-write-unlink (literal (param "{name}")))"#
        ));
        params.push((name, ancestor));
    }
    (rules.join("\n"), params)
}
