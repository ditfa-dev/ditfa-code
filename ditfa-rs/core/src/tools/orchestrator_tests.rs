use super::*;
use crate::session::tests::make_session_and_context;
use crate::tools::sandboxing::Approvable;
use crate::tools::sandboxing::ApprovalAction;
use crate::tools::sandboxing::Sandboxable;
use ditfa_protocol::models::PermissionProfile;
use ditfa_sandboxing::SandboxablePreference;
use ditfa_tools::ToolName;
use futures::future::BoxFuture;
use pretty_assertions::assert_eq;
use std::sync::Arc;

#[derive(Clone, Copy)]
enum RetryScope {
    Command,
    SameEdits,
}

/// Fails its sandboxed attempt with a sandbox denial and succeeds outside the sandbox.
struct DeniedOnceRuntime {
    retry_scope: RetryScope,
    retry_decision: ReviewDecision,
    approvals: Vec<ApprovalAttempt>,
    approval_ids: Vec<Option<String>>,
    sandboxed_attempts: Vec<bool>,
}

impl Approvable<()> for DeniedOnceRuntime {
    type ApprovalKey = String;

    fn approval_keys(&self, _req: &()) -> Vec<Self::ApprovalKey> {
        Vec::new()
    }

    fn exec_approval_requirement(&self, _req: &()) -> Option<ExecApprovalRequirement> {
        Some(ExecApprovalRequirement::NeedsApproval {
            reason: None,
            proposed_execpolicy_amendment: None,
        })
    }

    fn retry_keeps_approved_scope(&self, req: &()) -> bool {
        match self.retry_scope {
            RetryScope::Command => self
                .sandbox_permissions(req)
                .requires_escalated_permissions(),
            RetryScope::SameEdits => true,
        }
    }

    fn start_approval_async<'a>(
        &'a mut self,
        _req: &'a (),
        ctx: ApprovalCtx<'a>,
    ) -> BoxFuture<'a, ReviewDecision> {
        self.approvals.push(ctx.attempt);
        self.approval_ids.push(ctx.command_approval_id());
        let decision = match ctx.attempt {
            ApprovalAttempt::Initial => ReviewDecision::Approved,
            ApprovalAttempt::SandboxedRetry | ApprovalAttempt::UnsandboxedRetry => {
                self.retry_decision.clone()
            }
        };
        Box::pin(async move { decision })
    }

    fn approval_action(
        &self,
        _req: &(),
        _ctx: &ApprovalCtx<'_>,
    ) -> std::io::Result<ApprovalAction> {
        Err(std::io::Error::other("the user reviews this tool"))
    }
}

impl Sandboxable for DeniedOnceRuntime {
    fn sandbox_preference(&self) -> SandboxablePreference {
        SandboxablePreference::Require
    }
}

impl ToolRuntime<(), ()> for DeniedOnceRuntime {
    fn workspace_roots<'a>(&self, _req: &'a ()) -> &'a [PathUri] {
        &[]
    }

    async fn run(
        &mut self,
        _req: &(),
        attempt: &SandboxAttempt<'_>,
        _ctx: &ToolCtx,
    ) -> Result<(), ToolError> {
        self.sandboxed_attempts.push(attempt.sandbox_requested);
        if attempt.sandbox_requested {
            return Err(ToolError::Ditfa(DitfaErr::Sandbox(SandboxErr::Denied {
                output: Box::default(),
                network_policy_decision: None,
            })));
        }
        Ok(())
    }
}

async fn run_denied_once(
    retry_scope: RetryScope,
    retry_decision: ReviewDecision,
) -> (DeniedOnceRuntime, Result<(), ToolError>) {
    let (session, mut turn) = make_session_and_context().await;
    let mut config = (*turn.config).clone();
    config
        .permissions
        .set_permission_profile(PermissionProfile::workspace_write())
        .expect("test setup should allow the workspace profile");
    turn.config = Arc::new(config);
    let tool_ctx = ToolCtx {
        session: Arc::new(session),
        turn: Arc::new(turn),
        call_id: "call-1".to_string(),
        tool_name: ToolName::plain("probe"),
    };
    let mut runtime = DeniedOnceRuntime {
        retry_scope,
        retry_decision,
        approvals: Vec::new(),
        approval_ids: Vec::new(),
        sandboxed_attempts: Vec::new(),
    };
    let result = ToolOrchestrator::new()
        .run(
            &mut runtime,
            &(),
            &tool_ctx,
            &tool_ctx.turn,
            AskForApproval::UnlessTrusted,
        )
        .await
        .map(|run| run.output);
    (runtime, result)
}

#[tokio::test]
async fn approved_sandboxed_command_needs_new_approval_to_leave_the_sandbox() {
    let (runtime, result) = run_denied_once(RetryScope::Command, ReviewDecision::Approved).await;

    assert!(result.is_ok());
    assert_eq!(
        (runtime.approvals, runtime.sandboxed_attempts),
        (
            vec![ApprovalAttempt::Initial, ApprovalAttempt::UnsandboxedRetry],
            vec![true, false]
        )
    );
    let [None, Some(retry_id)] = runtime.approval_ids.as_slice() else {
        panic!("only the retry has its own approval id");
    };
    assert!(retry_id.starts_with("sandbox-retry:"));
}

#[tokio::test]
async fn rejected_retry_never_runs_outside_the_sandbox() {
    let (runtime, result) =
        run_denied_once(RetryScope::Command, ReviewDecision::denied("no")).await;

    assert!(matches!(result, Err(ToolError::Rejected(reason)) if reason == "no"));
    assert_eq!(runtime.sandboxed_attempts, vec![true]);
}

#[tokio::test]
async fn approved_patch_retries_the_same_edits_without_asking_again() {
    let (runtime, result) =
        run_denied_once(RetryScope::SameEdits, ReviewDecision::denied("no")).await;

    assert!(result.is_ok());
    assert_eq!(
        (runtime.approvals, runtime.sandboxed_attempts),
        (vec![ApprovalAttempt::Initial], vec![true, false])
    );
}
