#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod game;
mod icons;
mod installer;
mod logging;
mod store;
mod ui;

use crate::icons::Icons;
use anyhow::Result;
use gpui::{App, QuitMode};
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

fn main() -> Result<()> {
    logging::init()?;
    game::install_panic_hook();
    let store = store::Store::open()?;
    installer::clean_leftovers();

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(8)
            .enable_all()
            .build()?,
    );
    let game_active = Arc::new(AtomicBool::new(false));

    gpui_platform::application()
        .with_assets(Icons)
        .run(move |cx: &mut App| {
            if let Err(error) = cx.text_system().add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Regular.otf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-SemiBold.otf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Bold.otf")),
            ]) {
                tracing::warn!(%error, "could not load the bundled font");
            }
            cx.set_quit_mode(QuitMode::Explicit);
            let active = game_active.clone();
            cx.on_window_closed(move |cx, _| {
                if !active.load(Relaxed) {
                    cx.quit();
                }
            })
            .detach();
            let opened = ui::open_launcher(store, runtime.clone(), game_active.clone(), None, cx);
            cx.spawn(async move |cx| match opened.await {
                Ok(_) => cx.update(|cx| cx.activate(true)),
                Err(error) => {
                    tracing::error!(%error, "could not open the window");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    Ok(())
}
