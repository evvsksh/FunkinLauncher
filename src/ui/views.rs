use super::*;

impl Launcher {
    // Header tabs, search, and sort controls
    pub(super) fn header(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let narrow = width < 800.;
        let tab = self.tab;
        let from = if tab == Tab::Browse { 92. } else { 4. };
        let to = if tab == Tab::Browse { 4. } else { 92. };
        let tab_button = |id: &'static str, value: Tab, cx: &mut Context<Self>| {
            div()
                .id(id)
                .w(px(84.))
                .h(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if tab == value { WELL } else { TEXT }))
                .child(id)
                .on_click(cx.listener(move |this, _, _, cx| this.show_tab(value, cx)))
        };
        let tabs = div()
            .relative()
            .flex()
            .flex_none()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(10.))
            .bg(rgb(WELL))
            .child(
                div()
                    .absolute()
                    .top(px(4.))
                    .w(px(84.))
                    .h(px(32.))
                    .rounded(px(7.))
                    .bg(rgb(ACCENT))
                    .with_animation(
                        ("tab-pill", (tab == Tab::Installed) as usize),
                        ease(260),
                        move |pill, t| pill.left(px(from + (to - from) * t)),
                    ),
            )
            .child(tab_button("Browse", Tab::Browse, cx))
            .child(tab_button("Installed", Tab::Installed, cx));
        let sort = div()
            .id("sort")
            .size(px(40.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(if self.sort_open { ACCENT } else { LINE }))
            .bg(rgb(CARD))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(SLOT)))
            .child(icon("sort", 16., 0xD3BFDF))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.sort_open = !this.sort_open;
                cx.notify();
            }));
        let focus = self.search.read(cx).focus.clone();
        let search = div()
            .h(px(40.))
            .px_4()
            .flex()
            .items_center()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE_STRONG))
            .bg(rgb(WELL))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx)
            })
            .child(icon("search", 16., 0xD3BFDF))
            .child(div().flex_1().min_w_0().child(self.search.clone()));
        let title = div().flex().items_center().gap_3().min_w_0().child(
            div()
                .size(px(46.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .border_1()
                .border_color(rgb(LINE_STRONG))
                .bg(rgb(BG))
                .child(img(ImageSource::Image(self.logo.clone())).size(px(34.))),
        );
        let title = title.when(width >= 600., |t| {
            t.child(
                div()
                    .truncate()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .child("Funkin Launcher"),
            )
        });
        let row = div()
            .h(px(70.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(20.))
            .child(title)
            .child(div().flex_1())
            .child(tabs)
            .child(sort);
        div()
            .flex_none()
            .px(px(if width < 600. { 16. } else { 32. }))
            .bg(rgb(HEADER))
            .map(|header| {
                if narrow {
                    header.pb_3().child(row).child(search)
                } else {
                    header.child(row.child(search.w(px(248.)).flex_none()))
                }
            })
    }

    // Sort option popup
    pub(super) fn sort_menu(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (labels, chosen): (Vec<&str>, usize) = match self.tab {
            Tab::Browse => (BROWSE_SORTS.iter().map(|s| s.0).collect(), self.browse_sort),
            Tab::Installed => (LIBRARY_SORTS.to_vec(), self.library_sort),
        };
        let right = if width < 800. {
            if width < 600. { 16. } else { 32. }
        } else {
            300.
        };
        div()
            .absolute()
            .right(px(right))
            .w(px(200.))
            .p_1()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE_STRONG))
            .bg(rgb(CARD))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.sort_open = false;
                cx.notify();
            }))
            .children(labels.into_iter().enumerate().map(|(index, label)| {
                div()
                    .id(("sort-option", index))
                    .h(px(34.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(rgb(if index == chosen { ACCENT } else { TEXT }))
                    .hover(|s| s.bg(rgb(SLOT)))
                    .child(label)
                    .when(index == chosen, |d| d.child(icon("check", 15., ACCENT)))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_sort(index, cx)))
            }))
            .with_animation("sort-menu", ease(160), |menu, t| {
                menu.opacity(t).top(px(54. + 8. * t))
            })
    }

    // Per-mod action buttons
    pub(super) fn actions(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let row = div().h(px(36.)).flex().gap_2();
        let library = self.tab == Tab::Installed;
        let key = id as usize;

        if let Some(job) = self.jobs.get(&id) {
            if let Some(error) = &job.error {
                let message = error.clone();
                return row
                    .child(
                        button(("retry", key), Look::Danger)
                            .flex_1()
                            .child(icon("alert", 15., DANGER))
                            .child("Retry")
                            .on_click(cx.listener(move |this, _, _, cx| this.download(id, cx))),
                    )
                    .child(button(("reason", key), Look::Quiet).child("Why?").on_click(
                        cx.listener(move |this, _, _, cx| this.notify_user(message.clone(), cx)),
                    ))
                    .child(
                        button(("dismiss", key), Look::Quiet)
                            .child(icon("close", 15., TEXT))
                            .on_click(cx.listener(move |this, _, _, cx| this.cancel(id, cx))),
                    );
            }
            let p = &job.progress;
            let (done, total) = (p.done.load(Relaxed), p.total.load(Relaxed));
            let fraction = if total > 0 {
                (done as f32 / total as f32).min(1.)
            } else {
                0.
            };
            let label = match p.phase.load(Relaxed) {
                installer::DOWNLOADING if total > 0 => {
                    format!("{:.0}% of {}", fraction * 100., bytes(total))
                }
                installer::DOWNLOADING => bytes(done),
                installer::VERIFYING => "Verifying".into(),
                installer::EXTRACTING => "Extracting".into(),
                _ => "Queued".into(),
            };
            return row
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h_full()
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(rgb(WELL))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(relative(fraction))
                                .rounded(px(8.))
                                .bg(rgb(LINE_STRONG)),
                        )
                        .child(
                            div()
                                .absolute()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .child(spinner(id, 14., ACCENT))
                                .child(label),
                        ),
                )
                .child(
                    button(("cancel", key), Look::Quiet)
                        .child(icon("close", 15., TEXT))
                        .on_click(cx.listener(move |this, _, _, cx| this.cancel(id, cx))),
                );
        }

        let Some(entry) = self.entry(id) else {
            if self.without_files.contains(&id) {
                return row.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(MUTED))
                        .child("No files to download"),
                );
            }
            return row.child(
                button(("download", key), Look::Primary)
                    .flex_1()
                    .child("Download")
                    .on_click(cx.listener(move |this, _, _, cx| this.download(id, cx))),
            );
        };

        let main = match self.running.get(&id) {
            Some(sender) => button(("stop", key), Look::Danger)
                .child(icon("stop", 15., DANGER))
                .child(if sender.is_some() { "Stop" } else { "Stopping" })
                .on_click(cx.listener(move |this, _, _, cx| this.stop(id, cx))),
            None if entry.program.is_some() => button(("play", key), Look::Primary)
                .child(icon("play", 15., WELL))
                .child("Play")
                .on_click(cx.listener(move |this, _, window, cx| this.play(id, window, cx))),
            None => button(("open", key), Look::Primary)
                .child(icon("folder", 15., WELL))
                .child("Open folder")
                .on_click(cx.listener(move |this, _, window, cx| this.play(id, window, cx))),
        };
        let row = row.child(main.flex_1());
        if !library || self.running.contains_key(&id) {
            return row;
        }
        let dir = entry.dir();
        row.child(
            button(("programs", key), Look::Quiet)
                .child(icon("chip", 16., TEXT))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(entry) = this.entry(id) {
                        let found = installer::find_programs(&entry.dir());
                        this.modals.push_back(Modal::Programs { id, found });
                        cx.notify();
                    }
                })),
        )
        .child(
            button(("folder", key), Look::Quiet)
                .child(icon("folder", 16., TEXT))
                .on_click(move |_, _, cx| cx.reveal_path(&dir)),
        )
        .child(
            button(("trash", key), Look::Quiet)
                .child(icon("trash", 16., DANGER))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modals.push_back(Modal::Uninstall { id });
                    cx.notify();
                })),
        )
    }

    // Mod card contents
    pub(super) fn card(&mut self, id: u64, cx: &mut Context<Self>) -> Div {
        let picture = self.thumbnail(id, cx);
        let Some(info) = self.info(id) else {
            return div().flex_1();
        };
        let stat = |name: &'static str, value: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(name, 14., 0xCDB2E1))
                .child(value)
        };
        let stats = div()
            .h(px(16.))
            .flex()
            .gap(px(20.))
            .overflow_hidden()
            .text_size(px(13.))
            .child(stat("eye", compact(info.views)))
            .child(stat("heart", compact(info.likes)))
            .child(stat(
                "download",
                info.downloads.map_or_else(|| "-".into(), compact),
            ));
        let name = info.name.clone();
        let slot = div()
            .h(px(140.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_t(px(11.))
            .overflow_hidden()
            .bg(rgb(SLOT))
            .child(match picture {
                Some(picture) => img(ImageSource::Render(picture))
                    .size_full()
                    .rounded_t(px(11.))
                    .object_fit(ObjectFit::Cover)
                    .with_animation(("thumb", id), ease(350), |image, t| image.opacity(t))
                    .into_any_element(),
                None => icon("image", 40., MUTED).into_any_element(),
            });
        div()
            .flex_1()
            .min_w_0()
            .h(px(CARD_HEIGHT))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(CARD))
            .hover(|s| s.border_color(rgb(ACCENT)))
            .child(slot)
            .child(
                div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap(px(11.))
                    .child(
                        div()
                            .h(px(24.))
                            .truncate()
                            .text_size(px(20.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white())
                            .child(name),
                    )
                    .child(stats)
                    .child(self.actions(id, cx)),
            )
    }

    // IDs shown by the current tab
    pub(super) fn visible_ids(&self) -> Vec<u64> {
        if self.tab == Tab::Browse {
            return self.mods.iter().map(|m| m.id).collect();
        }
        let query = self.query.to_lowercase();
        let matches = |m: &ModInfo| {
            m.name.to_lowercase().contains(&query) || m.author.to_lowercase().contains(&query)
        };
        let mut list: Vec<&Installed> =
            self.installed.iter().filter(|m| matches(&m.info)).collect();
        let name = |m: &Installed| m.info.name.to_lowercase();
        match self.library_sort {
            0 => list.sort_by_key(|m| Reverse(m.installed_at)),
            1 => list.sort_by_key(|m| Reverse((m.last_played, m.installed_at))),
            2 => list.sort_by_cached_key(|m| name(m)),
            3 => list.sort_by_cached_key(|m| Reverse(name(m))),
            4 => list.sort_by_key(|m| Reverse(m.size)),
            _ => list.sort_by_key(|m| Reverse(m.info.downloads)),
        }
        self.jobs
            .values()
            .filter(|j| matches(&j.info) && self.entry(j.info.id).is_none())
            .map(|j| j.info.id)
            .chain(list.iter().map(|m| m.info.id))
            .collect()
    }

    // Main browse or installed content
    pub(super) fn body(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let pad = if width < 600. { 16. } else { 32. };
        let columns = (((width - 2. * pad + GAP) / (CARD_MIN_WIDTH + GAP)) as usize).max(1);
        self.shown = self.visible_ids();

        if self.shown.is_empty() {
            let browsing = self.tab == Tab::Browse;
            if browsing && self.loading {
                let placeholder = || {
                    div()
                        .flex_1()
                        .h(px(CARD_HEIGHT))
                        .rounded(px(12.))
                        .bg(rgb(CARD))
                };
                let rows = (0..2).map(|_| {
                    div()
                        .flex()
                        .gap(px(GAP))
                        .children((0..columns).map(|_| placeholder()))
                });
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .px(px(pad))
                    .pt(px(26.))
                    .children(rows)
                    .with_animation(
                        "skeleton",
                        Animation::new(Duration::from_millis(1200))
                            .repeat()
                            .with_easing(pulsating_between(0.45, 1.0))
                            .with_max_fps(30.),
                        |grid, t| grid.opacity(t),
                    )
                    .into_any_element();
            }
            let (title, hint, action) = match (&self.load_error, browsing) {
                (Some(error), true) => ("Could not load mods", error.clone(), Some("Try again")),
                _ if !self.query.is_empty() => (
                    "No mods match your search",
                    "Try a shorter or different name.".into(),
                    None,
                ),
                (None, true) => ("No mods found", "GameBanana returned nothing.".into(), None),
                _ => (
                    "Nothing installed yet",
                    "Mods you download show up here.".into(),
                    Some("Browse mods"),
                ),
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .px(px(pad))
                .child(icon("image", 56., MUTED))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(div().text_color(rgb(MUTED)).child(hint))
                .children(action.map(|label| {
                    button("empty-action", Look::Primary)
                        .child(label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.tab == Tab::Browse {
                                this.reload(cx)
                            } else {
                                this.show_tab(Tab::Browse, cx)
                            }
                        }))
                }))
                .into_any_element();
        }

        let rows = self.shown.len().div_ceil(columns);
        let list = uniform_list(
            "grid",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                if this.tab == Tab::Browse && range.end + 1 >= rows && this.load_error.is_none() {
                    this.load_more(cx);
                }
                range
                    .map(|row| {
                        let ids: Vec<u64> = this
                            .shown
                            .iter()
                            .skip(row * columns)
                            .take(columns)
                            .copied()
                            .collect();
                        let missing = columns - ids.len();
                        div()
                            .h(px(CARD_HEIGHT + GAP))
                            .w_full()
                            .flex()
                            .gap(px(GAP))
                            .px(px(pad))
                            .pt(px(GAP))
                            .children(ids.into_iter().map(|id| this.card(id, cx)))
                            .children((0..missing).map(|_| div().flex_1()))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .pb(px(GAP));

        let footer = if self.tab != Tab::Browse {
            None
        } else if self.load_error.is_some() {
            Some(
                button("more-retry", Look::Danger)
                    .child("Could not load more. Try again")
                    .on_click(cx.listener(|this, _, _, cx| this.load_more(cx)))
                    .into_any_element(),
            )
        } else if self.loading {
            Some(spinner(0, 24., ACCENT).into_any_element())
        } else {
            None
        };
        div()
            .size_full()
            .relative()
            .pt(px(8.))
            .child(list)
            .children(footer.map(|footer| {
                div()
                    .absolute()
                    .bottom_3()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(footer)
            }))
            .into_any_element()
    }

    // Active dialog contents
    pub(super) fn modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let modal = self.modals.front()?;
        let heading = |title: String, detail: String| {
            div()
                .flex_none()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white())
                        .child(title),
                )
                .child(div().mt_1().text_color(rgb(MUTED)).child(detail))
        };
        let list = || {
            div()
                .id("modal-list")
                .flex()
                .flex_col()
                .gap_2()
                .min_h_0()
                .overflow_y_scroll()
        };
        let footer = || div().flex().flex_none().flex_wrap().justify_end().gap_2();
        let close = |label: &'static str, cx: &mut Context<Self>| {
            button("modal-close", Look::Quiet)
                .child(label)
                .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx)))
        };

        let panel = div()
            .w_full()
            .max_w(px(580.))
            .max_h_full()
            .flex()
            .flex_col()
            .gap_4()
            .p(px(24.))
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(LINE_STRONG))
            .bg(rgb(CARD))
            .shadow_lg();
        let panel = match modal {
            Modal::Files { id, files } => {
                let id = *id;
                let rows = files.iter().enumerate().map(|(index, file)| {
                    let name = file.name.clone().unwrap_or_else(|| "Unnamed file".into());
                    let detail = format!(
                        "{}, {} downloads",
                        bytes(file.size.unwrap_or(0)),
                        compact(file.downloads.unwrap_or(0)),
                    );
                    let file = file.clone();
                    choice(index, name, detail, false).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.modals.pop_front();
                            this.start(id, file.clone(), cx);
                            cx.notify();
                        },
                    ))
                });
                panel
                    .child(heading(
                        "Choose a file".into(),
                        "There are multiple files available, choose one.".into(),
                    ))
                    .child(list().children(rows.collect::<Vec<_>>()))
                    .child(footer().child(close("Cancel", cx)))
            }
            Modal::Programs { id, found } => {
                let id = *id;
                let current = self.entry(id).and_then(|m| m.program.clone());
                let rows = found.iter().enumerate().map(|(index, program)| {
                    let path = program.path.to_string_lossy().into_owned();
                    let chosen = current.as_ref() == Some(&path);
                    let detail = program.kind.label().to_owned();
                    choice(index, path.clone(), detail, chosen).on_click(
                        cx.listener(move |this, _, _, cx| this.use_program(id, path.clone(), cx)),
                    )
                });
                let detail = if found.is_empty() {
                    "No program was found in this mod's folder."
                } else {
                    "Choose a file."
                };
                panel
                    .child(heading("Choose the program".into(), detail.into()))
                    .child(list().children(rows.collect::<Vec<_>>()))
                    .child(footer().child(close("Close", cx)))
            }
            Modal::WineMissing { id } => {
                let id = *id;
                let retry = cx.listener(move |this, _, window, cx| {
                    this.modals.pop_front();
                    this.play(id, window, cx);
                });
                panel
                    .child(heading(
                        "Wine is required".into(),
                        "No usable Wine executable was found for this mod.".into(),
                    ))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(MUTED))
                            .child("Install Wine with your distribution's package manager."),
                    )
                    .child(
                        div()
                            .h(px(42.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgb(LINE_STRONG))
                            .bg(rgb(WELL))
                            .child(self.wine_path.clone()),
                    )
                    .child(
                        footer()
                            .child(
                                button("wine-guide", Look::Quiet)
                                    .child("Wine installation guide")
                                    .on_click(|_, _, cx| {
                                        cx.open_url("https://www.winehq.org/?page=download")
                                    }),
                            )
                            .child(
                                button("wine-retry", Look::Quiet)
                                    .child("Try again")
                                    .on_click(retry),
                            )
                            .child(
                                button("wine-save", Look::Primary)
                                    .child("Save path and launch")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.save_wine_path_and_play(id, window, cx)
                                    })),
                            )
                            .child(close("Close", cx)),
                    )
            }
            Modal::Uninstall { id } => {
                let id = *id;
                let entry = self.entry(id);
                let name = entry.map_or_else(String::new, |m| m.info.name.clone());
                let size = bytes(entry.map_or(0, |m| m.size));
                panel
                    .child(heading(
                        format!("Remove {name}?"),
                        format!("This deletes the mod folder ({size}), including any saves in it."),
                    ))
                    .child(
                        footer().child(close("Keep it", cx)).child(
                            button("confirm-remove", Look::Danger)
                                .child("Remove mod")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.uninstall(id, cx)),
                                ),
                        ),
                    )
            }
            Modal::Crash { report } => {
                let details = report.details.clone();
                panel
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap_3()
                            .child(icon("alert", 24., DANGER))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(heading(report.title.clone(), report.summary.clone())),
                            ),
                    )
                    .child(
                        div()
                            .id("crash-log")
                            .h(px(220.))
                            .min_h(px(60.))
                            .overflow_y_scroll()
                            .p_3()
                            .rounded(px(8.))
                            .bg(rgb(WELL))
                            .text_size(px(12.))
                            .child(report.details.clone()),
                    )
                    .child(
                        footer().child(close("Close", cx)).child(
                            button("copy-report", Look::Quiet)
                                .child("Copy to clipboard")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let item = ClipboardItem::new_string(details.clone());
                                    cx.write_to_clipboard(item);
                                    this.notify_user("Report copied", cx);
                                })),
                        ),
                    )
            }
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .p_4()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0b0512cc))
                .occlude()
                .child(panel.with_animation("modal-panel", ease(240), |panel, t| {
                    panel.opacity(t).mt(px(24. * (1. - t)))
                }))
                .with_animation("modal-shade", ease(180), |shade, t| shade.opacity(t)),
        )
    }
}
