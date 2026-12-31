use super::*;

impl Launcher {
    // Fetch mod details and choose a downloadable file
    pub(super) fn download(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(info) = self.info(id).cloned() else {
            return;
        };
        let progress = Arc::new(Progress::default());
        self.jobs.insert(
            id,
            Job {
                info,
                progress: progress.clone(),
                error: None,
            },
        );
        self.tick(cx);
        let client = self.client.clone();
        let work = async move { Ok(client.get_mod(id).await?) };
        self.task(cx, work, move |this, result, cx| {
            let Some(job) = this.jobs.get_mut(&id) else {
                return;
            };
            if !Arc::ptr_eq(&job.progress, &progress) {
                return;
            }
            match result {
                Ok(details) => {
                    job.info.downloads = details.downloads.or(job.info.downloads);
                    let mut files: Vec<_> = details
                        .files
                        .into_iter()
                        .filter(|f| f.download_url.is_some())
                        .collect();
                    files.sort_by_key(|f| Reverse((suits_platform(f), f.date_added)));
                    match files.len() {
                        0 => job.error = Some("This mod has no downloadable files".into()),
                        1 => this.start(id, files.remove(0), cx),
                        _ => this.modals.push_back(Modal::Files { id, files }),
                    }
                }
                Err(error) => job.error = Some(format!("{error:#}").into()),
            }
        });
        cx.notify();
    }

    // Run the installer for the selected file
    pub(super) fn start(&mut self, id: u64, file: RemoteFile, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.get(&id) else {
            return;
        };
        let (client, info, progress) =
            (self.client.clone(), job.info.clone(), job.progress.clone());
        let slots = self.download_slots.clone();
        let shared = progress.clone();
        let work = async move {
            let _slot = slots.acquire_owned().await?;
            installer::install(client, info, file, shared).await
        };
        self.task(cx, work, move |this, result, cx| {
            let current = this
                .jobs
                .get(&id)
                .is_some_and(|j| Arc::ptr_eq(&j.progress, &progress));
            match result {
                Ok(mut entry) => {
                    if current {
                        this.jobs.remove(&id);
                    }
                    if let Some(old) = this.installed.iter().find(|m| m.info.id == id) {
                        entry.last_played = old.last_played;
                    }
                    let name = entry.info.name.clone();
                    match this.store.save(&entry) {
                        Ok(()) => this.notify_user(format!("Installed {name}"), cx),
                        Err(error) => {
                            this.notify_user(format!("Could not save {name}: {error}"), cx)
                        }
                    }
                    this.installed.retain(|m| m.info.id != id);
                    this.installed.push(entry);
                }
                Err(error) if current => {
                    tracing::warn!(%error, id, "install failed");
                    if let Some(job) = this.jobs.get_mut(&id) {
                        job.error = Some(format!("{error:#}").into());
                    }
                }
                Err(_) => {}
            }
        });
    }

    // Cancel an active install
    pub(super) fn cancel(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.remove(&id) {
            job.progress.cancelled.store(true, Relaxed);
        }
        cx.notify();
    }

    // Refresh active install progress
    pub(super) fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        self.after(Duration::from_millis(150), cx, |this, cx| {
            this.ticking = false;
            if this.jobs.values().any(|j| j.error.is_none()) {
                this.tick(cx);
                cx.notify();
            }
        });
    }

    // Look up installed and visible mod information
    pub(super) fn entry(&self, id: u64) -> Option<&Installed> {
        self.installed.iter().find(|m| m.info.id == id)
    }

    pub(super) fn info(&self, id: u64) -> Option<&ModInfo> {
        let online = || self.mods.iter().find(|m| m.id == id);
        let local = || self.entry(id).map(|m| &m.info);
        let job = || self.jobs.get(&id).map(|j| &j.info);
        match self.tab {
            Tab::Browse => online().or_else(local).or_else(job),
            Tab::Installed => local().or_else(job),
        }
    }

    // Launch and track an installed mod
    pub(super) fn play(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.installed.iter().position(|m| m.info.id == id) else {
            return;
        };
        if self.running.contains_key(&id) {
            return;
        }
        let custom_wine = self.store.setting("wine_path");
        let entry = &mut self.installed[index];
        let dir = entry.dir();
        if !entry
            .program
            .as_ref()
            .is_some_and(|p| dir.join(p).is_file())
        {
            entry.program = installer::find_programs(&dir)
                .first()
                .map(|p| p.path.to_string_lossy().into_owned());
        }
        let Some(program) = entry.program.as_ref().map(|p| dir.join(p)) else {
            cx.reveal_path(&dir);
            self.notify_user(
                "No launchable program found. This might not contain a mod at all :|",
                cx,
            );
            return;
        };
        if !cfg!(windows)
            && installer::kind_of(&program) == Some(installer::Kind::Pe)
            && game::wine_path(custom_wine.as_deref()).is_none()
        {
            self.modals.push_back(Modal::WineMissing { id });
            cx.notify();
            return;
        }
        entry.last_played = Some(store::now());
        if let Err(error) = self.store.save(entry) {
            tracing::warn!(%error, "could not save play time");
        }
        let title = entry.info.name.clone();
        let (stop_sender, stop) = oneshot::channel::<()>();
        self.running.insert(id, Some(stop_sender));
        self.game_active.store(true, Relaxed);
        let game_active = self.game_active.clone();
        let runtime = self.runtime.clone();
        let app = cx.to_async();
        let entity = cx.entity();
        let window_handle = window.window_handle();
        window.minimize_window();
        let game =
            runtime.spawn(async move { game::run(id, title, program, custom_wine, stop).await });
        app.spawn(async move |cx| {
            let report = match game.await {
                Ok(report) => report,
                Err(error) => {
                    tracing::error!(%error, "game task failed");
                    None
                }
            };
            game_active.store(false, Relaxed);
            entity.update(cx, |this, cx| {
                this.running.remove(&id);
                cx.notify();
            });
            if report.is_some() {
                tracing::info!("game exited with a crash report");
            }
            cx.update(|cx| cx.activate(true));
            window_handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        })
        .detach();
    }

    // Stop a running mod
    pub(super) fn stop(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(sender) = self.running.get_mut(&id).and_then(Option::take) {
            let _ = sender.send(());
        }
        cx.notify();
    }

    // Remove an installed mod
    pub(super) fn uninstall(&mut self, id: u64, cx: &mut Context<Self>) {
        self.modals.pop_front();
        let Some(entry) = self.entry(id) else { return };
        let (dir, name) = (entry.dir(), entry.info.name.clone());
        let work = async move {
            tokio::task::spawn_blocking(move || match std::fs::remove_dir_all(dir) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            })
            .await?
        };
        self.task(cx, work, move |this, result, cx| {
            let removed = result.and_then(|()| this.store.remove(id));
            match removed {
                Ok(()) => {
                    this.installed.retain(|m| m.info.id != id);
                    this.notify_user(format!("Removed {name}"), cx);
                }
                Err(error) => this.notify_user(format!("Could not remove {name}: {error}"), cx),
            }
        });
    }

    // Save the selected executable
    pub(super) fn use_program(&mut self, id: u64, path: String, cx: &mut Context<Self>) {
        self.modals.pop_front();
        if let Some(entry) = self.installed.iter_mut().find(|m| m.info.id == id) {
            entry.program = Some(path);
            if let Err(error) = self.store.save(entry) {
                tracing::warn!(%error, "could not save the program choice");
            }
        }
        cx.notify();
    }

    // Save the Wine path and continue launching
    pub(super) fn save_wine_path_and_play(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.wine_path.read(cx).value().trim().to_owned();
        if !path.is_empty() && game::wine_path(Some(&path)).is_none() {
            self.notify_user("That Wine executable could not be found or run.", cx);
            return;
        }
        self.store.set_setting("wine_path", &path);
        self.modals.pop_front();
        self.play(id, window, cx);
    }

    // Close the active dialog
    pub(super) fn close_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(Modal::Files { id, .. }) = self.modals.pop_front() {
            self.cancel(id, cx);
        }
        cx.notify();
    }

    // Handle window-level keyboard shortcuts
    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let search = self.search.read(cx).focus.clone();
        match event.keystroke.key.as_str() {
            "escape" if self.sort_open => self.sort_open = false,
            "escape" if !self.modals.is_empty() => self.close_modal(cx),
            "escape" => window.focus(&self.focus, cx),
            "f" if event.keystroke.modifiers.secondary(cx) => window.focus(&search, cx),
            "/" if !search.is_focused(window) => {
                window.focus(&search, cx);
                window.prevent_default();
            }
            _ => return,
        }
        cx.notify();
    }
}
