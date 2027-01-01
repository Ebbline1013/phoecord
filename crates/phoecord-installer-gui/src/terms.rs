//! The terms screen: the text of `TERMS.md` (or `TERMS.ru.md` / `TERMS.ja.md`), drawn from its Markdown, with
//! "I accept" and "Quit". Accepting stores the version in the data folder (1.4.7); a newer version
//! of the terms is shown again on the next start.

use crate::theme::{self, color};
use eframe::egui::{self, Color32, FontId, text::LayoutJob};

/// One block of the terms text.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Title(String),
    Heading(String),
    Para(String),
    Bullet(String),
}

/// Split the Markdown of the terms into blocks. Only what the terms use: `#`, `##`, `- ` items,
/// paragraphs (lines joined), `**bold**`, `` `code` `` and `[text](link)`.
pub fn blocks(md: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        if !para.trim().is_empty() {
            out.push(Block::Para(para.trim().to_string()));
        }
        para.clear();
    };
    for line in md.lines() {
        let l = line.trim_end();
        // The window shows the version itself.
        if l.starts_with("Version:") || l.starts_with("Версия:") || l.starts_with("バージョン:")
        {
            continue;
        }
        if l.trim() == "---" || l.trim() == "***" {
            flush(&mut para, &mut out);
        } else if let Some(h) = l.strip_prefix("# ") {
            flush(&mut para, &mut out);
            out.push(Block::Title(h.trim().into()));
        } else if let Some(h) = l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")) {
            flush(&mut para, &mut out);
            out.push(Block::Heading(h.trim().into()));
        } else if let Some(b) = l.strip_prefix("- ") {
            flush(&mut para, &mut out);
            out.push(Block::Bullet(b.trim().into()));
        } else if l.trim().is_empty() {
            flush(&mut para, &mut out);
        } else if let Some(Block::Bullet(b)) = out
            .last_mut()
            .filter(|_| para.is_empty() && line.starts_with("  "))
        {
            b.push(' ');
            b.push_str(l.trim());
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(l.trim());
        }
    }
    flush(&mut para, &mut out);
    out
}

/// Inline Markdown as styled runs: `(text, bold, code)`.
pub fn inline(s: &str) -> Vec<(String, bool, bool)> {
    let mut out: Vec<(String, bool, bool)> = Vec::new();
    let mut cur = String::new();
    let (mut bold, mut code) = (false, false);
    let mut chars = s.chars().peekable();
    let push = |cur: &mut String, out: &mut Vec<(String, bool, bool)>, b, c| {
        if !cur.is_empty() {
            out.push((std::mem::take(cur), b, c));
        }
    };
    while let Some(ch) = chars.next() {
        match ch {
            '*' if !code && chars.peek() == Some(&'*') => {
                // An unmatched ** is text, not a style that swallows the
                // rest of the paragraph.
                let rest: String = chars.clone().collect();
                if bold || rest[1..].contains("**") {
                    chars.next();
                    push(&mut cur, &mut out, bold, code);
                    bold = !bold;
                } else {
                    cur.push(ch);
                }
            }
            '`' => {
                let rest: String = chars.clone().collect();
                if code || rest.contains('`') {
                    push(&mut cur, &mut out, bold, code);
                    code = !code;
                } else {
                    cur.push(ch);
                }
            }
            '[' if !code => {
                // [text](link) -> text
                let rest: String = chars.clone().collect();
                if let Some(close) = rest.find("](")
                    && let Some(end) = rest[close..].find(')')
                {
                    let label = &rest[..close];
                    for (t, b, c) in inline(label) {
                        push(&mut cur, &mut out, bold, code);
                        out.push((t, b || bold, c));
                    }
                    for _ in 0..rest[..close + end + 1].chars().count() {
                        chars.next();
                    }
                } else {
                    cur.push(ch);
                }
            }
            _ => cur.push(ch),
        }
    }
    push(&mut cur, &mut out, bold, code);
    out
}

fn job(s: &str, size: f32, base: Color32, width: f32, strong: bool) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.wrap.max_width = width;
    for (t, b, c) in inline(s) {
        let font: FontId = if b || strong {
            theme::semibold(size)
        } else if c {
            theme::medium(size)
        } else {
            theme::regular(size)
        };
        let color = if b || strong { color::TEXT } else { base };
        let mut fmt = egui::TextFormat::simple(font, color);
        fmt.line_height = Some(size * 1.55);
        if c {
            fmt.background = color::RAISED;
        }
        j.append(&t, 0.0, fmt);
    }
    j
}

/// Draw the terms in `ui` (inside a scroll area).
pub fn show(ui: &mut egui::Ui, md: &str, w: f32) {
    for b in blocks(md) {
        match b {
            // The window draws its own title above the text.
            Block::Title(_) => {}
            Block::Heading(h) => {
                ui.add_space(theme::S4);
                ui.add(egui::Label::new(job(&h, theme::T_TITLE, color::TEXT, w, true)).wrap());
                ui.add_space(theme::S1);
            }
            Block::Para(p) => {
                ui.add(egui::Label::new(job(&p, theme::T_BODY, color::MUTED, w, false)).wrap());
                ui.add_space(theme::S2);
            }
            Block::Bullet(p) => {
                // A left margin in the vertical layout, not a horizontal row: a
                // wrapped label inside `horizontal_top` was given a row height
                // shorter than its text on a Japanese system, and the bullet's
                // lines drew over each other. The dot is painted into the margin.
                let frame = egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: 22,
                        ..egui::Margin::ZERO
                    })
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(job(&p, theme::T_BODY, color::MUTED, w - 22.0, false))
                                .wrap(),
                        );
                    });
                ui.painter().circle_filled(
                    egui::pos2(
                        frame.response.rect.left() + 9.0,
                        frame.response.rect.top() + 11.0,
                    ),
                    2.5,
                    color::ROSE,
                );
                ui.add_space(theme::S1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_terms_parse_into_headings_paragraphs_and_bullets() {
        for lang in ["en", "ru", "ja"] {
            let b = blocks(phoecord_installer::terms::text(lang));
            assert!(matches!(b[0], Block::Title(_)));
            assert!(b.iter().filter(|x| matches!(x, Block::Heading(_))).count() >= 5);
            assert!(b.iter().any(|x| matches!(x, Block::Bullet(_))));
            // The version line is the window's to show, not part of the text.
            for x in &b {
                let text = match x {
                    Block::Title(t) | Block::Heading(t) | Block::Para(t) | Block::Bullet(t) => t,
                };
                assert!(
                    !text.starts_with("Version:")
                        && !text.starts_with("Версия:")
                        && !text.starts_with("バージョン:"),
                    "{lang}: {text}"
                );
            }
            // No raw Markdown markers survive inline parsing.
            for x in &b {
                if let Block::Para(p) | Block::Bullet(p) = x {
                    let plain: String = inline(p).into_iter().map(|r| r.0).collect();
                    assert!(!plain.contains("**") && !plain.contains("]("), "{plain}");
                }
            }
        }
    }

    #[test]
    fn terms_rows_do_not_overlap() {
        // Lay the Japanese terms out the way the screen does (640 wide column in a
        // scroll area) and check no text block starts before the previous one ends:
        // bullet rows once drew over each other on a Japanese system.
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::theme::fonts(true));
        let md = phoecord_installer::terms::text("ja");
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 640.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_width(640.0)
                        .max_height(400.0)
                        .show(ui, |ui| {
                            ui.set_width(626.0);
                            show(ui, md, 626.0);
                        });
                });
            });
            shapes = out.shapes;
        }
        let mut rows: Vec<(f32, f32)> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.pos.y, t.pos.y + t.galley.size().y)),
                _ => None,
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(rows.len() > 5, "{rows:?}");
        for pair in rows.windows(2) {
            assert!(
                pair[1].0 >= pair[0].1 - 1.0,
                "text blocks overlap: {pair:?} in {rows:?}"
            );
        }
    }

    #[test]
    fn unmatched_markers_stay_text() {
        let plain: String = inline("a **b and `c").into_iter().map(|r| r.0).collect();
        assert_eq!(plain, "a **b and `c");
        assert_eq!(
            blocks("# T\n\n---\n\n### Sub\n\nbody"),
            vec![
                Block::Title("T".into()),
                Block::Heading("Sub".into()),
                Block::Para("body".into())
            ]
        );
    }

    #[test]
    fn inline_styles() {
        assert_eq!(
            inline("a **b** `c` [d](x) e"),
            vec![
                ("a ".into(), false, false),
                ("b".into(), true, false),
                (" ".into(), false, false),
                ("c".into(), false, true),
                (" ".into(), false, false),
                ("d".into(), false, false),
                (" e".into(), false, false),
            ]
        );
    }
}
