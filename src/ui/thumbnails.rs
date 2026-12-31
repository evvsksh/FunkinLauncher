use super::*;

impl Launcher {
    // Load a cached thumbnail or start a request
    pub(super) fn thumbnail(
        &mut self,
        id: u64,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        self.thumbs.clock += 1;
        if let Some((image, used)) = self.thumbs.ready.get_mut(&id) {
            *used = self.thumbs.clock;
            return Some(image.clone());
        }
        let url = self.info(id)?.image_url.clone()?;
        if self.thumbs.failed.contains(&id) || !self.thumbs.pending.insert(id) {
            return None;
        }
        let (http, slots) = (self.client.http().clone(), self.image_slots.clone());
        let work = async move {
            let _slot = slots.acquire_owned().await?;
            store::thumbnail(http, id, url).await
        };
        self.task(cx, work, move |this, result, cx| {
            this.thumbs.pending.remove(&id);
            match result {
                Ok(pixels) => {
                    let frame = image::Frame::new(pixels);
                    let picture = Arc::new(RenderImage::new(smallvec::smallvec![frame]));
                    this.thumbs.ready.insert(id, (picture, this.thumbs.clock));
                    this.trim_thumbnails(cx);
                }
                Err(error) => {
                    tracing::debug!(%error, id, "thumbnail failed");
                    this.thumbs.failed.insert(id);
                }
            }
        });
        None
    }

    // Drop least recently used thumbnails
    pub(super) fn trim_thumbnails(&mut self, cx: &mut Context<Self>) {
        while self.thumbs.ready.len() > THUMB_LIMIT {
            let oldest = self.thumbs.ready.iter().min_by_key(|(_, (_, used))| *used);
            let Some(id) = oldest.map(|(id, _)| *id) else {
                break;
            };
            if let Some((image, _)) = self.thumbs.ready.remove(&id) {
                cx.drop_image(image, None);
            }
        }
    }
}
