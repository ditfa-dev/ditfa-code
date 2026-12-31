use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::prelude::Widget;
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Clear;
use ratatui::widgets::Paragraph;
use ratatui::widgets::WidgetRef;
use std::cell::Cell;

use crate::ditfa_logo;
use crate::onboarding::onboarding_screen::KeyboardHandler;
use crate::onboarding::onboarding_screen::StepStateProvider;

use super::onboarding_screen::StepState;

/// Below this height the block wordmark would crowd out the sign-in options.
const MIN_WORDMARK_HEIGHT: u16 = 24;

pub(crate) struct WelcomeWidget {
    pub is_logged_in: bool,
    layout_area: Cell<Option<Rect>>,
}

impl KeyboardHandler for WelcomeWidget {
    fn handle_key_event(&mut self, _key_event: crossterm::event::KeyEvent) {}
}

impl WelcomeWidget {
    pub(crate) fn new(is_logged_in: bool) -> Self {
        Self {
            is_logged_in,
            layout_area: Cell::new(None),
        }
    }

    pub(crate) fn update_layout_area(&self, area: Rect) {
        self.layout_area.set(Some(area));
    }

    fn show_wordmark(&self, area: Rect) -> bool {
        let layout_area = self.layout_area.get().unwrap_or(area);
        layout_area.height >= MIN_WORDMARK_HEIGHT && layout_area.width >= ditfa_logo::WORDMARK_WIDTH
    }
}

impl WidgetRef for &WelcomeWidget {
    fn render_ref(&self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        let mut lines: Vec<Line> = Vec::new();
        if self.show_wordmark(area) {
            lines.push("".into());
            lines.extend(ditfa_logo::wordmark_lines());
            lines.push("".into());
        } else {
            lines.push(ditfa_logo::compact_wordmark());
        }
        lines.push(Line::from(vec![
            "  ".into(),
            "Your AI coding agent, in the terminal".dim(),
        ]));

        Paragraph::new(lines).render(area, buf);
    }
}

impl StepStateProvider for WelcomeWidget {
    fn get_step_state(&self) -> StepState {
        match self.is_logged_in {
            true => StepState::Hidden,
            false => StepState::Complete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn rendered_rows(widget: &WelcomeWidget, area: Rect) -> Vec<String> {
        let mut buf = Buffer::empty(area);
        widget.update_layout_area(area);
        (&widget).render(area, &mut buf);
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn tall_terminal_shows_block_wordmark() {
        let widget = WelcomeWidget::new(/*is_logged_in*/ false);
        let area = Rect::new(0, 0, 80, 40);
        let rows = rendered_rows(&widget, area);
        assert!(rows[1].contains("██████╗"));
    }

    #[test]
    fn short_terminal_shows_compact_wordmark() {
        let widget = WelcomeWidget::new(/*is_logged_in*/ false);
        let area = Rect::new(0, 0, 80, MIN_WORDMARK_HEIGHT - 1);
        let rows = rendered_rows(&widget, area);
        assert_eq!(rows[0], "  ◆ Ditfa");
    }
}
