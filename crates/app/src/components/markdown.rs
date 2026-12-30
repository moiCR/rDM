use std::ops::Range;

use gpui::{
    App, Div, FontStyle, FontWeight, HighlightStyle, Hsla, ParentElement, StrikethroughStyle,
    Styled, StyledText, UnderlineStyle, div, px,
};

use crate::theme::ActiveTheme;

#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkdownBlock {
    Heading {
        level: u8,
        text: String,
    },
    BulletItem {
        indent: usize,
        text: String,
    },
    OrderedItem {
        indent: usize,
        number: String,
        text: String,
    },
    Quote(String),
    CodeBlock(String),
    Divider,
    Paragraph(String),
}

#[derive(Clone, Copy)]
struct MarkdownPalette {
    text: Hsla,
    muted: Hsla,
    accent: Hsla,
    border: Hsla,
    code_bg: Hsla,
}

impl MarkdownPalette {
    fn from_app(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            text: Hsla::from(theme.text_color()),
            muted: Hsla::from(theme.text_muted()),
            accent: Hsla::from(theme.accent()),
            border: Hsla::from(theme.border()),
            code_bg: Hsla::from(theme.bg_alt()),
        }
    }
}

fn is_divider(trimmed: &str) -> bool {
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 3 {
        return false;
    }
    let first = chars[0];
    matches!(first, '-' | '*' | '_') && chars.iter().all(|&c| c == first)
}

fn parse_heading(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim();
    Some((hashes as u8, text.to_string()))
}

fn parse_bullet(line: &str) -> Option<(usize, String)> {
    let leading_spaces = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("* ")
        .or_else(|| trimmed.strip_prefix("- "))
        .or_else(|| trimmed.strip_prefix("+ "))?;
    Some((leading_spaces / 2, rest.trim().to_string()))
}

fn parse_ordered(line: &str) -> Option<(usize, String, String)> {
    let leading_spaces = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let trimmed = line.trim_start();
    let digits_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    let after_digits = &trimmed[digits_len..];
    let rest = after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))?;
    Some((
        leading_spaces / 2,
        trimmed[..digits_len].to_string(),
        rest.trim().to_string(),
    ))
}

fn parse_blocks(source: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut paragraph_lines: Vec<String> = Vec::new();
    let mut in_code_fence = false;
    let mut code_lines: Vec<String> = Vec::new();

    let flush_paragraph = |lines: &mut Vec<String>, out: &mut Vec<MarkdownBlock>| {
        if !lines.is_empty() {
            out.push(MarkdownBlock::Paragraph(lines.join(" ")));
            lines.clear();
        }
    };

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            if in_code_fence {
                blocks.push(MarkdownBlock::CodeBlock(code_lines.join("\n")));
                code_lines.clear();
                in_code_fence = false;
            } else {
                in_code_fence = true;
            }
            continue;
        }

        if in_code_fence {
            code_lines.push(raw_line.to_string());
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            continue;
        }

        if is_divider(trimmed) {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            blocks.push(MarkdownBlock::Divider);
            continue;
        }

        if let Some((level, text)) = parse_heading(trimmed) {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            blocks.push(MarkdownBlock::Heading { level, text });
            continue;
        }

        if let Some((indent, text)) = parse_bullet(raw_line) {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            blocks.push(MarkdownBlock::BulletItem { indent, text });
            continue;
        }

        if let Some((indent, number, text)) = parse_ordered(raw_line) {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            blocks.push(MarkdownBlock::OrderedItem {
                indent,
                number,
                text,
            });
            continue;
        }

        if let Some(quote) = trimmed.strip_prefix('>') {
            flush_paragraph(&mut paragraph_lines, &mut blocks);
            blocks.push(MarkdownBlock::Quote(quote.trim().to_string()));
            continue;
        }

        paragraph_lines.push(trimmed.to_string());
    }

    if in_code_fence && !code_lines.is_empty() {
        blocks.push(MarkdownBlock::CodeBlock(code_lines.join("\n")));
    }
    flush_paragraph(&mut paragraph_lines, &mut blocks);
    blocks
}

fn find_closing(rest: &str, marker: &str) -> Option<usize> {
    let mut index = 0;
    while index < rest.len() {
        if rest[index..].starts_with('\\') {
            if let Some(ch) = rest[index..].chars().next() {
                index += ch.len_utf8();
            }
            if let Some(next_ch) = rest[index..].chars().next() {
                index += next_ch.len_utf8();
            }
            continue;
        }
        if rest[index..].starts_with(marker) && index > 0 {
            return Some(index);
        }
        if let Some(ch) = rest[index..].chars().next() {
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    None
}

fn parse_link(rest: &str) -> Option<(&str, usize)> {
    let after_open = rest.strip_prefix('[')?;
    let label_end = after_open.find(']')?;
    let label = &after_open[..label_end];
    let after_bracket = &after_open[label_end + 1..];
    let after_paren = after_bracket.strip_prefix('(')?;
    let url_end = after_paren.find(')')?;
    let consumed = 1 + label_end + 1 + 1 + url_end + 1;
    Some((label, consumed))
}

fn parse_inline(
    text: &str,
    palette: MarkdownPalette,
) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut plain = String::with_capacity(text.len());
    let mut highlights = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        if rest.starts_with('\\')
            && let Some(escaped) = rest[1..].chars().next()
        {
            plain.push(escaped);
            rest = &rest[1 + escaped.len_utf8()..];
            continue;
        }

        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            let start = plain.len();
            plain.push_str(&after[..end]);
            let stop = plain.len();
            highlights.push((
                start..stop,
                HighlightStyle {
                    color: Some(palette.text),
                    background_color: Some(palette.code_bg),
                    ..Default::default()
                },
            ));
            rest = &after[end + 1..];
            continue;
        }

        if let Some((label, consumed)) = parse_link(rest)
            && !label.is_empty()
        {
            let start = plain.len();
            plain.push_str(label);
            let stop = plain.len();
            highlights.push((
                start..stop,
                HighlightStyle {
                    color: Some(palette.accent),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(palette.accent.opacity(0.6)),
                        wavy: false,
                    }),
                    ..Default::default()
                },
            ));
            rest = &rest[consumed..];
            continue;
        }

        if let Some(marker) = ["**", "__"].into_iter().find(|m| rest.starts_with(m))
            && let Some(end) = find_closing(&rest[marker.len()..], marker)
        {
            let inner = &rest[marker.len()..marker.len() + end];
            let start = plain.len();
            let (inner_plain, inner_hl) = parse_inline(inner, palette);
            plain.push_str(&inner_plain);
            let stop = plain.len();
            highlights.push((
                start..stop,
                HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    color: Some(palette.text),
                    ..Default::default()
                },
            ));
            for (range, mut style) in inner_hl {
                style.font_weight = style.font_weight.or(Some(FontWeight::SEMIBOLD));
                highlights.push((start + range.start..start + range.end, style));
            }
            rest = &rest[marker.len() + end + marker.len()..];
            continue;
        }

        if let Some(after) = rest.strip_prefix("~~")
            && let Some(end) = find_closing(after, "~~")
        {
            let start = plain.len();
            plain.push_str(&after[..end]);
            let stop = plain.len();
            highlights.push((
                start..stop,
                HighlightStyle {
                    strikethrough: Some(StrikethroughStyle {
                        thickness: px(1.0),
                        color: Some(palette.muted),
                    }),
                    ..Default::default()
                },
            ));
            rest = &after[end + 2..];
            continue;
        }

        if let Some(marker) = ["*", "_"].into_iter().find(|m| rest.starts_with(m))
            && !rest.starts_with("* ")
            && let Some(end) = find_closing(&rest[1..], marker)
        {
            let inner = &rest[1..1 + end];
            let start = plain.len();
            plain.push_str(inner);
            let stop = plain.len();
            highlights.push((
                start..stop,
                HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
            ));
            rest = &rest[1 + end + 1..];
            continue;
        }

        if let Some(ch) = rest.chars().next() {
            plain.push(ch);
            rest = &rest[ch.len_utf8()..];
        } else {
            break;
        }
    }

    let merged = normalize_highlights(highlights, plain.len());
    (plain, merged)
}

fn normalize_highlights(
    mut raw: Vec<(Range<usize>, HighlightStyle)>,
    max_len: usize,
) -> Vec<(Range<usize>, HighlightStyle)> {
    raw.retain(|(range, _)| range.start < range.end && range.end <= max_len);
    raw.sort_by_key(|(range, _)| (range.start, range.end));

    let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::with_capacity(raw.len());
    for (range, style) in raw {
        if let Some((last_range, _)) = out.last()
            && range.start < last_range.end
        {
            continue;
        }
        out.push((range, style));
    }
    out
}

fn styled_inline(text: &str, palette: MarkdownPalette) -> StyledText {
    let (plain, highlights) = parse_inline(text, palette);
    StyledText::new(plain).with_highlights(highlights)
}

pub fn render_markdown(source: &str, cx: &App) -> Div {
    let palette = MarkdownPalette::from_app(cx);
    let blocks = parse_blocks(source);
    let mut column = div().flex().flex_col().gap_2().w_full().min_w_0();

    for block in blocks {
        let el = match block {
            MarkdownBlock::Heading { level, text } => {
                let mut heading = div()
                    .w_full()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text)
                    .child(styled_inline(&text, palette));
                heading = match level {
                    1 => heading.pt_2().text_base(),
                    2 => heading.pt_1p5().text_sm(),
                    _ => heading.pt_1().text_xs(),
                };
                heading
            }
            MarkdownBlock::BulletItem { indent, text } => div()
                .flex()
                .items_start()
                .gap_2()
                .pl(px((indent.min(4) * 14) as f32))
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette.muted)
                        .child("•"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .line_height(px(18.0))
                        .text_color(palette.muted)
                        .child(styled_inline(&text, palette)),
                ),
            MarkdownBlock::OrderedItem {
                indent,
                number,
                text,
            } => div()
                .flex()
                .items_start()
                .gap_2()
                .pl(px((indent.min(4) * 14) as f32))
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(format!("{number}.")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .line_height(px(18.0))
                        .text_color(palette.muted)
                        .child(styled_inline(&text, palette)),
                ),
            MarkdownBlock::Quote(text) => div()
                .w_full()
                .min_w_0()
                .border_l_2()
                .border_color(palette.accent)
                .pl_3()
                .py_0p5()
                .text_xs()
                .text_color(palette.muted)
                .child(styled_inline(&text, palette)),
            MarkdownBlock::CodeBlock(code) => div()
                .w_full()
                .min_w_0()
                .rounded(px(10.0))
                .bg(palette.code_bg)
                .border_1()
                .border_color(palette.border)
                .px_3()
                .py_2()
                .text_xs()
                .text_color(palette.text)
                .child(code),
            MarkdownBlock::Divider => div()
                .w_full()
                .h(px(1.0))
                .my_1()
                .bg(palette.border)
                .opacity(0.6),
            MarkdownBlock::Paragraph(text) => div()
                .w_full()
                .min_w_0()
                .text_xs()
                .line_height(px(18.0))
                .text_color(palette.muted)
                .child(styled_inline(&text, palette)),
        };
        column = column.child(el);
    }

    column
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_palette() -> MarkdownPalette {
        MarkdownPalette {
            text: gpui::white(),
            muted: gpui::white(),
            accent: gpui::white(),
            border: gpui::white(),
            code_bg: gpui::black(),
        }
    }

    #[test]
    fn parses_changelog_blocks() {
        let md = "## v1.5.0\n\n### New Features\n* **Search.** Find files.\n- Second item\n1. First step\n> Note here\n---\n```sh\ncargo test\n```\nLine one\nline two";
        let blocks = parse_blocks(md);
        assert_eq!(
            blocks,
            vec![
                MarkdownBlock::Heading {
                    level: 2,
                    text: "v1.5.0".into(),
                },
                MarkdownBlock::Heading {
                    level: 3,
                    text: "New Features".into(),
                },
                MarkdownBlock::BulletItem {
                    indent: 0,
                    text: "**Search.** Find files.".into(),
                },
                MarkdownBlock::BulletItem {
                    indent: 0,
                    text: "Second item".into(),
                },
                MarkdownBlock::OrderedItem {
                    indent: 0,
                    number: "1".into(),
                    text: "First step".into(),
                },
                MarkdownBlock::Quote("Note here".into()),
                MarkdownBlock::Divider,
                MarkdownBlock::CodeBlock("cargo test".into()),
                MarkdownBlock::Paragraph("Line one line two".into()),
            ]
        );
    }

    #[test]
    fn parses_inline_styles_with_valid_utf8_ranges() {
        let (plain, highlights) = parse_inline(
            "**Búsqueda rápida.** Usa `Ctrl+K`, *fluido*, ~~viejo~~ y [notas](https://example.com) → listo.",
            test_palette(),
        );
        assert_eq!(
            plain,
            "Búsqueda rápida. Usa Ctrl+K, fluido, viejo y notas → listo."
        );
        assert!(highlights.len() >= 5);
        for (range, _) in &highlights {
            assert!(plain.is_char_boundary(range.start));
            assert!(plain.is_char_boundary(range.end));
            assert!(range.start < range.end);
        }
        assert_eq!(&plain[highlights[0].0.clone()], "Búsqueda rápida.");
        assert_eq!(highlights[0].1.font_weight, Some(FontWeight::SEMIBOLD));
        assert_eq!(&plain[highlights[1].0.clone()], "Ctrl+K");
        assert!(highlights[1].1.background_color.is_some());
        assert_eq!(&plain[highlights[2].0.clone()], "fluido");
        assert_eq!(highlights[2].1.font_style, Some(FontStyle::Italic));
        assert_eq!(&plain[highlights[3].0.clone()], "viejo");
        assert!(highlights[3].1.strikethrough.is_some());
        assert_eq!(&plain[highlights[4].0.clone()], "notas");
        assert!(highlights[4].1.underline.is_some());
    }
}
