use super::CreateSeatbeltCommandArgsParams;
use super::MACOS_PATH_TO_SEATBELT_EXECUTABLE;
use super::create_seatbelt_command_args;
use ditfa_protocol::permissions::FileSystemAccessMode;
use ditfa_protocol::permissions::FileSystemPath;
use ditfa_protocol::permissions::FileSystemSandboxEntry;
use ditfa_protocol::permissions::FileSystemSandboxPolicy;
use ditfa_protocol::permissions::FileSystemSpecialPath;
use ditfa_protocol::permissions::NetworkSandboxPolicy;
use ditfa_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

fn entry(path: &Path, access: FileSystemAccessMode) -> FileSystemSandboxEntry {
    FileSystemSandboxEntry {
        path: FileSystemPath::Path {
            path: AbsolutePathBuf::from_absolute_path(path).expect("absolute path"),
        },
        access,
        missing_path_behavior: None,
    }
}

fn root_entry(access: FileSystemAccessMode) -> FileSystemSandboxEntry {
    FileSystemSandboxEntry {
        path: FileSystemPath::Special {
            value: FileSystemSpecialPath::Root,
        },
        access,
        missing_path_behavior: None,
    }
}

fn seatbelt_args(
    entries: Vec<FileSystemSandboxEntry>,
    cwd: &Path,
    command: Vec<String>,
) -> Vec<String> {
    create_seatbelt_command_args(CreateSeatbeltCommandArgsParams {
        command,
        file_system_sandbox_policy: &FileSystemSandboxPolicy::restricted(entries),
        network_sandbox_policy: NetworkSandboxPolicy::Restricted,
        sandbox_policy_cwd: cwd,
        enforce_managed_network: false,
        managed_network: None,
        environment_id: None,
        network: None,
        extra_allow_unix_sockets: &[],
    })
    .expect("seatbelt args")
}

fn canonical_temp_dir() -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().expect("temp dir");
    let path = temp_dir.path().canonicalize().expect("canonicalize");
    (temp_dir, path)
}

fn definitions<'a>(args: &'a [String], prefix: &str) -> Vec<&'a str> {
    args.iter()
        .filter_map(|arg| arg.strip_prefix(prefix))
        .map(|definition| definition.split_once('=').expect("definition").1)
        .collect()
}

#[test]
fn renaming_directories_above_a_protected_path_is_denied_last() {
    let (_temp_dir, root) = canonical_temp_dir();
    let protected = root.join("config/private/keys");
    fs::create_dir_all(&protected).expect("create protected dir");

    let args = seatbelt_args(
        vec![
            root_entry(FileSystemAccessMode::Read),
            entry(&root, FileSystemAccessMode::Write),
            entry(&protected, FileSystemAccessMode::Read),
        ],
        &root,
        vec!["/usr/bin/true".to_string()],
    );

    assert_eq!(
        definitions(&args, "-DPROTECTED_ANCESTOR_"),
        vec![
            root.join("config").to_string_lossy(),
            root.join("config/private").to_string_lossy(),
        ]
    );
    let expected_tail = r#"(deny file-write-unlink (require-all (vnode-type DIRECTORY) (literal (param "WRITABLE_ROOT_0"))))
(deny file-write-unlink (literal (param "PROTECTED_ANCESTOR_0")))
(deny file-write-unlink (literal (param "PROTECTED_ANCESTOR_1")))
(deny system-fcntl (fcntl-command 80 110))"#;
    assert!(args[1].ends_with(expected_tail), "{}", args[1]);
}

#[test]
fn symlink_to_a_protected_path_is_protected_with_its_target() {
    let (_temp_dir, root) = canonical_temp_dir();
    fs::create_dir_all(root.join("real/keys")).expect("create protected dir");
    symlink(root.join("real"), root.join("link")).expect("create symlink");

    let args = seatbelt_args(
        vec![
            root_entry(FileSystemAccessMode::Read),
            entry(&root, FileSystemAccessMode::Write),
            entry(&root.join("link/keys"), FileSystemAccessMode::Read),
        ],
        &root,
        vec!["/usr/bin/true".to_string()],
    );

    let writable = definitions(&args, "-DWRITABLE_ROOT_");
    for path in ["real/keys", "link/keys"] {
        let path = root.join(path);
        assert!(
            writable.contains(&path.to_string_lossy().as_ref()),
            "{args:#?}"
        );
    }
    assert_eq!(
        definitions(&args, "-DPROTECTED_ANCESTOR_"),
        vec![
            root.join("link").to_string_lossy(),
            root.join("real").to_string_lossy(),
        ]
    );
}

#[test]
fn covering_writable_root_keeps_the_inner_roots_protection() {
    let (_temp_dir, outer) = canonical_temp_dir();
    let inner = outer.join("projects/app");
    let protected = inner.join("locked");
    fs::create_dir_all(&protected).expect("create protected dir");

    let args = seatbelt_args(
        vec![
            root_entry(FileSystemAccessMode::Read),
            entry(&outer, FileSystemAccessMode::Write),
            entry(&inner, FileSystemAccessMode::Write),
            entry(&protected, FileSystemAccessMode::Read),
        ],
        &inner,
        vec!["/usr/bin/true".to_string()],
    );

    let escaped_outer = regex_lite::escape(&outer.to_string_lossy());
    let policy = &args[1];
    assert!(
        policy.contains(&format!(
            r#"(require-not (regex #"^{escaped_outer}/[pP][rR][oO][jJ][eE][cC][tT][sS]/[aA][pP][pP]/\.[gG][iI][tT](/.*)?$"))"#
        )),
        "{policy}"
    );
    assert_eq!(
        definitions(&args, "-DPROTECTED_ANCESTOR_"),
        vec![
            outer.join("projects").to_string_lossy(),
            inner.to_string_lossy(),
        ]
    );
}

#[test]
fn unreadable_glob_denies_every_write_and_renames_of_fixed_parents() {
    let (_temp_dir, root) = canonical_temp_dir();
    let escaped_root = regex_lite::escape(&root.to_string_lossy());

    let args = seatbelt_args(
        vec![
            root_entry(FileSystemAccessMode::Read),
            entry(&root, FileSystemAccessMode::Write),
            FileSystemSandboxEntry {
                path: FileSystemPath::GlobPattern {
                    pattern: format!("{}/secrets/*.pem", root.display()),
                },
                access: FileSystemAccessMode::Deny,
                missing_path_behavior: None,
            },
        ],
        &root,
        vec!["/usr/bin/true".to_string()],
    );

    for rule in [
        format!(r#"(deny file-write* (regex #"^{escaped_root}/secrets/[^/]*\.pem$"))"#),
        format!(
            r#"(deny file-write-unlink (require-all (vnode-type DIRECTORY) (regex #"^{escaped_root}/secrets$")))"#
        ),
    ] {
        assert!(args[1].contains(&rule), "missing {rule} in:\n{}", args[1]);
    }
}

/// Runs the real sandbox. Nested under another Seatbelt profile the command cannot start at all,
/// so then only the "nothing moved" half of the assertion is meaningful.
#[test]
fn sandboxed_command_cannot_move_a_protected_directory_aside() {
    let (_temp_dir, root) = canonical_temp_dir();
    let protected = root.join("config/locked");
    fs::create_dir_all(&protected).expect("create protected dir");
    fs::write(protected.join("rules"), "original").expect("write rules");

    let args = seatbelt_args(
        vec![
            root_entry(FileSystemAccessMode::Read),
            entry(&root, FileSystemAccessMode::Write),
            entry(&protected, FileSystemAccessMode::Read),
        ],
        &root,
        vec![
            "/bin/mv".to_string(),
            root.join("config").to_string_lossy().into_owned(),
            root.join("moved").to_string_lossy().into_owned(),
        ],
    );
    let output = Command::new(MACOS_PATH_TO_SEATBELT_EXECUTABLE)
        .args(&args)
        .output()
        .expect("run sandbox-exec");

    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_to_string(protected.join("rules")).expect("rules stay in place"),
        "original"
    );
}
