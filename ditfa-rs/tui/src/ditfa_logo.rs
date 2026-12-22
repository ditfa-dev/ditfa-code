//! The Ditfa wordmark, drawn in the brand blues.
//!
//! The colors come from the Ditfa mark (the striped sphere and the "D"): a
//! light sky blue on the left that deepens toward the right. Terminals without
//! truecolor get the nearest palette color through [`best_color`].

use ratatui::style::Color;
use ratatui::style::Modifier;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::text::Span;

use crate::terminal_palette::best_color;

/// Lightest and deepest blue in the Ditfa mark.
const BRAND_LIGHT: (u8, u8, u8) = (0x68, 0xa7, 0xd1);
const BRAND_DEEP: (u8, u8, u8) = (0x35, 0x70, 0xa8);
/// Mid-tone used for the one-line wordmark and accents.
pub(crate) const BRAND_BLUE: (u8, u8, u8) = (0x4f, 0x94, 0xc5);

const WORDMARK: [&str; 6] = [
    "██████╗ ██╗████████╗███████╗ █████╗ ",
    "██╔══██╗██║╚══██╔══╝██╔════╝██╔══██╗",
    "██║  ██║██║   ██║   █████╗  ███████║",
    "██║  ██║██║   ██║   ██╔══╝  ██╔══██║",
    "██████╔╝██║   ██║   ██║     ██║  ██║",
    "╚═════╝ ╚═╝   ╚═╝   ╚═╝     ╚═╝  ╚═╝",
];

/// Columns the block wordmark needs, including its left indent.
pub(crate) const WORDMARK_WIDTH: u16 = 38;

pub(crate) fn brand_color() -> Color {
    best_color(BRAND_BLUE)
}

fn mix(from: (u8, u8, u8), to: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    (
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
    )
}

/// The six-row block wordmark, indented by two columns, with a left-to-right
/// brand gradient on the letters and a darker shade on their outlines.
pub(crate) fn wordmark_lines() -> Vec<Line<'static>> {
    WORDMARK
        .iter()
        .map(|row| {
            let width = row.chars().count().max(2) - 1;
            let mut spans = vec![Span::raw("  ")];
            for (col, ch) in row.chars().enumerate() {
                if ch == ' ' {
                    spans.push(Span::raw(" "));
                    continue;
                }
                let tone = mix(BRAND_LIGHT, BRAND_DEEP, col as f32 / width as f32);
                let style = if ch == '█' {
                    Style::default().fg(best_color(tone))
                } else {
                    Style::default().fg(best_color(mix(tone, (0x1d, 0x3f, 0x66), 0.45)))
                };
                spans.push(Span::styled(ch.to_string(), style));
            }
            Line::from(spans)
        })
        .collect()
}

/// A one-line wordmark for narrow or short terminals.
pub(crate) fn compact_wordmark() -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled("◆ ", Style::default().fg(best_color(BRAND_LIGHT))),
        Span::styled(
            "Ditfa",
            Style::default()
                .fg(brand_color())
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn wordmark_rows_share_one_width() {
        let widths: Vec<usize> = wordmark_lines().iter().map(Line::width).collect();
        assert!(widths.iter().all(|width| *width == widths[0]));
        assert!(widths[0] <= usize::from(WORDMARK_WIDTH));
        assert_eq!(widths.len(), WORDMARK.len());
    }

    #[test]
    fn gradient_runs_from_light_to_deep() {
        assert_eq!(mix(BRAND_LIGHT, BRAND_DEEP, 0.0), BRAND_LIGHT);
        assert_eq!(mix(BRAND_LIGHT, BRAND_DEEP, 1.0), BRAND_DEEP);
    }
}
