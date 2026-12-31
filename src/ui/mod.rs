use crate::{
    api::{GameBananaClient, models::File as RemoteFile},
    game::{self, CrashReport},
    installer::{self, Program, Progress},
    store::structs::{Installed, ModInfo},
    store::{self, Store},
};
mod input;

use anyhow::Result;

use self::input::{Changed, TextInput};
use gpui::prelude::*;
use gpui::*;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    runtime::Runtime,
    sync::{Semaphore, oneshot},
};

// Theme and layout values
const BG: u32 = 0x211231;
const HEADER: u32 = 0x2E1945;
const CARD: u32 = 0x2D1B3D;
const SLOT: u32 = 0x342543;
const WELL: u32 = 0x231332;
const LINE: u32 = 0x523962;
const LINE_STRONG: u32 = 0x614776;
const ACCENT: u32 = 0xDCC1FF;
const TEXT: u32 = 0xE3D1EF;
const MUTED: u32 = 0xB09AC9;
const DANGER: u32 = 0xFF9DAE;

const CARD_MIN_WIDTH: f32 = 250.;
const CARD_HEIGHT: f32 = 272.;
const GAP: f32 = 18.;
const THUMB_LIMIT: usize = 64;

// Sort options shown in the header
const BROWSE_SORTS: [(&str, &str); 6] = [
    ("Most downloaded", "Generic_MostDownloaded"),
    ("Most liked", "Generic_MostLiked"),
    ("Most viewed", "Generic_MostViewed"),
    ("Newest", "Generic_Newest"),
    ("Recently updated", "Generic_LatestUpdated"),
    ("Name, A to Z", "Generic_Alphabetically"),
];
const LIBRARY_SORTS: [&str; 6] = [
    "Recently installed",
    "Recently played",
    "Name, A to Z",
    "Name, Z to A",
    "Largest on disk",
    "Most downloaded",
];

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Browse,
    Installed,
}

struct Job {
    info: ModInfo,
    progress: Arc<Progress>,
    error: Option<SharedString>,
}

enum Modal {
    Files { id: u64, files: Vec<RemoteFile> },
    Programs { id: u64, found: Vec<Program> },
    WineMissing { id: u64 },
    Uninstall { id: u64 },
    Crash { report: CrashReport },
}

#[derive(Default)]
struct Thumbs {
    ready: HashMap<u64, (Arc<RenderImage>, u64)>,
    pending: HashSet<u64>,
    failed: HashSet<u64>,
    clock: u64,
}

pub struct Launcher {
    store: Store,
    runtime: Arc<Runtime>,
    game_active: Arc<AtomicBool>,
    client: GameBananaClient,
    focus: FocusHandle,
    search: Entity<TextInput>,
    wine_path: Entity<TextInput>,
    query: String,
    search_generation: u64,
    logo: Arc<Image>,

    tab: Tab,
    browse_sort: usize,
    library_sort: usize,
    sort_open: bool,

    mods: Vec<ModInfo>,
    without_files: HashSet<u64>,
    page: u32,
    complete: bool,
    loading: bool,
    load_error: Option<SharedString>,
    generation: u64,
    loaded_query: String,

    installed: Vec<Installed>,
    jobs: BTreeMap<u64, Job>,
    running: HashMap<u64, Option<oneshot::Sender<()>>>,
    download_slots: Arc<Semaphore>,
    image_slots: Arc<Semaphore>,
    ticking: bool,

    thumbs: Thumbs,
    scroll: UniformListScrollHandle,
    shown: Vec<u64>,
    modals: VecDeque<Modal>,
    toast: Option<(u64, SharedString)>,
    toast_count: u64,
}

// Shared UI elements and formatters
fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}

fn spinner(id: u64, size: f32, color: u32) -> impl IntoElement {
    icon("spinner", size, color).with_animation(
        ("spinner", id),
        Animation::new(Duration::from_millis(900)).repeat(),
        |svg, t| svg.with_transformation(Transformation::rotate(percentage(t))),
    )
}

fn ease(millis: u64) -> Animation {
    Animation::new(Duration::from_millis(millis)).with_easing(ease_out_quint())
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Primary,
    Quiet,
    Danger,
}

fn button(id: impl Into<ElementId>, look: Look) -> Stateful<Div> {
    let (fill, text, hover) = match look {
        Look::Primary => (ACCENT, WELL, 0xEBDCFF),
        Look::Quiet => (SLOT, TEXT, 0x46335A),
        Look::Danger => (0x4A2036, DANGER, 0x62283F),
    };
    div()
        .id(id)
        .h(px(36.))
        .px_3()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(8.))
        .bg(rgb(fill))
        .text_color(rgb(text))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover)))
        .active(|s| s.opacity(0.8))
}

fn compact(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn bytes(n: u64) -> String {
    match n {
        0..1_000_000 => format!("{:.0} KB", n as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.2} GB", n as f64 / 1e9),
    }
}

fn choice(id: usize, title: String, detail: String, highlight: bool) -> Stateful<Div> {
    div()
        .id(("choice", id))
        .p_3()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(if highlight { ACCENT } else { LINE }))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(SLOT)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(detail),
                ),
        )
        .when(highlight, |d| d.child(icon("check", 16., ACCENT)))
}

/// Opens the launcher window
pub fn open_launcher(
    store: Store,
    runtime: Arc<Runtime>,
    game_active: Arc<AtomicBool>,
    report: Option<CrashReport>,
    cx: &mut App,
) -> Task<Result<WindowHandle<Launcher>>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.), px(720.)),
            cx,
        ))),
        window_min_size: Some(size(px(440.), px(520.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Funkin Launcher".into()),
            ..Default::default()
        }),
        app_id: Some("dev.evvsk.funkinlauncher".into()),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| Launcher::new(store, runtime, game_active, report, window, cx))
    })
}

// Launcher setup and background task helpers
impl Launcher {
    pub fn new(
        store: Store,
        runtime: Arc<Runtime>,
        game_active: Arc<AtomicBool>,
        report: Option<CrashReport>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new("Search mods...", cx));
        let wine_value = store
            .setting("wine_path")
            .or_else(|| std::env::var("FUNKIN_WINE").ok())
            .unwrap_or_default();
        let wine_path = cx.new(|cx| {
            TextInput::with_id("wine-path-input", "Wine executable path", wine_value, cx)
        });
        cx.subscribe(&search, |this, _, Changed(text), cx| {
            this.searched(text.clone(), cx)
        })
        .detach();
        let index = |key: &str| {
            store
                .setting(key)
                .and_then(|v| v.parse().ok())
                .filter(|i| *i < 6)
                .unwrap_or(0)
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let installed = store.installed().unwrap_or_else(|error| {
            tracing::error!(%error, "could not read the library");
            Vec::new()
        });
        let mut this = Self {
            browse_sort: index("browse_sort"),
            library_sort: index("library_sort"),
            store,
            runtime,
            game_active,
            client: GameBananaClient::new(),
            focus,
            search,
            wine_path,
            query: String::new(),
            search_generation: 0,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/logo.png").to_vec(),
            )),
            tab: Tab::Browse,
            sort_open: false,
            mods: Vec::new(),
            without_files: HashSet::new(),
            page: 0,
            complete: false,
            loading: false,
            load_error: None,
            generation: 0,
            loaded_query: String::new(),
            installed,
            jobs: BTreeMap::new(),
            running: store::read_live_pids().into_iter().map(|(id, _)| (id, None)).collect(),
            download_slots: Arc::new(Semaphore::new(2)),
            image_slots: Arc::new(Semaphore::new(6)),
            ticking: false,
            thumbs: Thumbs::default(),
            scroll: UniformListScrollHandle::new(),
            shown: Vec::new(),
            modals: report
                .or_else(game::take_launcher_crash)
                .map(|report| Modal::Crash { report })
                .into_iter()
                .collect(),
            toast: None,
            toast_count: 0,
        };
        this.reload(cx);
        this
    }

    fn task<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Context<Self>) + 'static,
    ) {
        let handle = self.runtime.spawn(work);
        cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("background task failed: {e}")));
            let _ = this.update(cx, |this, cx| {
                done(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn after(
        &self,
        delay: Duration,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, done);
        })
        .detach();
    }

    fn notify_user(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_count += 1;
        let id = self.toast_count;
        self.toast = Some((id, message.into()));
        self.after(Duration::from_secs(5), cx, move |this, cx| {
            if this.toast.as_ref().is_some_and(|t| t.0 == id) {
                this.toast = None;
                cx.notify();
            }
        });
        cx.notify();
    }
}

// UI behavior split by feature
mod browse;
mod library;
mod thumbnails;
mod views;

// Prefer files that match the current platform
fn suits_platform(file: &RemoteFile) -> u8 {
    platform_rank(
        file.name.as_deref().unwrap_or_default(),
        std::env::consts::OS,
    )
}

fn platform_rank(name: &str, os: &str) -> u8 {
    let name = name.to_ascii_lowercase();
    let linux = name.contains("linux");
    let mac = name.contains("macos")
        || name.contains("_mac")
        || name.contains("-mac")
        || name.contains("osx");
    let windows = name.contains("windows") || name.contains("win64") || name.contains("win32");
    let native = match os {
        "linux" => linux,
        "macos" => mac,
        _ => windows,
    };
    match () {
        _ if native => 3,
        _ if !linux && !mac && !windows => 2,
        _ if windows => 1,
        _ => 0,
    }
}

// Top-level window rendering
impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let header = self.header(width, cx);
        let body = self.body(width, cx);
        let view = self.generation as usize * 100
            + self.library_sort * 2
            + (self.tab == Tab::Installed) as usize;
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .font_family("Inter")
            .text_size(px(14.))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().child(body).with_animation(
                        ("view", view),
                        ease(260),
                        |view, t| view.opacity(t),
                    )),
            )
            .when(self.sort_open, |root| root.child(self.sort_menu(width, cx)))
            .children(self.toast.clone().map(|(id, message)| {
                div()
                    .absolute()
                    .w_full()
                    .px_4()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .max_w(px(520.))
                            .px_4()
                            .py_3()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(rgb(LINE_STRONG))
                            .bg(rgb(HEADER))
                            .shadow_lg()
                            .child(message),
                    )
                    .with_animation(("toast", id), ease(240), |toast, t| {
                        toast.opacity(t).bottom(px(24. * t - 4.))
                    })
            }))
            .children(self.modal(cx))
    }
}

// Platform selection tests
#[cfg(test)]
mod tests {
    use super::platform_rank;

    #[test]
    fn native_files_come_first() {
        let linux = |name| platform_rank(name, "linux");
        assert!(linux("mod_linux.zip") > linux("mod.zip"));
        assert!(linux("mod.zip") > linux("mod_windows.zip"));
        assert!(linux("mod_windows.zip") > linux("mod_mac.zip"));
        assert_eq!(platform_rank("machine-gun.zip", "windows"), 2);
    }
}
