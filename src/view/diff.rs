mod overlays;

use std::{borrow::Cow, ops::Range, rc::Rc};

use diff_stack::ThreeWayChange;

use rune::{
    Color, Cursor, El, GrowthSpec, Live, MotionIntent, ScrollSpec, Shadow, Spring, TextStyle,
    Transition, Tx, col, el, icon, memo, region_with, rich, row, text,
};
use rune_kit::{Checkbox, CopyButton, Kit, ScrollBar, ScrollBarStyle, syntax::SyntaxTheme};

use crate::{
    model::{Counts, FileBody, FileDiff, Filter, Line, RowKind},
    palette::Palette,
    selection::{CodeStyle, DiffSelection, SCROLL_KEY, trace_copy},
    state::{HEADER_HEIGHT, State, find::ACTIVE_HIGHLIGHT},
};

use super::theme::{Provenance, accent_surface, dot, tint};

const LINE_HEIGHT: f32 = 20.0;
const NUMBER_WIDTH: f32 = 57.0;
const MARKER_WIDTH: f32 = 35.0;
const CODE_SIZE: f32 = 12.0;
const CODE_PADDING: f32 = 19.0;

pub(super) fn pane(state: &State, kit: &Kit, palette: Palette, pane_width: f32, scale: f32) -> El {
    let bar = ScrollBarStyle::from_kit(kit)
        .gutter()
        .min_thumb(40.0)
        .thumb(kit.c.text_faint)
        .thumb_hover(kit.c.icon_muted);
    let gutter = bar.strip();
    let viewport_width = (pane_width - gutter).max(0.0);
    // Keep the width stable while the virtual window moves through shorter rows.
    #[allow(
        clippy::cast_precision_loss,
        reason = "Convert code columns to layout points"
    )]
    let content_width = code_inset(palette.edge_width)
        + CODE_PADDING
        + state.rows.widest_line as f32 * (0.6 * CODE_SIZE);
    let horizontal = !state.wrap && viewport_width > 0.0 && content_width > viewport_width;
    let show_counts = viewport_width == 0.0 || viewport_width >= 450.0;
    // Keep mounted rows through width-only commits. When horizontal scrolling
    // is active, the sticky boxes need new widths but still use memoized content.
    let list = region_with(
        "diff-rows",
        (
            state.rows_version,
            state.review_version,
            state.filter,
            state.wrap,
            kit.dark,
            palette.memo_key(),
            horizontal.then(|| viewport_width.to_bits()),
            show_counts,
            state.pulse.files().next().is_some(),
            scale.to_bits(),
            (state.find.version, state.find.current),
            state.feedback.revision,
        ),
        || {
            diff_list(
                state,
                kit,
                palette,
                horizontal.then_some(viewport_width),
                show_counts,
                scale,
            )
        },
    );
    let list = if horizontal {
        list.min_w(content_width)
    } else {
        list
    };
    let scroll = col()
        .key(SCROLL_KEY)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset({
            let position = Rc::clone(&state.scroll_position);
            move |at| position.set(at)
        });
    let scroll = if horizontal {
        scroll.scroll_xy()
    } else {
        scroll
    };
    let scroll = if state.find.open {
        scroll.scroll_margin(HEADER_HEIGHT + 12.0)
    } else {
        scroll
    };
    let scroll = state.selection.pane(scroll, code_inset(palette.edge_width));
    let scroll = scroll.child(list);
    // Reserve the tracks inside Rune's wrapper, outside the clipped viewport. On long
    // diffs the thumb can stay near the top even after the sticky header appears.
    let vertical = bar.track_offset(HEADER_HEIGHT, 0.0);
    let scroll = if horizontal {
        scroll
            .scroll_bars_xy_styled(vertical, bar.horizontal())
            .pb(gutter)
    } else {
        scroll.scroll_bar_styled(vertical)
    }
    .pr(gutter);
    let overlays = overlays::build(state, kit, palette, viewport_width, show_counts).pin(
        Some(0.0),
        Some(0.0),
        Some(gutter),
        Some(if horizontal { gutter } else { 0.0 }),
    );
    col()
        .key("diff")
        .grow(1.0)
        .min_h(0.0)
        .child(scroll)
        .child(overlays)
}

fn diff_list(
    state: &State,
    kit: &Kit,
    palette: Palette,
    horizontal: Option<f32>,
    show_counts: bool,
    scale: f32,
) -> El {
    let look = Rc::new(DiffLook::new(kit, palette, horizontal, show_counts, scale));
    col()
        .key("diff-rows")
        .role("list")
        .label("File diffs")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            state.rows.rows.len(),
            LINE_HEIGHT,
            |state: &State, index| {
                state
                    .rows
                    .rows
                    .get(index)
                    .map_or(Cow::Borrowed(""), |row| Cow::Borrowed(row.key.as_str()))
            },
            move |state: &State, index| {
                look.render_row(state, index)
                    .transition(Transition::opacity())
            },
        )
        .virtual_rows_version(state.rows_version)
        .on_visible_rows(State::show_rows)
}

pub(crate) fn code_inset(edge_width: f32) -> f32 {
    edge_width + NUMBER_WIDTH * 2.0 + MARKER_WIDTH
}

struct DiffLook {
    kit: Kit,
    palette: Palette,
    syntax: SyntaxTheme,
    code: TextStyle,
    folding: Color,
    horizontal: Option<f32>,
    show_counts: bool,
    scale: f32,
}

impl DiffLook {
    fn new(
        kit: &Kit,
        palette: Palette,
        horizontal: Option<f32>,
        show_counts: bool,
        scale: f32,
    ) -> Self {
        Self {
            kit: kit.clone(),
            palette,
            syntax: SyntaxTheme::from_kit(kit),
            code: TextStyle {
                size: CODE_SIZE,
                line_height: LINE_HEIGHT,
                ..kit.ty.mono
            },
            horizontal,
            show_counts,
            scale,
            folding: tint(
                kit.c.bg_base,
                kit.c.info.icon,
                if kit.dark { 0.13 } else { 0.08 },
            ),
        }
    }

    fn render_row(&self, state: &State, index: usize) -> El {
        let Some(entry) = state.rows.rows.get(index) else {
            return el();
        };
        let Some(file) = state.review.files.get(entry.file) else {
            return el();
        };
        let collapsed = state.collapsed.contains(&entry.file);
        let filter = state.filter;
        let version = (
            state.review_version,
            filter,
            state.wrap,
            self.kit.dark,
            self.palette.memo_key(),
            collapsed,
        );
        match &entry.kind {
            RowKind::Line(number) => {
                if let FileBody::Text(diff) = file.body(filter)
                    && let Some(line) = diff.lines.get(*number)
                    && let Some(change) = filter.change(line)
                {
                    let pulse = state
                        .pulse
                        .contains(filter, entry.file, line.worktree)
                        .then(|| state.pulse.opacity());
                    let highlights = state.find.results.line((entry.file, *number)).map(|range| {
                        (
                            state.find.version,
                            state.find.current.filter(|i| range.contains(i)),
                        )
                    });
                    memo(
                        &entry.key,
                        (
                            version,
                            self.horizontal.is_some(),
                            pulse.is_some(),
                            self.scale.to_bits(),
                            highlights,
                        ),
                        || self.code_line(state, (entry.file, *number), line, change, pulse),
                    )
                } else {
                    el().h(LINE_HEIGHT)
                }
            }
            kind => {
                // The horizontal viewport changes during a drag. Update the
                // sticky box's width without rebuilding its text and controls.
                let feedback = matches!(kind, RowKind::Header).then_some((
                    state.feedback.revision,
                    state.reviewed.contains(&entry.file),
                ));
                let row = memo(
                    &entry.key,
                    (version, self.show_counts, feedback),
                    || match kind {
                        RowKind::Header => file_header(
                            entry.file,
                            file,
                            state,
                            collapsed,
                            false,
                            self.show_counts,
                            &self.kit,
                        ),
                        RowKind::Hunk { label, .. } => {
                            DiffSelection::background(self.hunk(label, filter))
                        }
                        RowKind::Fold { range, count } => {
                            self.fold(entry.file, range.clone(), *count)
                        }
                        RowKind::Newline(version) => {
                            DiffSelection::background(self.newline(version))
                        }
                        RowKind::Placeholder(message) => {
                            DiffSelection::background(self.placeholder(message))
                        }
                        RowKind::Space => DiffSelection::background(self.space(collapsed)),
                        RowKind::Line(_) => el().h(LINE_HEIGHT),
                    },
                );
                if let Some(width) = self.horizontal {
                    row.w(width).sticky_left(0.0)
                } else {
                    row
                }
            }
        }
    }

    fn code_line(
        &self,
        state: &State,
        id: (usize, usize),
        line: &Line,
        change: ThreeWayChange,
        pulse: Option<&Live<f32>>,
    ) -> El {
        let (filter, wrap) = (state.filter, state.wrap);
        let p = Provenance::new(change, &self.kit, self.palette);
        let (old, new) = filter.columns();
        let head_only = change == ThreeWayChange::CommittedThenRemoved;
        let new_number = if head_only {
            line.head.map_or_else(String::new, |n| format!("H{n}"))
        } else {
            line.number(new).map_or_else(String::new, |n| n.to_string())
        };
        let code = self.code_text(state, id, line, p.strike);
        let wash =
            || pulse.map(|opacity| super::pulse::wash(&self.kit, self.palette, opacity, 0.0));
        let mut gutter = row()
            .key("gutter")
            .items_stretch()
            .fill(p.gutter)
            .children(wash())
            .child(
                el().key("provenance-edge")
                    .w(self.palette.edge_width)
                    .fill(if p.working {
                        self.palette.edge()
                    } else {
                        Color::TRANSPARENT
                    }),
            )
            .child(
                self.number(
                    line.number(old).map_or_else(String::new, |n| n.to_string()),
                    &p,
                    false,
                )
                .key("old-number"),
            )
            .child(self.number(new_number, &p, head_only).key("new-number"));
        let marker = row().key("mark").w(MARKER_WIDTH).instant_changes();
        let marker = if p.marker.is_empty() {
            marker
        } else {
            marker.child(
                row()
                    .h(LINE_HEIGHT)
                    .gap(5.0)
                    .pl(3.0)
                    .items_center()
                    .motion_intent(MotionIntent::STEP | MotionIntent::CUT)
                    .child(if p.working {
                        dot(self.palette.dot(), 5.0)
                    } else {
                        el().size(5.0, 5.0)
                    })
                    .child(text(p.marker).font(self.code).color(p.ink)),
            )
        };
        gutter = DiffSelection::background(gutter.child(marker));
        if self.horizontal.is_some() {
            gutter = gutter.sticky_left(0.0);
        }
        let line_row = self
            .card_row()
            .min_h(LINE_HEIGHT)
            .items_stretch()
            .fill(p.line)
            .child(gutter)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .pl(9.0)
                    .pr(10.0)
                    .children(wash())
                    .child(code),
            );
        if wrap {
            line_row
        } else {
            line_row.h(LINE_HEIGHT)
        }
    }

    fn code_text(
        &self,
        state: &State,
        id: (usize, usize),
        line: &Line,
        strike: Option<Color>,
    ) -> El {
        let mut spans = self.syntax.spans(line.highlights(state.filter), 0);
        spans.extend(line.words(state.filter).map(|(added, range)| {
            let ink = if added {
                self.kit.c.success.icon
            } else {
                self.kit.c.danger.icon
            };
            rune::Span::new(range.start, range.end)
                .bg(ink.alpha(if self.kit.dark { 0.32 } else { 0.24 }), 0.0)
        }));

        let code = if spans.is_empty() {
            text(&line.text)
        } else {
            rich(&line.text, spans.clone())
        };
        let code = code
            .key("code")
            .font(self.code)
            .color(self.kit.c.text_base)
            .w_full();
        let code = if state.wrap {
            code.wrap_anywhere()
        } else {
            code.single_line()
        };
        let code = if let Some(strike) = strike {
            code.strike(0, line.text.len(), Some(strike))
        } else {
            code
        };
        let code = if let Some(indices) = state.find.results.line(id) {
            code.text_highlights(indices.filter_map(|index| {
                let hit = state.find.results.ordered.get(index)?;
                let current = state.find.current == Some(index);
                let highlight = self.kit.find_highlight(hit.bytes.clone(), current);
                Some(if current {
                    highlight.key(ACTIVE_HIGHLIGHT)
                } else {
                    highlight
                })
            }))
        } else {
            code
        };
        let style = CodeStyle {
            font: self.code,
            scale: self.scale,
            wrap: state.wrap,
            highlight: self.kit.selection(),
        };
        state.selection.code(id, code, style, spans)
    }

    fn number(&self, number: String, p: &Provenance, head_only: bool) -> El {
        let c = &self.kit.c;
        // Keep the column mounted as a number becomes a badge or goes blank.
        // Only its contents cut over; the enclosing row still rides the reflow.
        let cell = row()
            .w(NUMBER_WIDTH)
            .pr(8.0)
            .items_start()
            .justify_end()
            .border_sides([0.0, 1.0, 0.0, 0.0], c.border_muted)
            .instant_changes();
        if number.is_empty() {
            cell
        } else if head_only {
            cell.child(
                text(number)
                    .font(TextStyle {
                        size: 11.0,
                        ..self.code
                    })
                    .color(c.info.fg)
                    .px(5.0)
                    .radius(3.0)
                    .fill(accent_surface(&self.kit))
                    .help("Line number at HEAD")
                    .motion_intent(MotionIntent::STEP | MotionIntent::CUT),
            )
        } else {
            cell.child(
                text(number)
                    .font(self.code)
                    .color(p.ink)
                    .motion_intent(MotionIntent::STEP | MotionIntent::CUT),
            )
        }
    }

    fn hunk(&self, label: &str, filter: Filter) -> El {
        let c = &self.kit.c;
        let note = |name| {
            row()
                .w(NUMBER_WIDTH)
                .pr(8.0)
                .items_center()
                .justify_end()
                .instant_changes()
                .child(
                    text(name)
                        .font(self.kit.ty.small_medium)
                        .motion_intent(MotionIntent::STEP | MotionIntent::CUT)
                        .color(c.text_muted),
                )
        };
        let (old, new) = filter.column_labels();
        self.card_row()
            .h(28.0)
            .items_center()
            .fill(self.folding)
            .child(el().w(self.palette.edge_width))
            .child(note(old))
            .child(note(new))
            .child(el().w(MARKER_WIDTH + 9.0))
            .child(
                text(label)
                    .font(self.kit.ty.mono)
                    .color(c.info.fg)
                    .motion_intent(MotionIntent::STEP | MotionIntent::CUT),
            )
    }

    fn fold(&self, file: usize, range: Range<usize>, hidden: usize) -> El {
        let kit = &self.kit;
        let label = if hidden == 1 {
            "Expand 1 line".into()
        } else {
            format!("Expand {hidden} lines")
        };
        self.card_row()
            .role("button")
            .label(&label)
            .focusable(true)
            .h(31.0)
            .pl(code_inset(self.palette.edge_width) + 6.0)
            .items_center()
            .gap(6.0)
            .fill(self.folding)
            .hover(kit.c.hover)
            .press(kit.c.pressed)
            .cursor(Cursor::Pointer)
            .child(icon(kit.glyph.chevron_down, 14.0).color(kit.c.info.fg))
            .child(
                text(label)
                    .font(kit.ty.text_xsmall_medium)
                    .color(kit.c.info.fg),
            )
            .on_press(move |state: &mut State, tx: &mut Tx| state.expand(file, range.clone(), tx))
    }

    fn newline(&self, version: &str) -> El {
        let kit = &self.kit;
        self.card_row()
            .h(29.0)
            .items_center()
            .gap(8.0)
            .pl(code_inset(self.palette.edge_width) + 9.0)
            .fill(kit.c.layer_01)
            .child(text("\\").font(kit.ty.mono).color(kit.c.warning.fg))
            .child(
                text("No newline at end of file")
                    .font(kit.ty.text_xsmall)
                    .color(kit.c.text_base),
            )
            .child(text(version).font(kit.ty.small).color(kit.c.text_muted))
    }

    fn placeholder(&self, message: &str) -> El {
        self.card_row()
            .h(55.0)
            .center()
            .fill(self.kit.c.bg_base)
            .child(
                text(message)
                    .font(self.kit.ty.ui)
                    .color(self.kit.c.text_muted),
            )
    }

    fn space(&self, collapsed: bool) -> El {
        let kit = &self.kit;
        let space = col().w_full().h(19.0);
        if collapsed {
            space
        } else {
            let r = kit.radius.lg;
            space.child(
                el().h(7.0)
                    .w_full()
                    .fill(kit.c.bg_base)
                    .corners([0.0, 0.0, r, r])
                    .border_sides([0.0, 1.0, 1.0, 1.0], kit.c.border_muted),
            )
        }
    }

    fn card_row(&self) -> El {
        row()
            .w_full()
            .border_sides([0.0, 1.0, 0.0, 1.0], self.kit.c.border_muted)
    }
}

fn file_header(
    index: usize,
    file: &FileDiff,
    state: &State,
    collapsed: bool,
    sticky: bool,
    show_counts: bool,
    kit: &Kit,
) -> El {
    let c = &kit.c;
    let filter = state.filter;
    let path = file.path_label(filter);
    let chevron = if collapsed {
        kit.glyph.caret_right
    } else {
        kit.glyph.chevron_down
    };
    let r = kit.radius.lg;
    let corners = if collapsed {
        [r; 4]
    } else if sticky {
        [0.0; 4]
    } else {
        [r, r, 0.0, 0.0]
    };
    let toggle = row()
        .key(if sticky {
            format!("sticky-file-toggle/{index}")
        } else {
            format!("file-toggle/{index}")
        })
        .role("button")
        .label(if collapsed {
            format!("Expand {path}")
        } else {
            format!("Collapse {path}")
        })
        .expanded(!collapsed)
        .focusable(true)
        .shrink()
        .h(28.0)
        .px(5.0)
        .gap(9.0)
        .items_center()
        .radius(kit.radius.sm)
        .hover(c.hover)
        .press(c.pressed)
        .cursor(Cursor::Pointer)
        .child(icon(chevron, 16.0).color(c.text_muted))
        .child(
            text(&path)
                .key("path")
                .motion_intent(MotionIntent::STEP | MotionIntent::CUT)
                .font(TextStyle {
                    size: 13.0,
                    weight: 550.0,
                    ..kit.ty.mono
                })
                .color(c.text_base)
                .shrink()
                .truncate_middle()
                .help_when_truncated(path),
        )
        .on_press(move |state: &mut State, tx: &mut Tx| state.toggle_file(index, tx));
    let header = row()
        .h(HEADER_HEIGHT)
        .pl(8.0)
        .pr(13.0)
        .items_center()
        .fill(c.layer_01)
        .corners(corners)
        .border(1.0, c.border_muted)
        .hover(c.hover)
        .press(c.pressed)
        .cursor(Cursor::Pointer)
        .child(toggle)
        .child(copy_button(
            index,
            sticky,
            file.display_path(filter),
            state,
            kit,
        ))
        .child(el().grow(1.0))
        .children(show_counts.then(|| file_summaries(file, filter, kit)))
        .child(reviewed_checkbox(state, file, index, sticky, kit))
        .on_background_press(move |state: &mut State, tx: &mut Tx| state.toggle_file(index, tx));
    if sticky {
        header.box_shadow(Shadow {
            y: 2.0,
            blur: 8.0,
            color: c.scrim,
            ..Shadow::default()
        })
    } else {
        header
    }
}

fn reviewed_checkbox(state: &State, file: &FileDiff, index: usize, sticky: bool, kit: &Kit) -> El {
    let reviewed = state.reviewed.contains(&index);
    let help = if file.fingerprint.is_none() {
        "Review tracking requires readable file contents"
    } else if reviewed {
        "Mark as unreviewed"
    } else {
        "Mark as reviewed"
    };
    let key = if sticky {
        "sticky-reviewed"
    } else {
        "reviewed"
    };
    Checkbox::new(reviewed)
        .label(format!(
            "Reviewed {}",
            file.display_path(state.filter).display()
        ))
        .hide_label()
        .disabled(file.fingerprint.is_none())
        .on_toggle_tx(move |state: &mut State, tx| state.toggle_reviewed(index, tx))
        .build(kit)
        .key(format!("{key}/{index}"))
        .help(help)
        .ml(12.0)
        .h(28.0)
}

fn copy_button(index: usize, sticky: bool, path: &std::path::Path, state: &State, kit: &Kit) -> El {
    let copy_path = path.to_string_lossy().into_owned();
    let message = format!(
        "Copied {}",
        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
    );
    let copied = state.feedback.is_copied(&copy_path);
    CopyButton::new(&copy_path)
        .label(format!("Copy path for {copy_path}"))
        .copied_label(&message)
        .copied(copied)
        .help("Copy file path")
        .announce(false)
        .on_copy(move |state: &mut State, tx| {
            trace_copy(&copy_path, tx);
            state.feedback.copied(&copy_path, &message, tx);
        })
        .build(kit)
        .scale(if copied { 1.16 } else { 1.0 })
        .scale_motion(Spring::new(0.18, 0.0))
        .key(if sticky {
            format!("sticky-copy-path/{index}")
        } else {
            format!("copy-path/{index}")
        })
}

fn file_summaries(file: &FileDiff, filter: Filter, kit: &Kit) -> El {
    let mut summaries = row()
        .key("counts")
        .items_center()
        .gap(9.0)
        .motion_intent(MotionIntent::STEP | MotionIntent::CUT)
        .instant_changes();
    let mut has_summary = false;
    for layer in [Filter::Committed, Filter::Uncommitted] {
        if (filter == Filter::All || filter == layer)
            && let Some((counts, label)) = file.summary(layer)
        {
            if has_summary {
                summaries = summaries.child(el().size(1.0, 15.0).fill(kit.c.border_muted));
            }
            summaries = summaries.child(layer_summary(layer, counts, label.as_deref(), kit));
            has_summary = true;
        }
    }
    summaries
}

fn layer_summary(layer: Filter, counts: &Counts, label: Option<&str>, kit: &Kit) -> El {
    let c = &kit.c;
    let mut summary = row().items_center().gap(6.0);
    if layer == Filter::Uncommitted {
        summary = summary.child(dot(kit.c.info.icon, 4.0));
    }
    summary = summary.child(
        text(layer.label())
            .font(kit.ty.text_xsmall)
            .color(c.text_muted)
            .single_line(),
    );
    if let Some(label) = label {
        return summary.child(
            text(label)
                .font(kit.ty.text_xsmall_medium)
                .color(c.text_base)
                .single_line(),
        );
    }
    for (value, mark, ink) in [
        (counts.added, "+", c.success.fg),
        (counts.removed, "−", c.danger.fg),
    ] {
        if value > 0 {
            summary = summary.child(text(format!("{mark}{value}")).font(kit.ty.mono).color(ink));
        }
    }
    summary
}
