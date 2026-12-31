use gpui::*;
use std::ops::Range;

// Input change event and editable state
pub struct Changed(pub String);

pub struct TextInput {
    id: &'static str,
    pub focus: FocusHandle,
    text: String,
    selection: Range<usize>,
    marked: Option<Range<usize>>,
    placeholder: &'static str,
    line: Option<ShapedLine>,
    scroll: Pixels,
}

impl EventEmitter<Changed> for TextInput {}

impl TextInput {
    // Construction and text editing
    pub fn new(placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self::with_id("text-input", placeholder, String::new(), cx)
    }

    pub fn with_id(
        id: &'static str,
        placeholder: &'static str,
        text: String,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id,
            focus: cx.focus_handle(),
            selection: text.len()..text.len(),
            text,
            marked: None,
            placeholder,
            line: None,
            scroll: px(0.),
        }
    }

    pub fn value(&self) -> &str {
        &self.text
    }

    fn replace(&mut self, range: Range<usize>, new: &str, cx: &mut Context<Self>) {
        let new = new.replace(['\n', '\r'], " ");
        self.text.replace_range(range.clone(), &new);
        let cursor = range.start + new.len();
        self.selection = cursor..cursor;
        cx.emit(Changed(self.text.clone()));
        cx.notify();
    }

    fn previous(&self, from: usize) -> usize {
        self.text[..from]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self, from: usize) -> usize {
        from + self.text[from..].chars().next().map_or(0, char::len_utf8)
    }

    fn move_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selection = at..at;
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let command = event.keystroke.modifiers.secondary(cx);
        let Range { start, end } = self.selection.clone();
        match event.keystroke.key.as_str() {
            "backspace" if start != end => self.replace(start..end, "", cx),
            "backspace" if command => self.replace(0..start, "", cx),
            "backspace" => self.replace(self.previous(start)..start, "", cx),
            "delete" if start != end => self.replace(start..end, "", cx),
            "delete" => self.replace(start..self.next(start), "", cx),
            "left" if start != end => self.move_to(start, cx),
            "left" => self.move_to(self.previous(start), cx),
            "right" if start != end => self.move_to(end, cx),
            "right" => self.move_to(self.next(end), cx),
            "home" => self.move_to(0, cx),
            "end" => self.move_to(self.text.len(), cx),
            "a" if command => {
                self.selection = 0..self.text.len();
                cx.notify();
            }
            "c" | "x" if command && start != end => {
                let chosen = self.text[start..end].to_owned();
                cx.write_to_clipboard(ClipboardItem::new_string(chosen));
                if event.keystroke.key == "x" {
                    self.replace(start..end, "", cx);
                }
            }
            "v" if command => {
                if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(start..end, &pasted, cx);
                }
            }
            "escape" if !self.text.is_empty() => self.replace(0..self.text.len(), "", cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn byte_offset(&self, offset: usize) -> usize {
        let mut units = 0;
        for (index, c) in self.text.char_indices() {
            if units >= offset {
                return index;
            }
            units += c.len_utf16();
        }
        self.text.len()
    }

    fn utf16_offset(&self, offset: usize) -> usize {
        self.text[..offset].encode_utf16().count()
    }

    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|r| self.byte_offset(r.start)..self.byte_offset(r.end))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone())
    }
}

// Platform text input integration
impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.text[self.byte_offset(range.start)..self.byte_offset(range.end)].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16_offset(self.selection.start)..self.utf16_offset(self.selection.end),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.marked.as_ref()?;
        Some(self.utf16_offset(marked.start)..self.utf16_offset(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.target(range);
        self.marked = None;
        self.replace(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.target(range);
        let start = range.start;
        self.replace(range, text, cx);
        self.marked = (!text.is_empty()).then_some(start..self.selection.end);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        let x = |utf16| {
            bounds.left() - self.scroll + line.x_for_index(self.byte_offset(utf16).min(line.len()))
        };
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

// Input field rendering
impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let focused = self.focus.is_focused(window);
        div()
            .id(self.id)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .cursor(CursorStyle::IBeam)
            .h(px(20.))
            .w_full()
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let input = entity.read(cx);
                        let focus = input.focus.clone();
                        let empty = input.text.is_empty();
                        let text: SharedString = if empty {
                            input.placeholder.into()
                        } else {
                            input.text.clone().into()
                        };
                        let selection = input.selection.clone();
                        let run = TextRun {
                            len: text.len(),
                            font: window.text_style().font(),
                            color: rgb(if empty { 0xB09AC9 } else { 0xffffff }).into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = window.text_system().shape_line(text, px(14.), &[run], None);
                        let caret = if empty {
                            px(0.)
                        } else {
                            line.x_for_index(selection.end)
                        };
                        let scroll = (caret - bounds.size.width + px(2.)).max(px(0.));
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        let left = bounds.left() - scroll;
                        if focused && !selection.is_empty() {
                            let from = left + line.x_for_index(selection.start);
                            window.paint_quad(fill(
                                Bounds::from_corners(
                                    point(from, bounds.top()),
                                    point(left + caret, bounds.bottom()),
                                ),
                                rgba(0xdcc1ff55),
                            ));
                        }
                        let origin = point(left, bounds.top());
                        if let Err(error) =
                            line.paint(origin, px(20.), TextAlign::Left, None, window, cx)
                        {
                            tracing::warn!(%error, "could not paint text");
                        }
                        if focused && selection.is_empty() {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(left + caret, bounds.top() + px(2.)),
                                    size(px(1.5), px(16.)),
                                ),
                                rgb(0xdcc1ff),
                            ));
                        }
                        entity.update(cx, |input, _| {
                            input.line = Some(line);
                            input.scroll = scroll;
                        });
                    },
                )
                .size_full(),
            )
    }
}
