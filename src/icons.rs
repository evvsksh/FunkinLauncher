use anyhow::Result;
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let (view, width, body) = match path {
            "eye" => (
                "49 288 16 16",
                1.13,
                r#"<path d="M50.4 296s2.4-4.33 6.6-4.33 6.6 4.33 6.6 4.33-2.4 4.33-6.6 4.33S50.4 296 50.4 296z"/><circle cx="57" cy="296" r="1.8"/>"#,
            ),
            "heart" => (
                "130 287.5 16 16",
                1.13,
                r#"<path d="M143.87 293.8c0 2.93-5.87 6.47-5.87 6.47s-5.87-3.54-5.87-6.47c0-.7.23-1.39.68-1.94.44-.55 1.06-.93 1.74-1.07.69-.15 1.41-.06 2.04.26.62.32 1.13.84 1.41 1.48.29-.64.79-1.16 1.41-1.48.63-.32 1.35-.41 2.04-.26.69.15 1.3.52 1.74 1.07.44.55.68 1.24.68 1.94z"/>"#,
            ),
            "download" => (
                "201 287.7 16 16",
                1.13,
                r#"<path d="M209 290v7.33m2.67-2.66L209 297.33l-2.67-2.66M203.67 298v2.67c0 .36.3.66.66.66h9.34c.36 0 .66-.3.66-.66V298"/>"#,
            ),
            "search" => (
                "1015 27 16 16",
                1.35,
                r#"<circle cx="1022.1" cy="34.1" r="4.72"/><path d="M1026 38l3 3"/>"#,
            ),
            "sort" => (
                "952 27 14 16",
                1.35,
                r#"<path d="M953.7 30h7.8m-7.8 5h5.4m-5.4 5h3M964 30v10m2.3-2.5L964 40l-2.3-2.5"/>"#,
            ),
            "image" => (
                "157 149 42 36",
                2.0,
                r#"<rect x="157.25" y="151" width="40" height="32" rx="5"/><circle cx="169.25" cy="161" r="3"/><path d="M158.25 177l10-7 8 5 10-9 10 8"/>"#,
            ),
            "play" => ("0 0 16 16", 1.4, r#"<path d="M5 3.5l7.5 4.5L5 12.5z"/>"#),
            "stop" => (
                "0 0 16 16",
                1.4,
                r#"<rect x="4" y="4" width="8" height="8" rx="1.5"/>"#,
            ),
            "trash" => (
                "0 0 16 16",
                1.3,
                r#"<path d="M2.5 4h11M6 4V2.5h4V4m-6 0l.6 9.5h6.8L12 4M6.5 6.5v4.5m3-4.5v4.5"/>"#,
            ),
            "folder" => ("0 0 16 16", 1.3, r#"<path d="M2 4.5v8h12V6H8L6.5 4z"/>"#),
            "chip" => (
                "0 0 16 16",
                1.3,
                r#"<path d="M2 5h7m3 0h2M2 11h2m3 0h7"/><circle cx="10.5" cy="5" r="1.6"/><circle cx="5.5" cy="11" r="1.6"/>"#,
            ),
            "close" => ("0 0 16 16", 1.5, r#"<path d="M4 4l8 8m0-8l-8 8"/>"#),
            "check" => ("0 0 16 16", 1.6, r#"<path d="M3 8.5l3.5 3.5L13 4.5"/>"#),
            "alert" => (
                "0 0 16 16",
                1.3,
                r#"<path d="M8 2l6.5 11.5h-13zM8 6.5v3m0 2v.1"/>"#,
            ),
            "spinner" => ("0 0 16 16", 1.8, r#"<path d="M8 2a6 6 0 1 1-6 6"/>"#),
            _ => return Ok(None),
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" fill="none" stroke="black" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
