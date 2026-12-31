use super::*;

impl Launcher {
    // Reset browse state and load the first page
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.mods.clear();
        self.without_files.clear();
        self.thumbs.failed.clear();
        self.page = 0;
        self.complete = false;
        self.loading = false;
        self.loaded_query = self.query.clone();
        self.scroll = UniformListScrollHandle::new();
        self.load_more(cx);
    }

    pub(super) fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.complete {
            return;
        }
        self.loading = true;
        self.load_error = None;
        let (client, generation) = (self.client.clone(), self.generation);
        let page = self.page + 1;
        let sort = BROWSE_SORTS[self.browse_sort].1;
        let query = self.loaded_query.clone();
        let work = async move { Ok(client.list_fnf_mods(page, sort, &query).await?) };
        self.task(cx, work, move |this, result, cx| {
            if this.generation != generation {
                return;
            }
            this.loading = false;
            let response = match result {
                Ok(response) => response,
                Err(error) => {
                    this.load_error = Some(format!("{error:#}").into());
                    return;
                }
            };
            this.page = page;
            this.complete = response.metadata.complete || response.records.is_empty();
            let mut ids = Vec::new();
            for record in response.records {
                if this.mods.iter().any(|m| m.id == record.id) {
                    continue;
                }
                if !record.has_files {
                    this.without_files.insert(record.id);
                }
                ids.push(record.id);
                let hidden = record.visibility.as_deref() == Some("hide");
                this.mods.push(ModInfo {
                    id: record.id,
                    name: record.name,
                    author: record.author.and_then(|a| a.name).unwrap_or_default(),
                    image_url: record
                        .preview_media
                        .filter(|_| !hidden)
                        .and_then(|media| media.thumbnail_url()),
                    views: record.views,
                    likes: record.likes,
                    downloads: None,
                });
            }
            this.load_counts(ids, cx);
        });
        cx.notify();
    }

    // Fill in download counts after page results arrive
    pub(super) fn load_counts(&mut self, ids: Vec<u64>, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let client = self.client.clone();
        let work = async move { Ok(client.download_counts(&ids).await?) };
        self.task(cx, work, |this, result, _| match result {
            Ok(counts) => {
                let counts: HashMap<u64, u64> = counts.into_iter().collect();
                for info in &mut this.mods {
                    info.downloads = counts.get(&info.id).copied().or(info.downloads);
                }
            }
            Err(error) => tracing::warn!(%error, "could not load download counts"),
        });
    }

    // Debounce search text before reloading
    pub(super) fn searched(&mut self, text: String, cx: &mut Context<Self>) {
        self.query = text.trim().to_owned();
        self.search_generation += 1;
        let generation = self.search_generation;
        self.after(Duration::from_millis(350), cx, move |this, cx| {
            if this.search_generation == generation
                && this.tab == Tab::Browse
                && this.query != this.loaded_query
            {
                this.reload(cx);
            }
        });
        cx.notify();
    }

    // Switch tabs and reset the scroll position
    pub(super) fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.sort_open = false;
        self.scroll = UniformListScrollHandle::new();
        if tab == Tab::Browse && self.query != self.loaded_query {
            self.reload(cx);
        }
        cx.notify();
    }

    // Update the active sort option
    pub(super) fn choose_sort(&mut self, index: usize, cx: &mut Context<Self>) {
        self.sort_open = false;
        match self.tab {
            Tab::Browse if self.browse_sort != index => {
                self.browse_sort = index;
                self.store.set_setting("browse_sort", &index.to_string());
                self.reload(cx);
            }
            Tab::Installed => {
                self.library_sort = index;
                self.store.set_setting("library_sort", &index.to_string());
                self.scroll = UniformListScrollHandle::new();
            }
            Tab::Browse => {}
        }
        cx.notify();
    }
}
