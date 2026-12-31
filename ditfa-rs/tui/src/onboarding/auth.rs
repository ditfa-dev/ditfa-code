//! The sign-in step of onboarding: connecting the CLI to a Ditfa account.
//!
//! Two routes, both ending in a `dt-` key saved to `auth.json` through the app
//! server:
//!
//! - **Sign in with Ditfa**: the device flow. The CLI shows a short code, the
//!   browser opens chat.ditfa.com to approve it, and the server mints a key
//!   tied to the user's subscription.
//! - **API key**: a key pasted from chat.ditfa.com/api-keys, checked against
//!   the Ditfa API before it is saved.
//!
//! The enclosing onboarding screen decides when the step is shown and when the
//! flow is complete.

#![allow(clippy::unwrap_used)]

use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;
use ditfa_app_server_client::AppServerRequestHandle;
use ditfa_app_server_protocol::ClientRequest;
use ditfa_app_server_protocol::LoginAccountParams;
use ditfa_app_server_protocol::LoginAccountResponse;
use ditfa_login::DitfaAccount;
use ditfa_login::DitfaDeviceCode;
use ditfa_login::complete_ditfa_device_login;
use ditfa_login::ditfa_plan_label;
use ditfa_login::request_ditfa_device_code;
use ditfa_login::verify_ditfa_api_key;
use ditfa_protocol::config_types::ForcedLoginMethod;
use ratatui::buffer::Buffer;
use ratatui::layout::Constraint;
use ratatui::layout::Layout;
use ratatui::layout::Rect;
use ratatui::prelude::Widget;
use ratatui::style::Style;
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::text::Span;
use ratatui::widgets::Block;
use ratatui::widgets::BorderType;
use ratatui::widgets::Borders;
use ratatui::widgets::Paragraph;
use ratatui::widgets::WidgetRef;
use ratatui::widgets::Wrap;
use std::sync::Arc;
use std::sync::RwLock;
use tokio::task::AbortHandle;
use uuid::Uuid;

use crate::ditfa_logo;
use crate::key_hint::KeyBinding;
use crate::key_hint::KeyBindingListExt;
use crate::onboarding::keys;
use crate::onboarding::onboarding_screen::KeyboardHandler;
use crate::onboarding::onboarding_screen::StepStateProvider;
use crate::tui::FrameRequester;

use super::onboarding_screen::StepState;

/// Marks buffer cells that have cyan+underlined style as an OSC 8 hyperlink.
///
/// Terminal emulators recognise the OSC 8 escape sequence and treat the entire
/// marked region as a single clickable link, regardless of row wrapping.
pub(crate) fn mark_url_hyperlink(buf: &mut Buffer, area: Rect, url: &str) {
    crate::terminal_hyperlinks::mark_url_hyperlink(buf, area, url);
}

/// Marks any underlined buffer cells as an OSC 8 hyperlink.
pub(crate) fn mark_underlined_hyperlink(buf: &mut Buffer, area: Rect, url: &str) {
    crate::terminal_hyperlinks::mark_underlined_hyperlink(buf, area, url);
}

const API_KEYS_URL: &str = "https://chat.ditfa.com/api-keys";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignInOption {
    /// Device sign-in with the user's Ditfa subscription.
    Account,
    /// A pasted API key.
    ApiKey,
}

#[derive(Clone, Debug)]
pub(crate) enum SignInState {
    PickMode,
    DeviceCode(DeviceCodeState),
    ApiKeyEntry(ApiKeyInputState),
    /// Signed in; waiting for Enter so the user sees which account connected.
    Connected(ConnectedAccount),
    Done(ConnectedAccount),
}

#[derive(Clone, Debug)]
pub(crate) struct DeviceCodeState {
    attempt: Uuid,
    /// `None` while the code is being requested.
    code: Option<DitfaDeviceCode>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ApiKeyInputState {
    value: String,
    verifying: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ConnectedAccount {
    email: Option<String>,
    plan: Option<String>,
}

impl ConnectedAccount {
    fn summary(&self) -> Vec<Span<'static>> {
        let mut spans = vec!["Connected to Ditfa".bold()];
        if let Some(email) = &self.email {
            spans.push(" as ".into());
            spans.push(email.clone().bold());
        }
        if let Some(plan) = self.plan.as_deref().filter(|plan| !plan.is_empty()) {
            spans.push(" · ".dim());
            spans.push(format!("{} plan", ditfa_plan_label(plan)).fg(ditfa_logo::brand_color()));
        }
        spans
    }
}

#[derive(Clone)]
pub(crate) struct AuthModeWidget {
    pub request_frame: FrameRequester,
    pub highlighted_mode: SignInOption,
    pub error: Arc<RwLock<Option<String>>>,
    pub sign_in_state: Arc<RwLock<SignInState>>,
    pub app_server_request_handle: AppServerRequestHandle,
    pub forced_login_method: Option<ForcedLoginMethod>,
    /// Background task of the running sign-in, aborted on cancel.
    pub active_task: Arc<RwLock<Option<AbortHandle>>>,
}

impl KeyboardHandler for AuthModeWidget {
    fn handle_key_event(&mut self, key_event: KeyEvent) {
        if self.handle_api_key_entry_key_event(&key_event) {
            return;
        }

        let state = self.sign_in_state.read().unwrap().clone();
        match state {
            SignInState::PickMode => {
                if keys::MOVE_UP.is_pressed(key_event) {
                    self.move_highlight(/*delta*/ -1);
                } else if keys::MOVE_DOWN.is_pressed(key_event) {
                    self.move_highlight(/*delta*/ 1);
                } else if keys::SELECT_FIRST.is_pressed(key_event) {
                    self.select_option_by_index(/*index*/ 0);
                } else if keys::SELECT_SECOND.is_pressed(key_event) {
                    self.select_option_by_index(/*index*/ 1);
                } else if keys::CONFIRM.is_pressed(key_event) {
                    self.start(self.highlighted_mode);
                }
            }
            SignInState::DeviceCode(_) => {
                if keys::CANCEL.is_pressed(key_event) {
                    self.cancel_active_attempt();
                }
            }
            SignInState::Connected(account) => {
                if keys::CONFIRM.is_pressed(key_event) {
                    self.set_state(SignInState::Done(account));
                }
            }
            SignInState::ApiKeyEntry(_) | SignInState::Done(_) => {}
        }
    }

    fn handle_paste(&mut self, pasted: String) {
        let trimmed = pasted.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut guard = self.sign_in_state.write().unwrap();
        if let SignInState::ApiKeyEntry(state) = &mut *guard
            && !state.verifying
        {
            state.value.push_str(trimmed);
            drop(guard);
            self.set_error(/*message*/ None);
            self.request_frame.schedule_frame();
        }
    }
}

impl AuthModeWidget {
    pub(crate) fn new(
        request_frame: FrameRequester,
        app_server_request_handle: AppServerRequestHandle,
        forced_login_method: Option<ForcedLoginMethod>,
    ) -> Self {
        let highlighted_mode = match forced_login_method {
            Some(ForcedLoginMethod::Api) => SignInOption::ApiKey,
            _ => SignInOption::Account,
        };
        Self {
            request_frame,
            highlighted_mode,
            error: Arc::new(RwLock::new(None)),
            sign_in_state: Arc::new(RwLock::new(SignInState::PickMode)),
            app_server_request_handle,
            forced_login_method,
            active_task: Arc::new(RwLock::new(None)),
        }
    }

    fn set_state(&self, state: SignInState) {
        *self.sign_in_state.write().unwrap() = state;
        self.request_frame.schedule_frame();
    }

    fn set_error(&self, message: Option<String>) {
        *self.error.write().unwrap() = message;
    }

    fn error_message(&self) -> Option<String> {
        self.error.read().unwrap().clone()
    }

    /// Stops a running sign-in and returns to the option list.
    pub(crate) fn cancel_active_attempt(&self) {
        if let Some(task) = self.active_task.write().unwrap().take() {
            task.abort();
        }
        let mut state = self.sign_in_state.write().unwrap();
        if matches!(
            &*state,
            SignInState::DeviceCode(_) | SignInState::ApiKeyEntry(_)
        ) {
            *state = SignInState::PickMode;
            drop(state);
            self.set_error(/*message*/ None);
            self.request_frame.schedule_frame();
        }
    }

    /// Returns whether the auth flow is currently in API-key entry mode.
    pub(crate) fn is_api_key_entry_active(&self) -> bool {
        self.sign_in_state
            .read()
            .is_ok_and(|guard| matches!(&*guard, SignInState::ApiKeyEntry(_)))
    }

    /// Returns whether the API-key entry field currently contains any text.
    pub(crate) fn api_key_entry_has_text(&self) -> bool {
        self.sign_in_state.read().is_ok_and(
            |guard| matches!(&*guard, SignInState::ApiKeyEntry(state) if !state.value.is_empty()),
        )
    }

    /// True right after sign-in succeeds, while the confirmation is on screen.
    pub(crate) fn is_showing_connected(&self) -> bool {
        self.sign_in_state
            .read()
            .is_ok_and(|guard| matches!(&*guard, SignInState::Connected(_)))
    }

    fn confirm_binding(&self) -> KeyBinding {
        keys::CONFIRM[0]
    }

    fn cancel_binding(&self) -> KeyBinding {
        keys::CANCEL[0]
    }

    fn options(&self) -> Vec<SignInOption> {
        match self.forced_login_method {
            Some(ForcedLoginMethod::Api) => vec![SignInOption::ApiKey],
            Some(ForcedLoginMethod::Chatgpt) => vec![SignInOption::Account],
            None => vec![SignInOption::Account, SignInOption::ApiKey],
        }
    }

    fn move_highlight(&mut self, delta: isize) {
        let options = self.options();
        let current = options
            .iter()
            .position(|option| *option == self.highlighted_mode)
            .unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(options.len() as isize) as usize;
        self.highlighted_mode = options[next];
        self.request_frame.schedule_frame();
    }

    fn select_option_by_index(&mut self, index: usize) {
        if let Some(option) = self.options().get(index).copied() {
            self.highlighted_mode = option;
            self.start(option);
        }
    }

    fn start(&mut self, option: SignInOption) {
        self.set_error(/*message*/ None);
        match option {
            SignInOption::Account => self.start_device_sign_in(),
            SignInOption::ApiKey => self.set_state(SignInState::ApiKeyEntry(Default::default())),
        }
    }

    fn start_device_sign_in(&mut self) {
        let attempt = Uuid::new_v4();
        self.set_state(SignInState::DeviceCode(DeviceCodeState {
            attempt,
            code: None,
        }));

        let widget = self.clone();
        let task = tokio::spawn(async move {
            let result = async {
                let code = request_ditfa_device_code(env!("CARGO_PKG_VERSION")).await?;
                if !widget.update_device_code(attempt, &code) {
                    return Ok(None);
                }
                maybe_open_auth_url_in_browser(
                    &widget.app_server_request_handle,
                    &code.verification_url,
                );
                complete_ditfa_device_login(&code).await.map(Some)
            }
            .await;
            match result {
                Ok(Some(account)) => widget.save_account(account).await,
                Ok(None) => {}
                Err(err) => widget.fail(err.to_string()),
            }
        });
        *self.active_task.write().unwrap() = Some(task.abort_handle());
    }

    /// Shows the code for this attempt. Returns `false` if the user has since
    /// cancelled or started over.
    fn update_device_code(&self, attempt: Uuid, code: &DitfaDeviceCode) -> bool {
        let mut state = self.sign_in_state.write().unwrap();
        match &mut *state {
            SignInState::DeviceCode(current) if current.attempt == attempt => {
                current.code = Some(code.clone());
                drop(state);
                self.request_frame.schedule_frame();
                true
            }
            _ => false,
        }
    }

    /// Returns to the option list (or the key field) with an error.
    fn fail(&self, message: String) {
        let mut state = self.sign_in_state.write().unwrap();
        match &mut *state {
            SignInState::ApiKeyEntry(entry) => entry.verifying = false,
            _ => *state = SignInState::PickMode,
        }
        drop(state);
        self.set_error(Some(message));
        self.request_frame.schedule_frame();
    }

    /// Stores the key through the app server and shows the connected account.
    async fn save_account(&self, account: DitfaAccount) {
        let response = self
            .app_server_request_handle
            .request_typed::<LoginAccountResponse>(ClientRequest::LoginAccount {
                request_id: ditfa_app_server_protocol::RequestId::String(
                    Uuid::new_v4().to_string(),
                ),
                params: LoginAccountParams::ApiKey {
                    api_key: account.api_key,
                },
            })
            .await;
        match response {
            Ok(LoginAccountResponse::ApiKey {}) => {
                self.active_task.write().unwrap().take();
                self.set_error(/*message*/ None);
                self.set_state(SignInState::Connected(ConnectedAccount {
                    email: account.email,
                    plan: account.plan,
                }));
            }
            Ok(other) => self.fail(format!("Couldn't save the key: {other:?}")),
            Err(err) => self.fail(format!("Couldn't save the key: {err}")),
        }
    }

    fn submit_api_key(&self, api_key: String) {
        let widget = self.clone();
        let task = tokio::spawn(async move {
            match verify_ditfa_api_key(&api_key).await {
                Ok(()) => {
                    widget
                        .save_account(DitfaAccount {
                            api_key,
                            email: None,
                            plan: None,
                        })
                        .await;
                }
                Err(err) => widget.fail(err.to_string()),
            }
        });
        *self.active_task.write().unwrap() = Some(task.abort_handle());
    }

    fn handle_api_key_entry_key_event(&mut self, key_event: &KeyEvent) -> bool {
        let mut submit: Option<String> = None;
        {
            let mut guard = self.sign_in_state.write().unwrap();
            let SignInState::ApiKeyEntry(state) = &mut *guard else {
                return false;
            };
            if keys::CANCEL.is_pressed(*key_event) {
                drop(guard);
                self.cancel_active_attempt();
                return true;
            }
            if state.verifying {
                return true;
            }
            if keys::CONFIRM.is_pressed(*key_event) {
                let trimmed = state.value.trim().to_string();
                if trimmed.is_empty() {
                    drop(guard);
                    self.set_error(Some("Paste your API key first.".to_string()));
                } else {
                    state.verifying = true;
                    drop(guard);
                    self.set_error(/*message*/ None);
                    submit = Some(trimmed);
                }
            } else {
                match key_event.code {
                    KeyCode::Backspace => {
                        state.value.pop();
                    }
                    KeyCode::Char(c)
                        if key_event.kind == KeyEventKind::Press
                            && !key_event.modifiers.intersects(
                                KeyModifiers::SUPER | KeyModifiers::CONTROL | KeyModifiers::ALT,
                            ) =>
                    {
                        state.value.push(c);
                    }
                    _ => return true,
                }
                drop(guard);
                self.set_error(/*message*/ None);
            }
        }
        if let Some(api_key) = submit {
            self.submit_api_key(api_key);
        }
        self.request_frame.schedule_frame();
        true
    }

    fn footer_line(&self, parts: &[(KeyBinding, &'static str)]) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = vec!["  ".into()];
        for (index, (binding, label)) in parts.iter().enumerate() {
            if index > 0 {
                spans.push("   ".into());
            }
            spans.push((*binding).into());
            spans.push(format!(" {label}").dim());
        }
        Line::from(spans)
    }

    fn push_error(&self, lines: &mut Vec<Line<'static>>) {
        if let Some(error) = self.error_message() {
            lines.push("".into());
            lines.push(Line::from(vec!["  ".into(), error.red()]));
        }
    }

    fn render_pick_mode(&self, area: Rect, buf: &mut Buffer) {
        let mut lines: Vec<Line<'static>> = vec![
            Line::from(vec!["  ".into(), "Connect your Ditfa account".bold()]),
            "".into(),
        ];

        for (index, option) in self.options().into_iter().enumerate() {
            let (title, description) = match option {
                SignInOption::Account => {
                    ("Sign in with Ditfa", "Use your Plus, Pro or Premium plan")
                }
                SignInOption::ApiKey => ("Use an API key", "Paste a key from chat.ditfa.com"),
            };
            let selected = option == self.highlighted_mode;
            let marker = if selected { "›" } else { " " };
            let number = format!("{marker} {}. ", index + 1);
            if selected {
                let brand = ditfa_logo::brand_color();
                lines.push(Line::from(vec![number.fg(brand), title.fg(brand).bold()]));
                lines.push(Line::from(format!("     {description}").fg(brand).dim()));
            } else {
                lines.push(Line::from(vec![number.into(), title.into()]));
                lines.push(Line::from(format!("     {description}").dim()));
            }
            lines.push("".into());
        }

        lines.push(self.footer_line(&[(self.confirm_binding(), "to continue")]));
        self.push_error(&mut lines);

        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .render(area, buf);
    }

    fn render_device_code(&self, area: Rect, buf: &mut Buffer, state: &DeviceCodeState) {
        let mut lines: Vec<Line<'static>> = vec![
            Line::from(vec!["  ".into(), "Sign in with Ditfa".bold()]),
            "".into(),
        ];
        let url = match &state.code {
            None => {
                lines.push("  Getting a sign-in code…".dim().into());
                None
            }
            Some(code) => {
                lines.push("  Confirm this code in your browser:".into());
                lines.push("".into());
                lines.push(Line::from(vec![
                    "      ".into(),
                    code.user_code.clone().fg(ditfa_logo::brand_color()).bold(),
                ]));
                lines.push("".into());
                lines.push("  If the page didn't open, visit:".dim().into());
                lines.push(Line::from(vec![
                    "  ".into(),
                    code.verification_url.clone().cyan().underlined(),
                ]));
                lines.push("".into());
                lines.push("  Waiting for approval…".dim().into());
                Some(code.verification_url.clone())
            }
        };
        lines.push("".into());
        lines.push(self.footer_line(&[(self.cancel_binding(), "to go back")]));
        self.push_error(&mut lines);

        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .render(area, buf);
        if let Some(url) = url {
            mark_url_hyperlink(buf, area, &url);
        }
    }

    fn render_api_key_entry(&self, area: Rect, buf: &mut Buffer, state: &ApiKeyInputState) {
        let [intro_area, input_area, footer_area] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(3),
            Constraint::Min(2),
        ])
        .areas(area);

        let intro = vec![
            Line::from(vec!["  ".into(), "Use an API key".bold()]),
            "".into(),
            Line::from(vec![
                "  Create one at ".dim(),
                API_KEYS_URL.cyan().underlined(),
            ]),
        ];
        Paragraph::new(intro)
            .wrap(Wrap { trim: false })
            .render(intro_area, buf);
        mark_url_hyperlink(buf, intro_area, API_KEYS_URL);

        let content: Line = if state.value.is_empty() {
            "dt-…".dim().into()
        } else {
            Line::from(mask_api_key(&state.value))
        };
        let input_area = Rect {
            x: input_area.x + 2,
            width: input_area.width.saturating_sub(4),
            ..input_area
        };
        Paragraph::new(content)
            .block(
                Block::default()
                    .title(" API key ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(ditfa_logo::brand_color())),
            )
            .render(input_area, buf);

        let mut footer = vec![if state.verifying {
            "  Checking the key…".dim().into()
        } else {
            self.footer_line(&[
                (self.confirm_binding(), "to connect"),
                (self.cancel_binding(), "to go back"),
            ])
        }];
        self.push_error(&mut footer);
        Paragraph::new(footer)
            .wrap(Wrap { trim: false })
            .render(footer_area, buf);
    }

    fn render_connected(&self, area: Rect, buf: &mut Buffer, account: &ConnectedAccount) {
        let mut summary = vec!["  ".into(), "✓ ".green().bold()];
        summary.extend(account.summary());
        let lines = vec![
            Line::from(summary),
            "".into(),
            self.footer_line(&[(self.confirm_binding(), "to continue")]),
        ];
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .render(area, buf);
    }

    fn render_done(&self, area: Rect, buf: &mut Buffer, account: &ConnectedAccount) {
        let mut summary = vec!["  ".into(), "✓ ".green().bold()];
        summary.extend(account.summary());
        Paragraph::new(Line::from(summary))
            .wrap(Wrap { trim: false })
            .render(area, buf);
    }
}

/// Shows the start and end of the key so it can be checked without putting
/// the whole secret on screen.
fn mask_api_key(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 10 {
        return value.to_string();
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}{}{tail}", "•".repeat((chars.len() - 10).min(24)))
}

impl StepStateProvider for AuthModeWidget {
    fn get_step_state(&self) -> StepState {
        match &*self.sign_in_state.read().unwrap() {
            SignInState::Done(_) => StepState::Complete,
            SignInState::PickMode
            | SignInState::DeviceCode(_)
            | SignInState::ApiKeyEntry(_)
            | SignInState::Connected(_) => StepState::InProgress,
        }
    }
}

impl WidgetRef for AuthModeWidget {
    fn render_ref(&self, area: Rect, buf: &mut Buffer) {
        let state = self.sign_in_state.read().unwrap().clone();
        match &state {
            SignInState::PickMode => self.render_pick_mode(area, buf),
            SignInState::DeviceCode(state) => self.render_device_code(area, buf, state),
            SignInState::ApiKeyEntry(state) => self.render_api_key_entry(area, buf, state),
            SignInState::Connected(account) => self.render_connected(area, buf, account),
            SignInState::Done(account) => self.render_done(area, buf, account),
        }
    }
}

pub(super) fn maybe_open_auth_url_in_browser(request_handle: &AppServerRequestHandle, url: &str) {
    if !matches!(request_handle, AppServerRequestHandle::InProcess(_)) {
        return;
    }

    if let Err(err) = webbrowser::open(url) {
        tracing::warn!("failed to open browser for login URL: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn api_key_is_masked_on_screen() {
        assert_eq!(
            mask_api_key("dt-0123456789abcdef0123"),
            "dt-012•••••••••••••0123"
        );
        assert_eq!(mask_api_key("dt-123"), "dt-123");
    }

    #[test]
    fn connected_summary_names_the_account_and_plan() {
        let account = ConnectedAccount {
            email: Some("ada@example.com".to_string()),
            plan: Some("pro".to_string()),
        };
        let text: String = account
            .summary()
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(text, "Connected to Ditfa as ada@example.com · Pro plan");
        assert_eq!(
            ConnectedAccount::default()
                .summary()
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>(),
            "Connected to Ditfa"
        );
    }
}
