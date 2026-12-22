use super::*;
use crate::session::tests::make_session_and_context;
use crate::tools::sandboxing::ApprovalAttempt;
use ditfa_exec_server::Environment;
use ditfa_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use std::sync::Arc;

#[tokio::test]
async fn approval_identity_covers_environment_and_unsandboxed_retry() {
    let cwd = AbsolutePathBuf::try_from(std::env::current_dir().expect("read current dir"))
        .expect("current dir is absolute");
    let mut request = ShellRequest {
        command: vec!["echo".to_string(), "hello".to_string()],
        turn_environment: TurnEnvironment::new(
            "remote".to_string(),
            Arc::new(Environment::default_for_tests()),
            PathUri::from_abs_path(&cwd),
            Vec::new(),
            /*shell*/ None,
        ),
        shell_type: None,
        hook_command: "echo hello".to_string(),
        cwd: cwd.clone(),
        timeout_ms: None,
        cancellation_token: CancellationToken::new(),
        env: HashMap::new(),
        explicit_env_overrides: HashMap::new(),
        network: None,
        sandbox_permissions: SandboxPermissions::UseDefault,
        additional_permissions: None,
        #[cfg(unix)]
        additional_permissions_preapproved: false,
        justification: None,
        exec_approval_requirement: ExecApprovalRequirement::Skip {
            bypass_sandbox: false,
            proposed_execpolicy_amendment: None,
        },
    };
    let runtime = ShellRuntime::for_shell_command(ShellRuntimeBackend::ShellCommandClassic);
    let original_key = runtime.approval_keys(&request);
    assert_eq!(
        original_key,
        vec![ApprovalKey {
            environment_id: "remote".to_string(),
            command: request.command.clone(),
            cwd: PathUri::from_abs_path(&cwd),
            sandbox_permissions: request.sandbox_permissions,
            additional_permissions: request.additional_permissions.clone(),
        }]
    );
    request.turn_environment.environment_id = "other".to_string();
    let other_key = runtime.approval_keys(&request);

    assert_ne!(original_key, other_key);

    let (session, turn) = make_session_and_context().await;
    let ctx = ApprovalCtx {
        session: &Arc::new(session),
        turn: &Arc::new(turn),
        call_id: "call-1",
        attempt: ApprovalAttempt::UnsandboxedRetry,
        retry_reason: None,
        network_approval_context: None,
    };
    assert_eq!(
        runtime
            .approval_action(&request, &ctx)
            .expect("approval action"),
        ApprovalAction::Shell {
            id: "call-1".to_string(),
            environment_id: "other".to_string(),
            command: request.command.clone(),
            cwd: PathUri::from_abs_path(&cwd),
            sandbox_permissions: SandboxPermissions::RequireEscalated,
            additional_permissions: None,
            justification: None,
        }
    );
    assert_eq!(
        runtime
            .permission_request_payload(&request, &ctx)
            .expect("hook payload")
            .tool_input,
        serde_json::json!({
            "command": "echo hello",
            "sandbox_permissions": "require_escalated",
        })
    );
}
