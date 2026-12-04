use super::model::{AppModel, ExplorerPage};
use super::windows;
use crate::model::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants},
    dialog::{DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};

/// Fixed navigation rail. The detail pane owns the rest of the window, so
/// every header and row calculation below subtracts this width.
const SIDEBAR_WIDTH: f32 = 240.0;

pub struct ExplorerView {
    model: Entity<AppModel>,
    search: Entity<InputState>,
    query: String,
    sort_desc: bool,
    sort_by: SortBy,
    _subs: Vec<Subscription>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortBy {
    Updated,
    Created,
    Title,
}

impl ExplorerView {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.set_client_corner_radii(gpui_kit::Corners::all(px(12.)));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let mut subs = Vec::new();
        subs.push(
            cx.subscribe_in(&search, window, |this, state, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = state.read(cx).value().to_string();
                    cx.notify();
                }
            }),
        );
        subs.push(cx.observe(&model, |_, _, cx| cx.notify()));
        Self {
            model,
            search,
            query: String::new(),
            sort_desc: true,
            sort_by: SortBy::Updated,
            _subs: subs,
        }
    }

    fn edit_note_title(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let title = model
            .read(cx)
            .note(id)
            .map(|n| n.title.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Title"));
        input.update(cx, |state, cx| state.set_value(title, window, cx));
        window.open_dialog(cx, move |dialog, _window, _cx| {
            let m = model.clone();
            let input = input.clone();
            dialog
                .title("Edit title")
                .w(px(360.))
                .close_button(false)
                .child(Input::new(&input))
                .footer(
                    DialogFooter::new()
                        .gap_2()
                        .child(
                            DialogClose::new().child(Button::new("title-cancel").label("Cancel")),
                        )
                        .child(DialogClose::new().child(
                            Button::new("title-save").primary().label("Save").on_click(
                                move |_, window: &mut Window, cx: &mut App| {
                                    let value = input.read(cx).value().trim().to_string();
                                    if !value.is_empty() {
                                        m.update(cx, |m, cx| {
                                            m.mutate_note(id, |n| n.title = value.clone());
                                            cx.notify();
                                        });
                                    }
                                    window.close_dialog(cx);
                                },
                            ),
                        )),
                )
        });
    }

    fn note_info_dialog(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.model.read(cx).note(id).cloned() else {
            return;
        };
        window.open_dialog(cx, move |dialog, _window, _cx| {
            dialog
                .title(note.title.clone())
                .w(px(460.))
                .close_button(false)
                .child(
                    v_flex()
                        .gap_2()
                        .child(info_row("Notebook", &note.notebook))
                        .child(info_row("Created", &fmt_dt(note.created_dt())))
                        .child(info_row("Updated", &fmt_dt(note.updated_dt())))
                        .child(info_row("Deleted", &fmt_dt(note.deleted_dt())))
                        .child(
                            div()
                                .text_sm()
                                .text_color(gpui_kit::rgb(0x808080))
                                .child(truncate(&note.doc.text, 220)),
                        ),
                )
                .footer(DialogFooter::new().child(
                    DialogClose::new().child(Button::new("info-close").label("Close").outline()),
                ))
        });
    }

    fn bulk_action_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let selection = self.model.read(cx).selection.clone();
        let page = self.model.read(cx).explorer_page;
        let trash_page = page == ExplorerPage::Trash;
        let mut bar = h_flex().flex_wrap().gap_2().items_center();
        if trash_page {
            bar = bar
                .child(
                    Button::new("bulk-restore")
                        .small()
                        .label("Restore")
                        .on_click({
                            let model = model.clone();
                            move |_, _, cx: &mut App| {
                                let sel = model.read(cx).selection.clone();
                                model.update(cx, |m, cx| {
                                    for id in sel {
                                        m.restore_note(id);
                                    }
                                    m.selection.clear();
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(
                    Button::new("bulk-delete")
                        .small()
                        .danger()
                        .label("Delete forever")
                        .on_click({
                            let model = model.clone();
                            move |_, _, cx: &mut App| {
                                let sel = model.read(cx).selection.clone();
                                model.update(cx, |m, cx| {
                                    for id in sel {
                                        m.delete_forever(id);
                                    }
                                    m.selection.clear();
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(
                    Button::new("bulk-empty")
                        .small()
                        .label("Empty Trash...")
                        .on_click({
                            let model = model.clone();
                            move |_, _, cx: &mut App| {
                                model.update(cx, |m, cx| {
                                    m.empty_trash();
                                    m.selection.clear();
                                    cx.notify();
                                });
                            }
                        }),
                );
        } else {
            bar = bar
                .child(
                    Button::new("bulk-move")
                        .small()
                        .label("Move To...")
                        .on_click({
                            let model = model.clone();
                            move |_, window: &mut Window, cx: &mut App| {
                                let names = model.read(cx).notebooks_with_default();
                                let model = model.clone();
                                window.open_dialog(cx, move |dialog, _window, _cx| {
                                    let mut col = v_flex().gap_1();
                                    for (i, name) in names.iter().enumerate() {
                                        let model = model.clone();
                                        let name = name.clone();
                                        col = col.child(
                                            Button::new(("move-to", i))
                                                .label(name.clone())
                                                .on_click(
                                                    move |_, window: &mut Window, cx: &mut App| {
                                                        let name = name.clone();
                                                        model.update(cx, |m, cx| {
                                                            let sel = m.selection.clone();
                                                            for id in sel {
                                                                m.move_note(id, &name);
                                                            }
                                                            m.selection.clear();
                                                            cx.notify();
                                                        });
                                                        window.close_dialog(cx);
                                                    },
                                                ),
                                        );
                                    }
                                    dialog.title("Move To").w(px(320.)).child(col)
                                });
                            }
                        }),
                )
                .child(
                    Button::new("bulk-merge")
                        .small()
                        .label("Merge Notes")
                        .on_click({
                            let model = model.clone();
                            move |_, _, cx: &mut App| {
                                let sel = model.read(cx).selection.clone();
                                if let Some(id) = model.update(cx, |m, _| m.merge_notes(&sel)) {
                                    windows::open_note_window(cx, model.clone(), id);
                                }
                            }
                        }),
                )
                .child(
                    Button::new("bulk-trash")
                        .small()
                        .label("Move to Trash")
                        .on_click({
                            let model = model.clone();
                            move |_, _, cx: &mut App| {
                                let sel = model.read(cx).selection.clone();
                                model.update(cx, |m, cx| {
                                    for id in sel {
                                        m.trash_note(id);
                                    }
                                    m.selection.clear();
                                    cx.notify();
                                });
                            }
                        }),
                );
        }
        bar.child(div().flex_1()).child(
            Button::new("bulk-clear")
                .small()
                .ghost()
                .label(format!("{} selected", selection.len()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.selection.clear();
                        cx.notify();
                    });
                })),
        )
    }
}

impl Render for ExplorerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_settings, notes, notebooks, page, active_nb, selection) = {
            let m = self.model.read(cx);
            (
                m.settings.clone(),
                m.notes.clone(),
                m.notebooks_with_default(),
                m.explorer_page,
                m.active_notebook.clone(),
                m.selection.clone(),
            )
        };
        let query = self.query.to_lowercase();
        let notebook_counts: std::collections::HashMap<String, usize> = notes
            .iter()
            .filter(|n| !n.is_trashed())
            .fold(std::collections::HashMap::new(), |mut acc, n| {
                *acc.entry(n.notebook.clone()).or_insert(0) += 1;
                acc
            });
        let mut list: Vec<Note> = notes
            .into_iter()
            .filter(|n| match page {
                ExplorerPage::Trash => n.is_trashed(),
                ExplorerPage::Starred => !n.is_trashed() && n.starred,
                ExplorerPage::Notebook => !n.is_trashed() && n.notebook == active_nb,
                ExplorerPage::AllNotes => !n.is_trashed(),
            })
            .filter(|n| {
                query.is_empty()
                    || n.title.to_lowercase().contains(&query)
                    || n.doc.text.to_lowercase().contains(&query)
            })
            .collect();
        match self.sort_by {
            SortBy::Updated => list.sort_by(|a, b| {
                a.updated
                    .partial_cmp(&b.updated)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            SortBy::Created => list.sort_by(|a, b| {
                a.created
                    .partial_cmp(&b.created)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            SortBy::Title => {
                list.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            }
        }
        if self.sort_desc {
            list.reverse();
        }
        let total = list.len();
        let page_title = match page {
            ExplorerPage::AllNotes => "All Notes".to_string(),
            ExplorerPage::Starred => "Starred".to_string(),
            ExplorerPage::Trash => "Trash".to_string(),
            ExplorerPage::Notebook => active_nb.clone(),
        };
        let model = self.model.clone();

        // Notebooks and note filters scroll; the app-level destinations stay
        // pinned to the bottom so they never fall off a short window.
        let sidebar_nav = v_flex()
            .id("sidebar-nav")
            .flex_1()
            .min_h(px(0.))
            .gap_1()
            .overflow_y_scroll()
            .child(
                h_flex()
                    .h(px(28.))
                    .px_1()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Notebooks"),
                    )
                    .child(
                        Button::new("nb-new-icon")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Plus)
                            .tooltip("New Notebook")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_new_notebook(window, cx);
                            })),
                    ),
            )
            .children(notebooks.iter().enumerate().map(|(i, name)| {
                let name = name.clone();
                let selected = page == ExplorerPage::Notebook && active_nb == name;
                let model = model.clone();
                let _ = i;
                let count = *notebook_counts.get(&name).unwrap_or(&0);
                let select_name = name.clone();
                let rename_name = name.clone();
                let delete_name = name.clone();
                notebook_item(
                    cx,
                    name.clone(),
                    count,
                    selected,
                    move |_, _, cx: &mut App| {
                        let n = select_name.clone();
                        model.update(cx, |m, cx| {
                            m.explorer_page = ExplorerPage::Notebook;
                            m.active_notebook = n.clone();
                            m.settings.active_notebook = n;
                            m.save_settings();
                            m.selection.clear();
                            cx.notify();
                        });
                    },
                    cx.listener(move |this, _, window, cx| {
                        this.rename_notebook_dialog(rename_name.clone(), window, cx);
                    }),
                    cx.listener(move |this, _, window, cx| {
                        this.delete_notebook_dialog(delete_name.clone(), window, cx);
                    }),
                )
            }))
            .child(section_label("Notes"))
            .child(nav_item(
                cx,
                "All Notes",
                Icon::new(IconName::FileText),
                page == ExplorerPage::AllNotes,
                None,
                {
                    let model = model.clone();
                    move |_, _, cx| {
                        model.update(cx, |m, cx| {
                            m.explorer_page = ExplorerPage::AllNotes;
                            m.active_notebook = "Default".into();
                            m.selection.clear();
                            cx.notify();
                        });
                    }
                },
            ))
            .child(nav_item(
                cx,
                "Starred",
                Icon::new(IconName::Star),
                page == ExplorerPage::Starred,
                None,
                {
                    let model = model.clone();
                    move |_, _, cx| {
                        model.update(cx, |m, cx| {
                            m.explorer_page = ExplorerPage::Starred;
                            m.selection.clear();
                            cx.notify();
                        });
                    }
                },
            ))
            .child(nav_item(
                cx,
                "Trash",
                Icon::new(IconName::Trash).data(TRASH_SVG.as_bytes()),
                page == ExplorerPage::Trash,
                None,
                {
                    let model = model.clone();
                    move |_, _, cx| {
                        model.update(cx, |m, cx| {
                            m.explorer_page = ExplorerPage::Trash;
                            m.selection.clear();
                            cx.notify();
                        });
                    }
                },
            ));

        let sidebar = v_flex()
            .flex_shrink_0()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .p_2()
            .gap_1()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .h(px(44.))
                    .items_center()
                    .gap_2()
                    .px_1()
                    .child(Icon::new(IconName::NotebookPen))
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("StickyDesk"),
                    ),
            )
            .child(Input::new(&self.search))
            .child(sidebar_nav)
            .child(nav_item(
                cx,
                "Settings",
                Icon::new(IconName::Settings),
                false,
                None,
                {
                    let model = model.clone();
                    move |_, _, cx| {
                        windows::open_settings_window(cx, model.clone());
                    }
                },
            ))
            .child(nav_item(
                cx,
                "About",
                Icon::new(IconName::Info),
                false,
                None,
                {
                    let model = model.clone();
                    move |_, _, cx| {
                        windows::open_about_window(cx, model.clone());
                    }
                },
            ));

        // Everything the header may spend is the window minus the fixed
        // sidebar. As the window narrows, labels are dropped first, then
        // secondary commands move into the overflow menu, and only then is
        // the page title allowed to truncate. The detail pane must never
        // report a min-content width larger than the space left by the
        // sidebar: that is what pushed the note rows past the right edge.
        let content_width = (window.bounds().size.width.as_f32() - SIDEBAR_WIDTH).max(0.);
        let wide = content_width >= 880.;
        let compact = content_width < 700.;
        let tiny = content_width < 420.;
        let show_count = content_width >= 380.;
        let show_notebook_meta = content_width >= 420.;

        let sort_label = match self.sort_by {
            SortBy::Updated => "Updated",
            SortBy::Created => "Created",
            SortBy::Title => "Title",
        };

        let sort_button = if wide {
            Button::new("sort")
                .small()
                .ghost()
                .icon(IconName::ArrowDownWideNarrow)
                .label(sort_label)
        } else {
            Button::new("sort")
                .small()
                .ghost()
                .icon(IconName::ArrowDownWideNarrow)
                .tooltip(format!("Sorted by {sort_label}"))
        }
        .on_click(cx.listener(|this, _, _, cx| {
            this.sort_by = match this.sort_by {
                SortBy::Updated => SortBy::Created,
                SortBy::Created => SortBy::Title,
                SortBy::Title => SortBy::Updated,
            };
            this.sort_desc = !this.sort_desc;
            cx.notify();
        }));

        let show_all_button = if compact {
            Button::new("show-all")
                .small()
                .icon(IconName::Eye)
                .tooltip("Show All")
        } else {
            Button::new("show-all")
                .small()
                .icon(IconName::Eye)
                .label("Show All")
        }
        .on_click({
            let model = model.clone();
            move |_, _, cx: &mut App| windows::show_all_notes(cx, model.clone())
        });

        let hide_all_button = if compact {
            Button::new("hide-all")
                .small()
                .icon(IconName::EyeOff)
                .tooltip("Hide All")
        } else {
            Button::new("hide-all")
                .small()
                .icon(IconName::EyeOff)
                .label("Hide All")
        }
        .on_click({
            let model = model.clone();
            move |_, _, cx: &mut App| windows::hide_all_notes(cx, model.clone())
        });

        let clipboard_button = Button::new("from-clipboard")
            .small()
            .icon(IconName::Clipboard)
            .label("From Clipboard")
            .on_click(cx.listener(|this, _, _, cx| {
                let text = cx.read_from_clipboard().and_then(|item| {
                    item.entries.iter().find_map(|e| match e {
                        gpui_kit::ClipboardEntry::String(s) => Some(s.text.clone()),
                        _ => None,
                    })
                });
                windows::new_note(cx, this.model.clone(), text, None);
            }));

        let more_button = {
            let model = model.clone();
            Button::new("explorer-more")
                .small()
                .ghost()
                .icon(IconName::Ellipsis)
                .tooltip("More actions")
                .dropdown_menu(move |menu, _window, _cx| {
                    let model = model.clone();
                    menu.item(
                        PopupMenuItem::new("New note from clipboard")
                            .icon(IconName::Clipboard)
                            .on_click(move |_, _, cx: &mut App| {
                                let text = cx.read_from_clipboard().and_then(|item| {
                                    item.entries.iter().find_map(|e| match e {
                                        gpui_kit::ClipboardEntry::String(s) => Some(s.text.clone()),
                                        _ => None,
                                    })
                                });
                                windows::new_note(cx, model.clone(), text, None);
                            }),
                    )
                })
        };

        let new_note_button = if tiny {
            Button::new("new-note")
                .primary()
                .icon(IconName::Plus)
                .tooltip("New Note")
        } else {
            Button::new("new-note")
                .primary()
                .icon(IconName::Plus)
                .label("New Note")
        }
        .on_click(cx.listener(|this, _, _, cx| {
            let id = this.model.update(cx, |m, _| m.create_note(None, None));
            windows::open_note_window(cx, this.model.clone(), id);
        }));

        let mut actions = h_flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(sort_button)
            .child(show_all_button)
            .child(hide_all_button);
        actions = if compact {
            actions.child(more_button)
        } else {
            actions.child(clipboard_button)
        };
        actions = actions.child(new_note_button);

        let header = h_flex()
            .h(px(56.))
            .w_full()
            .flex_shrink_0()
            .min_w(px(0.))
            .items_center()
            .gap_2()
            .px(px(if compact { 12. } else { 24. }))
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(if compact { 18. } else { 24. }))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(page_title),
            )
            .when(show_count, |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{total} notes")),
                )
            })
            .child(div().flex_1().min_w(px(0.)))
            .child(actions);

        let rows = v_flex()
            .id("note-rows")
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .px(px(12.))
            .py(px(4.))
            .overflow_y_scroll()
            .children(list.iter().enumerate().map(|(_i, note)| {
                let id = note.id;
                let selected = selection.contains(&id);
                let title = note.title.clone();
                let snippet = truncate(&note.doc.text.replace('\n', " "), 100);
                let updated = fmt_row_dt(note.updated_dt());
                let starred = note.starred;
                let color = note.color;
                let locked = note.locked;
                let notebook = note.notebook.clone();
                let model = model.clone();
                let menu_model = model.clone();
                let weak_view = cx.entity().downgrade();
                let dark_notes = {
                    let m = model.read(cx);
                    matches!(m.settings.note_mode, NoteMode::Dark)
                        || (matches!(m.settings.note_mode, NoteMode::Auto)
                            && (matches!(m.settings.app_mode, AppMode::Dark)
                                || (matches!(m.settings.app_mode, AppMode::System)
                                    && crate::system_prefers_dark())))
                };
                let card_color = if dark_notes {
                    crate::theme::note_color_dark(color)
                } else {
                    color
                };
                let card_fg = crate::theme::hsla(crate::theme::auto_font_color(card_color), 0.92);
                let card_fg_muted = card_fg.opacity(0.62);
                let hover_ink = if crate::theme::auto_font_color(card_color) == 0xEEEEEE {
                    crate::theme::hsla(0xFFFFFF, 1.0)
                } else {
                    crate::theme::hsla(0x000000, 1.0)
                };
                let card_bg = crate::theme::rgba(card_color);
                let card_border = if selected {
                    cx.theme().accent
                } else {
                    cx.theme().border.opacity(0.0)
                };
                let page_bg = cx.theme().background;
                div()
                    .id(("note-row", id as u64))
                    .group("note-card")
                    .relative()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_h(px(56.))
                    .px(px(15.))
                    .py(px(10.))
                    .rounded(px(2.))
                    .overflow_hidden()
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .cursor(gpui_kit::CursorStyle::PointingHand)
                    .on_click(move |event: &ClickEvent, _, cx: &mut App| {
                        let additive = event.modifiers().control || event.modifiers().shift;
                        model.update(cx, |m, cx| {
                            if additive {
                                if let Some(pos) = m.selection.iter().position(|x| *x == id) {
                                    m.selection.remove(pos);
                                } else {
                                    m.selection.push(id);
                                }
                            } else {
                                m.selection = vec![id];
                            }
                            cx.notify();
                        });
                        if event.click_count() >= 2 {
                            windows::open_note_window(cx, model.clone(), id);
                        }
                    })
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(2.))
                            .bg(hover_ink)
                            .opacity(0.0)
                            .group_hover("note-card", |d| d.opacity(0.07)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .truncate()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(card_fg)
                                            .child(title),
                                    )
                                    .when(starred, |d| {
                                        d.child(
                                            Icon::new(IconName::Star)
                                                .xsmall()
                                                .text_color(card_fg_muted),
                                        )
                                    })
                                    .when(locked, |d| {
                                        d.child(
                                            Icon::new(IconName::Lock)
                                                .xsmall()
                                                .text_color(card_fg_muted),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(card_fg_muted)
                                    .child(snippet),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .items_end()
                            .gap_0p5()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .text_color(card_fg_muted)
                                    .child(updated),
                            )
                            .when(show_notebook_meta, |d| {
                                d.child(
                                    div()
                                        .max_w(px(120.))
                                        .truncate()
                                        .text_xs()
                                        .text_color(card_fg_muted)
                                        .child(notebook),
                                )
                            }),
                    )
                    .child(
                        gpui_kit::canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let mut path = gpui_kit::PathBuilder::fill();
                                path.move_to(bounds.bottom_left());
                                path.line_to(bounds.top_right());
                                path.line_to(bounds.bottom_right());
                                path.close();
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, page_bg);
                                }
                            },
                        )
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .w(px(14.))
                        .h(px(14.)),
                    )
                    .context_menu(move |menu, window, cx| {
                        build_note_row_menu(
                            menu,
                            id,
                            menu_model.clone(),
                            weak_view.clone(),
                            window,
                            cx,
                        )
                    })
            }));

        let empty = total == 0;
        let body = if empty {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    Icon::new(IconName::NotebookPen)
                        .large()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("No notes to display"),
                )
                .into_any_element()
        } else {
            rows.into_any_element()
        };

        // The title bar is a fixed row; the work area must take exactly the
        // rest of the window. A full-size child here overflows the column and
        // pushes the sidebar footer below the bottom edge.
        let inner = h_flex()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .on_action(
                cx.listener(|this, _: &crate::app::actions::NewNote, _, cx| {
                    let id = this.model.update(cx, |m, _| m.create_note(None, None));
                    windows::open_note_window(cx, this.model.clone(), id);
                }),
            )
            .on_action(cx.listener(
                |this, _: &crate::app::actions::NewNoteFromClipboard, _, cx| {
                    let text = cx.read_from_clipboard().and_then(|item| {
                        item.entries.iter().find_map(|e| match e {
                            gpui_kit::ClipboardEntry::String(s) => Some(s.text.clone()),
                            _ => None,
                        })
                    });
                    windows::new_note(cx, this.model.clone(), text, None);
                },
            ))
            .on_action(
                cx.listener(|this, _: &crate::app::actions::ShowAllNotes, _, cx| {
                    windows::show_all_notes(cx, this.model.clone());
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::app::actions::HideAllNotes, _, cx| {
                    windows::hide_all_notes(cx, this.model.clone());
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::app::actions::GoNextNote, _, cx| {
                    let ids: Vec<i64> = this
                        .model
                        .read(cx)
                        .notes
                        .iter()
                        .filter(|n| !n.is_trashed())
                        .map(|n| n.id)
                        .collect();
                    if let Some(id) = ids.first() {
                        windows::open_note_window(cx, this.model.clone(), *id);
                    }
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::app::actions::OpenSettings, _, cx| {
                    windows::open_settings_window(cx, this.model.clone());
                }),
            )
            .text_color(cx.theme().foreground)
            .child(sidebar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .child(header)
                    .when(!selection.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w(px(0.))
                                .px_4()
                                .pb_2()
                                .child(self.bulk_action_bar(cx)),
                        )
                    })
                    .child(body),
            );
        super::chrome::content_frame(
            v_flex()
                .size_full()
                .child(super::chrome::title_bar(
                    "StickyDesk – Explorer",
                    window,
                    cx,
                ))
                .child(inner),
            cx,
        )
    }
}

impl ExplorerView {
    fn rename_notebook_dialog(&mut self, old: String, window: &mut Window, cx: &mut Context<Self>) {
        if old == "Default" {
            return;
        }
        let model = self.model.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Notebook name"));
        input.update(cx, |state, cx| state.set_value(old.clone(), window, cx));
        window.open_dialog(cx, move |dialog, _window, _cx| {
            let model = model.clone();
            let input = input.clone();
            let old = old.clone();
            dialog
                .title("Rename Notebook")
                .w(px(380.))
                .child(Input::new(&input))
                .footer(
                    DialogFooter::new()
                        .gap_2()
                        .child(
                            DialogClose::new()
                                .child(Button::new("nb-rename-cancel").label("Cancel")),
                        )
                        .child(
                            Button::new("nb-rename-save")
                                .primary()
                                .label("Rename")
                                .on_click({
                                    let model = model.clone();
                                    let input = input.clone();
                                    move |_, window: &mut Window, cx: &mut App| {
                                        let new = input.read(cx).value().trim().to_string();
                                        if !new.is_empty() {
                                            model.update(cx, |m, cx| {
                                                m.rename_notebook(&old, &new);
                                                m.save_settings();
                                                cx.notify();
                                            });
                                        }
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    fn delete_notebook_dialog(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if name == "Default" {
            return;
        }
        let model = self.model.clone();
        window.open_dialog(cx, move |dialog, _window, _cx| {
            let model = model.clone();
            let name = name.clone();
            dialog
                .title(format!("Delete notebook \"{name}\"?"))
                .w(px(420.))
                .child(
                    div()
                        .text_sm()
                        .child("Notes in this notebook will be deleted."),
                )
                .footer(
                    DialogFooter::new()
                        .gap_2()
                        .child(
                            DialogClose::new()
                                .child(Button::new("nb-delete-cancel").label("Cancel")),
                        )
                        .child(
                            Button::new("nb-delete-confirm")
                                .danger()
                                .label("Delete")
                                .on_click({
                                    let model = model.clone();
                                    let name = name.clone();
                                    move |_, window: &mut Window, cx: &mut App| {
                                        model.update(cx, |m, cx| {
                                            m.delete_notebook(&name);
                                            cx.notify();
                                        });
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    fn open_new_notebook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Notebook name"));
        window.open_dialog(cx, move |dialog, _window, _cx| {
            dialog
                .title("New Notebook")
                .w(px(380.))
                .child(Input::new(&input))
                .footer(
                    DialogFooter::new()
                        .gap_2()
                        .child(DialogClose::new().child(Button::new("nb-cancel").label("Cancel")))
                        .child(DialogClose::new().child(
                            Button::new("nb-save").primary().label("Create").on_click({
                                let model = model.clone();
                                let input = input.clone();
                                move |_, window: &mut Window, cx: &mut App| {
                                    let name = input.read(cx).value().trim().to_string();
                                    if !name.is_empty() {
                                        model.update(cx, |m, cx| {
                                            m.create_notebook(&name);
                                            cx.notify();
                                        });
                                    }
                                    window.close_dialog(cx);
                                }
                            }),
                        )),
                )
        });
    }
}

fn section_label(text: &str) -> impl IntoElement {
    div()
        .px_1()
        .pt_3()
        .pb_1()
        .text_xs()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(text.to_string())
}

const TRASH_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M6 6l1 15h10l1-15"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>"#;

fn build_note_row_menu(
    menu: PopupMenu,
    id: i64,
    model: Entity<AppModel>,
    view: gpui_kit::WeakEntity<ExplorerView>,
    _window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(note) = model.read(cx).note(id).cloned() else {
        return menu;
    };
    let trashed = note.is_trashed();
    let starred = note.starred;

    let m = model.clone();
    let open = PopupMenuItem::new("Open note")
        .icon(IconName::FileText)
        .on_click(move |_, _, cx| windows::open_note_window(cx, m.clone(), id));

    let v = view.clone();
    let edit_title = PopupMenuItem::new("Edit title")
        .icon(IconName::Pencil)
        .on_click(move |_, window, cx| {
            let v = v.clone();
            window.defer(cx, move |window, cx| {
                let _ = v.update(cx, |this, cx| this.edit_note_title(id, window, cx));
            });
        });

    let m = model.clone();
    let star = PopupMenuItem::new(if starred { "Remove star" } else { "Add star" })
        .icon(IconName::Star)
        .checked(starred)
        .on_click(move |_, _, cx| {
            m.update(cx, |m, cx| {
                m.mutate_note(id, |n| n.starred = !n.starred);
                cx.notify();
            });
        });

    let v = view.clone();
    let info = PopupMenuItem::new("Note info")
        .icon(IconName::Info)
        .on_click(move |_, window, cx| {
            let v = v.clone();
            window.defer(cx, move |window, cx| {
                let _ = v.update(cx, |this, cx| this.note_info_dialog(id, window, cx));
            });
        });

    let m = model.clone();
    let trash = PopupMenuItem::new("Move to trash")
        .icon(IconName::Trash)
        .on_click(move |_, _, cx| {
            m.update(cx, |m, cx| {
                m.trash_note(id);
                cx.notify();
            });
        });

    let m = model.clone();
    let restore = PopupMenuItem::new("Restore")
        .icon(IconName::Undo)
        .on_click(move |_, _, cx| {
            m.update(cx, |m, cx| {
                m.restore_note(id);
                cx.notify();
            });
        });

    let m = model.clone();
    let delete = PopupMenuItem::new("Delete forever")
        .icon(IconName::Trash)
        .on_click(move |_, _, cx| {
            m.update(cx, |m, cx| {
                m.delete_forever(id);
                cx.notify();
            });
        });

    let menu = menu.min_w(px(210.));
    if trashed {
        menu.item(restore).item(delete)
    } else {
        menu.item(open)
            .item(edit_title)
            .separator()
            .item(star)
            .item(info)
            .separator()
            .item(trash)
    }
}

fn notebook_item(
    cx: &gpui_kit::App,
    name: String,
    count: usize,
    selected: bool,
    on_select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_rename: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = cx.theme().muted.opacity(0.28);
    let selected_bg = cx.theme().accent.opacity(0.16);
    h_flex()
        .id(format!("notebook-{name}"))
        .w_full()
        .h(px(30.))
        .px_2()
        .gap_1()
        .items_center()
        .justify_start()
        .rounded(px(4.))
        .text_sm()
        .text_color(cx.theme().foreground)
        .when(selected, |d| d.bg(selected_bg))
        .hover(move |d| d.bg(hover_bg))
        .cursor(gpui_kit::CursorStyle::PointingHand)
        .on_click(on_select)
        .child(Icon::new(IconName::Folder).small())
        .child(div().flex_1().min_w(px(0.)).truncate().child(name.clone()))
        .when(count > 0, |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(count.to_string()),
            )
        })
        .when(name != "Default", |d| {
            d.child(
                Button::new(format!("nb-row-rename-{name}"))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Pencil)
                    .tooltip("Rename")
                    .on_click(on_rename),
            )
            .child(
                Button::new(format!("nb-row-delete-{name}"))
                    .ghost()
                    .xsmall()
                    .icon(IconName::TrashOff)
                    .tooltip("Delete")
                    .on_click(on_delete),
            )
        })
}

fn nav_item(
    cx: &gpui_kit::App,
    label: impl Into<SharedString>,
    icon: Icon,
    selected: bool,
    trailing: Option<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let hover_bg = cx.theme().muted.opacity(0.28);
    let selected_bg = cx.theme().accent.opacity(0.16);
    h_flex()
        .id(format!("nav-{label}"))
        .w_full()
        .h(px(30.))
        .px_2()
        .gap_2()
        .items_center()
        .justify_start()
        .rounded(px(4.))
        .text_sm()
        .text_color(cx.theme().foreground)
        .when(selected, |d| d.bg(selected_bg))
        .hover(move |d| d.bg(hover_bg))
        .cursor(gpui_kit::CursorStyle::PointingHand)
        .on_click(on_click)
        .child(icon.small())
        .child(div().flex_1().min_w(px(0.)).truncate().child(label.clone()))
        .when_some(trailing, |d, trailing| {
            d.child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(trailing),
            )
        })
}

fn info_row(label: &str, value: &str) -> impl IntoElement {
    h_flex()
        .gap_2()
        .child(
            div()
                .w(px(80.))
                .text_sm()
                .text_color(gpui_kit::rgb(0x808080))
                .child(label.to_string()),
        )
        .child(div().text_sm().child(value.to_string()))
}

/// Timestamps in the note list stay short so the row keeps room for the
/// title: the time of day for today, month/day within the year, and the full
/// date only for older notes.
fn fmt_row_dt(dt: Option<chrono::NaiveDateTime>) -> String {
    use chrono::Datelike as _;
    let Some(dt) = dt else {
        return "-".into();
    };
    let now = chrono::Local::now().naive_local();
    if dt.date() == now.date() {
        dt.format("%H:%M").to_string()
    } else if dt.year() == now.year() {
        dt.format("%m/%d").to_string()
    } else {
        dt.format("%Y/%m/%d").to_string()
    }
}

fn fmt_dt(dt: Option<chrono::NaiveDateTime>) -> String {
    dt.map(|d| d.format("%m/%d/%Y %H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}

fn truncate(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}
