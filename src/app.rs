//! The board UI. Everything is reachable from the keyboard; the mouse is optional.

use crate::macos;
use crate::model::{Column, Data, Pos};
use crate::store;
use crate::system::{modifiers_symbol, Shared, SharedState, System};
use crate::theme::{self, accent, bold, mix, ACCENTS, BG, BORDER, CARD, TEXT, TEXT_DIM};
use egui::{
    Align, Align2, CentralPanel, Color32, Context, Event, Frame, Id, Key, Label, Layout, Margin,
    Modal, RichText, ScrollArea, Sense, Stroke, TextEdit, TextStyle, Ui, ViewportCommand,
};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// input

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Md {
    shift: bool,
    alt: bool,
    cmd: bool,
    ctrl: bool,
}

impl Md {
    const NONE: Md = Md { shift: false, alt: false, cmd: false, ctrl: false };
    const SHIFT: Md = Md { shift: true, alt: false, cmd: false, ctrl: false };
    const ALT: Md = Md { shift: false, alt: true, cmd: false, ctrl: false };
    const CMD: Md = Md { shift: false, alt: false, cmd: true, ctrl: false };
}

#[derive(Clone, Debug)]
enum Input {
    Key(Key, Md),
    Text(String),
}

fn gather(ctx: &Context) -> Vec<Input> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Key { key, pressed: true, modifiers, .. } => Some(Input::Key(
                    *key,
                    Md {
                        shift: modifiers.shift,
                        alt: modifiers.alt,
                        cmd: modifiers.mac_cmd || modifiers.command && !modifiers.ctrl,
                        ctrl: modifiers.ctrl,
                    },
                )),
                Event::Text(t) => Some(Input::Text(t.clone())),
                _ => None,
            })
            .collect()
    })
}

/// Remove key/text events so widgets drawn this frame don't see them.
fn swallow(ctx: &Context, pred: impl Fn(&Event) -> bool) {
    ctx.input_mut(|i| i.events.retain(|e| !pred(e)));
}

fn swallow_all(ctx: &Context) {
    swallow(ctx, |e| matches!(e, Event::Key { .. } | Event::Text(_)));
}

fn digit(k: Key) -> Option<usize> {
    Some(match k {
        Key::Num1 => 0,
        Key::Num2 => 1,
        Key::Num3 => 2,
        Key::Num4 => 3,
        Key::Num5 => 4,
        Key::Num6 => 5,
        Key::Num7 => 6,
        Key::Num8 => 7,
        Key::Num9 => 8,
        _ => return None,
    })
}

fn text_digit(t: &str) -> Option<usize> {
    match t.parse::<usize>() {
        Ok(n) if (1..=9).contains(&n) => Some(n - 1),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// modes

struct Editor {
    /// None = new card.
    target: Option<Pos>,
    title: String,
    desc: String,
    focus: bool,
}

struct SpacesDlg {
    sel: usize,
    rename: Option<String>,
    focus: bool,
    confirm_delete: bool,
}

enum Mode {
    Board,
    Edit(Editor),
    ConfirmDelete(Pos),
    MoveToSpace { sel: usize },
    Spaces(SpacesDlg),
    Archive { sel: usize },
    Help,
}

// ---------------------------------------------------------------------------

pub struct App {
    data: Data,
    undo: Vec<Data>,
    dirty: bool,
    shared: Shared,
    system: Option<System>,
    space: usize,
    col: Column,
    sel: [usize; 3],
    scroll_to_sel: bool,
    mode: Mode,
    first_frame: bool,
    start_hidden: bool,
    /// eframe reveals the window only after the first frames; hide after that.
    hide_countdown: u8,
    was_focused: bool,
    tray_names: Vec<String>,
    toast: Option<(String, f64)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        theme::install(&cc.egui_ctx);
        let data = store::load();
        cc.egui_ctx.set_zoom_factor(data.settings.zoom);
        // ⌘0 is ours (archive); zoom is handled in board_key.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        crate::backup::spawn();
        let shared: Shared = Arc::new(Mutex::new(SharedState::default()));
        let names = names(&data);
        let system = System::new(&cc.egui_ctx, shared.clone(), &data.settings.hotkey_modifiers, &names);
        App {
            data,
            undo: vec![],
            dirty: false,
            shared,
            system: Some(system),
            space: 0,
            col: Column::Todo,
            sel: [0; 3],
            scroll_to_sel: true,
            mode: Mode::Board,
            first_frame: true,
            start_hidden,
            hide_countdown: if start_hidden { 4 } else { 0 },
            was_focused: false,
            tray_names: names,
            toast: None,
        }
    }

    // ---- helpers ----------------------------------------------------------

    fn len(&self, c: Column) -> usize {
        self.data.spaces[self.space].col(c).len()
    }

    fn cur(&self) -> Option<Pos> {
        let n = self.len(self.col);
        (n > 0).then(|| Pos {
            space: self.space,
            col: self.col,
            idx: self.sel[self.col.index()].min(n - 1),
        })
    }

    fn select(&mut self, p: Pos) {
        if p.space != self.space {
            self.space = p.space;
            self.sel = [0; 3];
        }
        self.col = p.col;
        self.sel[p.col.index()] = p.idx;
        self.scroll_to_sel = true;
    }

    /// Run a mutation with undo snapshot + save.
    fn mutate<R>(&mut self, f: impl FnOnce(&mut Data) -> R) -> R {
        let before = self.data.clone();
        let r = f(&mut self.data);
        if self.data != before {
            self.undo.push(before);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.dirty = true;
        }
        r
    }

    fn toast(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.toast = Some((msg.into(), ctx.input(|i| i.time) + 2.5));
    }

    fn switch_space(&mut self, i: usize) {
        if i < self.data.spaces.len() && i != self.space {
            self.space = i;
            self.sel = [0; 3];
            self.col = Column::Todo;
            self.scroll_to_sel = true;
        }
    }

    fn quit(&mut self) {
        if self.dirty {
            let _ = store::save(&self.data);
        }
        std::process::exit(0);
    }

    // ---- board keys -------------------------------------------------------

    fn board_input(&mut self, ctx: &Context, inputs: Vec<Input>) {
        for inp in inputs {
            match inp {
                Input::Key(k, m) => self.board_key(ctx, k, m),
                Input::Text(t) => self.board_text(ctx, &t),
            }
            if !matches!(self.mode, Mode::Board) {
                break;
            }
        }
    }

    fn board_key(&mut self, ctx: &Context, k: Key, m: Md) {
        use Key::*;
        match (k, m) {
            (ArrowLeft, Md::NONE) => self.focus_col(-1),
            (ArrowRight, Md::NONE) => self.focus_col(1),
            (ArrowUp, Md::NONE) => self.move_sel(-1),
            (ArrowDown, Md::NONE) => self.move_sel(1),
            (Home, _) => self.move_sel(-10_000),
            (End, _) => self.move_sel(10_000),
            (ArrowLeft, Md::SHIFT) => self.shift_card(-1),
            (ArrowRight, Md::SHIFT) => self.shift_card(1),
            (ArrowUp, Md::SHIFT | Md::ALT) => self.reorder(-1),
            (ArrowDown, Md::SHIFT | Md::ALT) => self.reorder(1),
            (Enter, Md::NONE) => match self.cur() {
                Some(p) => self.open_editor(Some(p)),
                None => self.open_editor(None),
            },
            (Backspace | Delete, Md::NONE) => {
                if let Some(p) = self.cur() {
                    self.mode = Mode::ConfirmDelete(p);
                }
            }
            (Escape, _) | (W, Md::CMD) => macos::hide(),
            (Tab, Md::NONE) => self.switch_space((self.space + 1) % self.data.spaces.len()),
            (Tab, Md::SHIFT) => {
                let n = self.data.spaces.len();
                self.switch_space((self.space + n - 1) % n)
            }
            (Z, Md::CMD) => self.undo(ctx),
            (N, Md::CMD) => self.new_space(),
            (Comma, Md::CMD) => {
                self.mode = Mode::Spaces(SpacesDlg {
                    sel: self.space,
                    rename: None,
                    focus: false,
                    confirm_delete: false,
                })
            }
            (Q, Md::CMD) => self.quit(),
            (Num0, Md::CMD) => self.mode = Mode::Archive { sel: 0 },
            (F, m) if m.ctrl && !m.cmd && !m.alt => {
                let f = !self.data.settings.filled;
                self.data.settings.filled = f;
                self.dirty = true;
                macos::set_filled(f);
            }
            (Plus | Equals, _) if m.cmd => self.zoom(ctx, 1.1),
            (Minus, _) if m.cmd => self.zoom(ctx, 1.0 / 1.1),
            (k, Md::CMD) => {
                if let Some(i) = digit(k) {
                    self.switch_space(i)
                }
            }
            _ => {}
        }
    }

    fn board_text(&mut self, ctx: &Context, t: &str) {
        match t.to_lowercase().as_str() {
            "n" => self.open_editor(None),
            "e" => {
                if let Some(p) = self.cur() {
                    self.open_editor(Some(p))
                }
            }
            "h" => self.focus_col(-1),
            "l" => self.focus_col(1),
            "k" => self.move_sel(-1),
            "j" => self.move_sel(1),
            "b" => self.card_to(Column::Blocked),
            "t" => self.card_to(Column::Todo),
            "p" => self.card_to(Column::InProgress),
            "d" => {
                if let Some(p) = self.cur() {
                    let title = self.data.card(p).map(|c| c.title.clone()).unwrap_or_default();
                    self.mutate(|d| d.archive_card(p));
                    self.toast(ctx, format!("Zrobione ✔  {title}   (⌘Z cofa)"));
                }
            }
            "m" => {
                if self.cur().is_some() && self.data.spaces.len() > 1 {
                    let sel = if self.space == 0 { 1 } else { 0 };
                    self.mode = Mode::MoveToSpace { sel };
                } else if self.data.spaces.len() <= 1 {
                    self.toast(ctx, "Jest tylko jedna przestrzeń (⌘N dodaje nową)");
                }
            }
            "a" => self.mode = Mode::Archive { sel: 0 },
            "?" => self.mode = Mode::Help,
            _ => {}
        }
    }

    fn zoom(&mut self, ctx: &Context, f: f32) {
        ctx.set_zoom_factor((ctx.zoom_factor() * f).clamp(0.6, 2.5));
    }

    fn focus_col(&mut self, d: isize) {
        let i = (self.col.index() as isize + d).clamp(0, 2) as usize;
        self.col = Column::from_index(i);
        self.scroll_to_sel = true;
    }

    fn move_sel(&mut self, d: isize) {
        let n = self.len(self.col);
        if n == 0 {
            return;
        }
        let i = self.sel[self.col.index()].min(n - 1) as isize + d;
        self.sel[self.col.index()] = i.clamp(0, n as isize - 1) as usize;
        self.scroll_to_sel = true;
    }

    fn shift_card(&mut self, d: isize) {
        let Some(p) = self.cur() else { return };
        let to = (p.col.index() as isize + d).clamp(0, 2) as usize;
        self.card_to(Column::from_index(to));
    }

    fn card_to(&mut self, c: Column) {
        let Some(p) = self.cur() else { return };
        if let Some(np) = self.mutate(|d| d.move_to_column(p, c)) {
            self.select(np);
        }
    }

    fn reorder(&mut self, d: isize) {
        let Some(p) = self.cur() else { return };
        let np = self.mutate(|data| data.reorder(p, d));
        self.select(np);
    }

    fn undo(&mut self, ctx: &Context) {
        if let Some(prev) = self.undo.pop() {
            self.data = prev;
            self.dirty = true;
            self.space = self.space.min(self.data.spaces.len() - 1);
            self.toast(ctx, "Cofnięto");
        }
    }

    fn open_editor(&mut self, target: Option<Pos>) {
        let (title, desc) = target
            .and_then(|p| self.data.card(p))
            .map(|c| (c.title.clone(), c.description.clone()))
            .unwrap_or_default();
        self.mode = Mode::Edit(Editor { target, title, desc, focus: true });
    }

    fn new_space(&mut self) {
        let i = self.mutate(|d| d.add_space("Nowa przestrzeń".into()));
        self.mode = Mode::Spaces(SpacesDlg {
            sel: i,
            rename: Some(String::new()),
            focus: true,
            confirm_delete: false,
        });
    }

    // ---- frame ------------------------------------------------------------

    fn frame(&mut self, ctx: &Context) {
        if self.first_frame {
            self.first_frame = false;
            macos::set_accessory();
            macos::configure_windows();
            if self.data.settings.filled {
                macos::set_filled(true);
            }
            // Debug aid for screenshots: PAWEL_TODO_DEBUG_MODE=help|edit|new|spaces|archive|move
            match std::env::var("PAWEL_TODO_DEBUG_MODE").as_deref() {
                Ok("help") => self.mode = Mode::Help,
                Ok("edit") => self.open_editor(self.cur()),
                Ok("new") => self.open_editor(None),
                Ok("spaces") => self.board_key(ctx, Key::Comma, Md::CMD),
                Ok("archive") => self.mode = Mode::Archive { sel: 0 },
                Ok("move") => self.board_text(ctx, "m"),
                _ => {}
            }
            if !self.start_hidden {
                macos::show();
            }
        }
        if self.hide_countdown > 0 {
            self.hide_countdown -= 1;
            if self.hide_countdown == 0 {
                macos::configure_windows();
                macos::hide();
            } else {
                ctx.request_repaint();
            }
        }

        // Requests coming from global hotkeys / tray.
        let (open, quit) = {
            let mut s = self.shared.lock().unwrap();
            (s.open_space.take(), std::mem::take(&mut s.quit))
        };
        if quit {
            self.quit();
        }
        if let Some(i) = open {
            if i < self.data.spaces.len() {
                self.switch_space(i);
            } else {
                self.toast(
                    ctx,
                    format!("Nie ma przestrzeni nr {} — ⌘N dodaje nową", i + 1),
                );
            }
            macos::configure_windows();
        }

        // Window close button → just hide.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            macos::hide();
        }

        // Hide when the user clicks into another app.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if self.was_focused && !focused && self.data.settings.hide_on_blur {
            macos::hide();
        }
        self.was_focused = focused;

        // Keep zoom (⌘+ / ⌘−) persisted.
        let z = ctx.zoom_factor();
        if (z - self.data.settings.zoom).abs() > 0.001 {
            self.data.settings.zoom = z;
            self.dirty = true;
        }

        let accent_c = accent(self.data.spaces[self.space].color);
        theme::apply_accent(ctx, accent_c);

        self.handle_input(ctx);
        self.clamp();
        self.ui_board(ctx, accent_c);
        self.ui_modal(ctx, accent_c);
        self.ui_toast(ctx);

        self.shared.lock().unwrap().current_space = self.space;

        if self.dirty {
            self.dirty = false;
            if let Err(e) = store::save(&self.data) {
                self.toast(ctx, format!("Błąd zapisu: {e}"));
            }
        }
        let n = names(&self.data);
        if n != self.tray_names {
            if let Some(s) = &self.system {
                s.update_spaces(&n, &self.data.settings.hotkey_modifiers);
            }
            self.tray_names = n;
        }
    }

    fn clamp(&mut self) {
        self.space = self.space.min(self.data.spaces.len() - 1);
        for c in Column::ALL {
            let n = self.len(c);
            let s = &mut self.sel[c.index()];
            *s = (*s).min(n.saturating_sub(1));
        }
    }

    fn handle_input(&mut self, ctx: &Context) {
        let inputs = gather(ctx);
        match &mut self.mode {
            Mode::Board => {
                swallow_all(ctx);
                self.board_input(ctx, inputs);
            }
            Mode::Edit(_) => {
                let mut save = false;
                let mut cancel = false;
                for i in &inputs {
                    match i {
                        Input::Key(Key::Escape, _) => cancel = true,
                        Input::Key(Key::Enter, m) if m.cmd => save = true,
                        _ => {}
                    }
                }
                swallow(ctx, |e| {
                    matches!(e, Event::Key { key: Key::Escape, .. })
                        || matches!(e, Event::Key { key: Key::Enter, modifiers, .. } if modifiers.command)
                });
                if cancel {
                    self.mode = Mode::Board;
                } else if save {
                    self.save_editor();
                }
            }
            Mode::ConfirmDelete(p) => {
                let p = *p;
                swallow_all(ctx);
                for i in inputs {
                    match i {
                        Input::Key(Key::Enter, _) => {
                            self.mutate(|d| d.delete_card(p));
                            self.toast(ctx, "Usunięto   (⌘Z cofa)");
                            self.mode = Mode::Board;
                        }
                        Input::Text(t) if matches!(t.as_str(), "y" | "t") => {
                            self.mutate(|d| d.delete_card(p));
                            self.toast(ctx, "Usunięto   (⌘Z cofa)");
                            self.mode = Mode::Board;
                        }
                        Input::Key(Key::Escape, _) => self.mode = Mode::Board,
                        Input::Text(t) if t == "n" => self.mode = Mode::Board,
                        _ => {}
                    }
                }
            }
            Mode::MoveToSpace { sel } => {
                let mut sel_v = *sel;
                swallow_all(ctx);
                let n = self.data.spaces.len();
                let mut target = None;
                let mut close = false;
                for i in inputs {
                    match i {
                        Input::Key(Key::ArrowUp, _) => sel_v = sel_v.saturating_sub(1),
                        Input::Key(Key::ArrowDown, _) => sel_v = (sel_v + 1).min(n - 1),
                        Input::Key(Key::Enter, _) => target = Some(sel_v),
                        Input::Key(Key::Escape, _) => close = true,
                        Input::Text(t) => {
                            if let Some(d) = text_digit(&t) {
                                target = Some(d)
                            }
                        }
                        _ => {}
                    }
                }
                self.mode = Mode::MoveToSpace { sel: sel_v };
                if let Some(t) = target {
                    if let Some(p) = self.cur() {
                        if t < n && t != self.space {
                            let name = self.data.spaces[t].name.clone();
                            self.mutate(|d| d.move_to_space(p, t));
                            self.toast(ctx, format!("Przeniesiono do: {name}"));
                        }
                    }
                    close = true;
                }
                if close {
                    self.mode = Mode::Board;
                }
            }
            Mode::Archive { sel } => {
                let mut sel_v = *sel;
                swallow_all(ctx);
                let list = self.data.archive_newest_first();
                let cur_space = self.space;
                let mut close = false;
                for i in inputs {
                    match i {
                        Input::Key(Key::ArrowUp, _) => sel_v = sel_v.saturating_sub(1),
                        Input::Key(Key::ArrowDown, _) => {
                            sel_v = (sel_v + 1).min(list.len().saturating_sub(1))
                        }
                        Input::Key(Key::Escape, _) => close = true,
                        Input::Text(t) if t == "a" => close = true,
                        Input::Key(Key::Num0, m) if m.cmd => close = true,
                        Input::Key(Key::Enter, _) => {
                            if let Some(&ai) = list.get(sel_v) {
                                if let Some(p) = self.mutate(|d| d.restore(ai, cur_space)) {
                                    self.select(p);
                                    self.toast(ctx, "Przywrócono do Todo");
                                }
                                close = true;
                            }
                        }
                        Input::Text(t) if t == "r" => {
                            if let Some(&ai) = list.get(sel_v) {
                                if let Some(p) = self.mutate(|d| d.restore(ai, cur_space)) {
                                    self.select(p);
                                    self.toast(ctx, "Przywrócono do Todo");
                                }
                                close = true;
                            }
                        }
                        Input::Key(Key::Backspace | Key::Delete, _) => {
                            if let Some(&ai) = list.get(sel_v) {
                                self.mutate(|d| d.archive.remove(ai));
                                self.toast(ctx, "Usunięto z archiwum   (⌘Z cofa)");
                                close = false;
                            }
                        }
                        _ => {}
                    }
                    if close {
                        break;
                    }
                }
                if close {
                    self.mode = Mode::Board;
                } else if let Mode::Archive { sel } = &mut self.mode {
                    *sel = sel_v;
                }
            }
            Mode::Help => {
                swallow_all(ctx);
                if !inputs.is_empty() {
                    self.mode = Mode::Board;
                }
            }
            Mode::Spaces(_) => self.spaces_input(ctx, inputs),
        }
    }

    fn save_editor(&mut self) {
        let Mode::Edit(ed) = std::mem::replace(&mut self.mode, Mode::Board) else {
            return;
        };
        let title = ed.title.trim().to_string();
        let desc = ed.desc.trim_end().to_string();
        if title.is_empty() {
            return;
        }
        match ed.target {
            Some(p) => {
                self.mutate(|d| d.edit_card(p, title, desc));
            }
            None => {
                let space = self.space;
                if let Some(p) = self.mutate(|d| d.add_card(space, title, desc)) {
                    self.select(p);
                }
            }
        }
    }

    fn spaces_input(&mut self, ctx: &Context, inputs: Vec<Input>) {
        let Mode::Spaces(dlg) = &mut self.mode else { return };
        let n = self.data.spaces.len();

        if dlg.rename.is_some() {
            // Text field active: only Esc is ours. Enter is handled by the widget.
            if inputs.iter().any(|i| matches!(i, Input::Key(Key::Escape, _))) {
                dlg.rename = None;
                swallow(ctx, |e| matches!(e, Event::Key { key: Key::Escape, .. }));
            }
            return;
        }
        swallow_all(ctx);

        if dlg.confirm_delete {
            let sel = dlg.sel;
            for i in inputs {
                match i {
                    Input::Key(Key::Enter, _) => {
                        self.mutate(|d| d.delete_space(sel));
                        if let Mode::Spaces(dlg) = &mut self.mode {
                            dlg.confirm_delete = false;
                            dlg.sel = sel.min(self.data.spaces.len() - 1);
                        }
                        self.space = self.space.min(self.data.spaces.len() - 1);
                        return;
                    }
                    Input::Text(t) if matches!(t.as_str(), "y" | "t") => {
                        self.mutate(|d| d.delete_space(sel));
                        if let Mode::Spaces(dlg) = &mut self.mode {
                            dlg.confirm_delete = false;
                            dlg.sel = sel.min(self.data.spaces.len() - 1);
                        }
                        self.space = self.space.min(self.data.spaces.len() - 1);
                        return;
                    }
                    Input::Key(Key::Escape, _) | Input::Text(_) => {
                        dlg.confirm_delete = false;
                        return;
                    }
                    _ => {}
                }
            }
            return;
        }

        let mut sel = dlg.sel;
        let mut close = false;
        let mut action: Option<&'static str> = None;
        for i in inputs {
            match i {
                Input::Key(Key::ArrowUp, Md::NONE) => sel = sel.saturating_sub(1),
                Input::Key(Key::ArrowDown, Md::NONE) => sel = (sel + 1).min(n - 1),
                Input::Key(Key::ArrowUp, Md::SHIFT | Md::ALT) => action = Some("up"),
                Input::Key(Key::ArrowDown, Md::SHIFT | Md::ALT) => action = Some("down"),
                Input::Key(Key::ArrowRight, _) => action = Some("color+"),
                Input::Key(Key::ArrowLeft, _) => action = Some("color-"),
                Input::Key(Key::Enter, _) => action = Some("rename"),
                Input::Key(Key::N, Md::CMD) => action = Some("new"),
                Input::Key(Key::Backspace | Key::Delete, _) => action = Some("delete"),
                Input::Key(Key::Escape, _) => close = true,
                Input::Key(Key::Comma, Md::CMD) => close = true,
                Input::Text(t) => match t.as_str() {
                    "c" => action = Some("color+"),
                    "r" | "e" => action = Some("rename"),
                    "n" => action = Some("new"),
                    "k" => sel = sel.saturating_sub(1),
                    "j" => sel = (sel + 1).min(n - 1),
                    _ => {}
                },
                _ => {}
            }
            if action.is_some() || close {
                break;
            }
        }
        if let Mode::Spaces(dlg) = &mut self.mode {
            dlg.sel = sel;
        }
        match action {
            Some("up") | Some("down") => {
                let d = if action == Some("up") { -1 } else { 1 };
                let cur_id = self.data.spaces[self.space].id;
                let ns = self.mutate(|data| data.move_space(sel, d));
                self.space = self.data.spaces.iter().position(|s| s.id == cur_id).unwrap_or(0);
                if let Mode::Spaces(dlg) = &mut self.mode {
                    dlg.sel = ns;
                }
            }
            Some("color+") | Some("color-") => {
                let k = ACCENTS.len();
                let d = if action == Some("color+") { 1 } else { k - 1 };
                self.mutate(|data| data.spaces[sel].color = (data.spaces[sel].color + d) % k);
            }
            Some("rename") => {
                let name = self.data.spaces[sel].name.clone();
                if let Mode::Spaces(dlg) = &mut self.mode {
                    dlg.rename = Some(name);
                    dlg.focus = true;
                }
            }
            Some("new") => self.new_space(),
            Some("delete") => {
                if n > 1 {
                    if let Mode::Spaces(dlg) = &mut self.mode {
                        dlg.confirm_delete = true;
                    }
                } else {
                    self.toast(ctx, "Ostatniej przestrzeni nie można usunąć");
                }
            }
            _ => {}
        }
        if close {
            self.switch_space(sel.min(self.data.spaces.len() - 1));
            self.mode = Mode::Board;
        }
    }

    // ---- drawing ----------------------------------------------------------

    fn ui_board(&mut self, ctx: &Context, ac: Color32) {
        let mut click: Option<(Column, usize, bool)> = None;
        let mut switch: Option<usize> = None;

        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin {
                left: 28,
                right: 28,
                top: 26,
                bottom: 12,
            }))
            .show(ctx, |ui| {
                // header
                ui.horizontal(|ui| {
                    let sp = &self.data.spaces[self.space];
                    ui.label(RichText::new(&sp.name).font(bold(34.0)).color(ac));
                    ui.add_space(24.0);
                    let sym = modifiers_symbol(&self.data.settings.hotkey_modifiers);
                    for (i, s) in self.data.spaces.iter().enumerate() {
                        let cur = i == self.space;
                        let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(
                            r.center(),
                            if cur { 6.0 } else { 4.5 },
                            if cur { accent(s.color) } else { mix(BG, accent(s.color), 0.6) },
                        );
                        let label = if i < 9 { format!("{} {}", i + 1, s.name) } else { s.name.clone() };
                        let rt = RichText::new(label)
                            .size(19.0)
                            .color(if cur { TEXT } else { TEXT_DIM });
                        if ui
                            .add(Label::new(rt).sense(Sense::click()))
                            .on_hover_text(format!("⌘{}  ·  globalnie {sym}{}", i + 1, i + 1))
                            .clicked()
                        {
                            switch = Some(i);
                        }
                        ui.add_space(10.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("?  pomoc").size(18.0).color(TEXT_DIM));
                    });
                });
                ui.add_space(10.0);

                let footer_h = 52.0;
                let h = (ui.available_height() - footer_h).max(100.0);
                let w = ui.available_width();
                ui.allocate_ui(egui::vec2(w, h), |ui| {
                    ui.columns(3, |cols| {
                        for (i, cu) in cols.iter_mut().enumerate() {
                            if let Some(c) = self.ui_column(cu, Column::from_index(i), ac, h) {
                                click = Some(c);
                            }
                        }
                    });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "n nowe   ↵ otwórz   ⇧←/→ przenieś   ⌥↑/↓ kolejność   d zrobione   m do innej przestrzeni   ? wszystkie skróty",
                        )
                        .size(18.0)
                        .color(TEXT_DIM),
                    );
                });
            });

        self.scroll_to_sel = false;
        if let Some(i) = switch {
            self.switch_space(i);
        }
        if let Some((c, i, dbl)) = click {
            if matches!(self.mode, Mode::Board) {
                self.col = c;
                self.sel[c.index()] = i;
                if dbl {
                    self.open_editor(self.cur());
                }
            }
        }
    }

    /// Returns (column, index, double_click) if a card was clicked.
    fn ui_column(&self, ui: &mut Ui, col: Column, ac: Color32, h: f32) -> Option<(Column, usize, bool)> {
        let focused = self.col == col;
        let cards = self.data.spaces[self.space].col(col);
        let fill = if focused { mix(BG, ac, 0.07) } else { mix(BG, CARD, 0.35) };
        let mut clicked = None;

        Frame::new()
            .fill(fill)
            .corner_radius(14)
            .inner_margin(Margin::same(14))
            .stroke(Stroke::new(1.0_f32, if focused { mix(BG, ac, 0.3) } else { mix(BG, BORDER, 0.6) }))
            .show(ui, |ui| {
                ui.set_min_height(h - 30.0);
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let dot = match col {
                        Column::Blocked => Color32::from_rgb(0xc9, 0x8f, 0x8f),
                        Column::Todo => TEXT_DIM,
                        Column::InProgress => ac,
                    };
                    let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 5.0, dot);
                    ui.label(
                        RichText::new(col.label().to_uppercase())
                            .font(bold(19.0))
                            .color(if focused { ac } else { TEXT_DIM }),
                    );
                    ui.label(RichText::new(cards.len().to_string()).size(19.0).color(TEXT_DIM));
                });
                ui.add_space(4.0);

                ScrollArea::vertical()
                    .id_salt(("col", self.space, col.index()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if cards.is_empty() {
                            ui.add_space(12.0);
                            let hint = if col == Column::Todo { "pusto — n dodaje zadanie" } else { "pusto" };
                            ui.label(RichText::new(hint).size(18.0).color(mix(TEXT_DIM, BG, 0.3)));
                        }
                        let sel = self.sel[col.index()];
                        for (i, card) in cards.iter().enumerate() {
                            let selected = focused && i == sel;
                            let frame = Frame::new()
                                .fill(if selected { mix(CARD, ac, 0.13) } else { CARD })
                                .stroke(if selected {
                                    Stroke::new(2.5_f32, ac)
                                } else {
                                    Stroke::new(1.0_f32, BORDER)
                                })
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(16, 12));
                            let resp = frame
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(Label::new(RichText::new(&card.title).size(23.0).color(TEXT)).wrap());
                                    if !card.description.is_empty() {
                                        ui.add(
                                            Label::new(
                                                RichText::new(preview(&card.description))
                                                    .size(18.0)
                                                    .color(TEXT_DIM),
                                            )
                                            .wrap(),
                                        );
                                    }
                                })
                                .response
                                .interact(Sense::click());
                            if resp.double_clicked() {
                                clicked = Some((col, i, true));
                            } else if resp.clicked() {
                                clicked = Some((col, i, false));
                            }
                            if selected && self.scroll_to_sel {
                                resp.scroll_to_me(Some(Align::Center));
                            }
                            ui.add_space(2.0);
                        }
                    });
            });
        clicked
    }

    fn modal_frame(ac: Color32) -> Frame {
        Frame::new()
            .fill(mix(BG, CARD, 0.7))
            .stroke(Stroke::new(1.5_f32, mix(BG, ac, 0.45)))
            .corner_radius(16)
            .inner_margin(Margin::same(28))
    }

    fn ui_modal(&mut self, ctx: &Context, ac: Color32) {
        let screen_w = ctx.screen_rect().width();
        let w = (screen_w * 0.62).clamp(420.0, 900.0);
        let space_names = names(&self.data);
        let sym = modifiers_symbol(&self.data.settings.hotkey_modifiers);

        match &mut self.mode {
            Mode::Board => {}
            Mode::Edit(ed) => {
                let mut save = false;
                Modal::new(Id::new("editor")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w);
                    let heading = if ed.target.is_some() { "Zadanie" } else { "Nowe zadanie" };
                    ui.label(RichText::new(heading).font(bold(26.0)).color(ac));
                    ui.add_space(6.0);
                    ui.label(RichText::new("Tytuł").size(17.0).color(TEXT_DIM));
                    let t = ui.add(
                        TextEdit::singleline(&mut ed.title)
                            .desired_width(f32::INFINITY)
                            .font(TextStyle::Body)
                            .margin(Margin::symmetric(12, 10))
                            .hint_text("Co trzeba zrobić?"),
                    );
                    if ed.focus {
                        t.request_focus();
                        ed.focus = false;
                    }
                    if t.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        save = true;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Opis").size(17.0).color(TEXT_DIM));
                    ui.add(
                        TextEdit::multiline(&mut ed.desc)
                            .desired_width(f32::INFINITY)
                            .desired_rows(7)
                            .font(TextStyle::Body)
                            .margin(Margin::symmetric(12, 10))
                            .hint_text("opcjonalnie"),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("↵ w tytule lub ⌘↵ zapisuje   ·   Tab przechodzi do opisu   ·   Esc anuluje")
                            .size(16.0)
                            .color(TEXT_DIM),
                    );
                });
                if save {
                    self.save_editor();
                }
            }
            Mode::ConfirmDelete(p) => {
                let title = self.data.card(*p).map(|c| c.title.clone()).unwrap_or_default();
                Modal::new(Id::new("confirm")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w * 0.8);
                    ui.label(RichText::new("Usunąć zadanie?").font(bold(26.0)).color(ac));
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(title).size(23.0)).wrap());
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("↵ usuń   ·   Esc anuluj   ·   (d = oznacz jako zrobione, trafia do archiwum)")
                            .size(16.0)
                            .color(TEXT_DIM),
                    );
                });
            }
            Mode::MoveToSpace { sel } => {
                let sel = *sel;
                let cur = self.space;
                let spaces = &self.data.spaces;
                Modal::new(Id::new("move")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w * 0.7);
                    ui.label(RichText::new("Przenieś do przestrzeni").font(bold(26.0)).color(ac));
                    ui.add_space(6.0);
                    for (i, s) in spaces.iter().enumerate() {
                        let a = accent(s.color);
                        row(ui, i == sel, a, |ui| {
                            let txt = format!("{}   {}{}", i + 1, s.name, if i == cur { "  (tutaj)" } else { "" });
                            ui.label(RichText::new(txt).size(23.0).color(if i == cur { TEXT_DIM } else { TEXT }));
                        });
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("cyfra lub ↑/↓ + ↵   ·   Esc anuluj").size(16.0).color(TEXT_DIM));
                });
            }
            Mode::Archive { sel } => {
                let sel = *sel;
                let list = self.data.archive_newest_first();
                let now = crate::model::now();
                let data = &self.data;
                Modal::new(Id::new("archive")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w);
                    ui.label(RichText::new("Zrobione").font(bold(26.0)).color(TEXT));
                    ui.add_space(6.0);
                    if list.is_empty() {
                        ui.label(RichText::new("Nic tu jeszcze nie ma. d na karcie oznacza ją jako zrobioną.").color(TEXT_DIM));
                    }
                    ScrollArea::vertical().max_height(ctx.screen_rect().height() * 0.55).show(ui, |ui| {
                        for (k, &ai) in list.iter().enumerate() {
                            let a = &data.archive[ai];
                            // Current colour of the source space; grey if it was deleted.
                            let (c, space_name) = match data.archive_space(ai) {
                                Some(si) => (accent(data.spaces[si].color), data.spaces[si].name.clone()),
                                None => (theme::GONE, "usunięta przestrzeń".to_string()),
                            };
                            let r = archive_row(ui, k == sel, c, |ui| {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 6.0, c);
                                    ui.add(Label::new(RichText::new(&a.card.title).size(22.0)).wrap());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(ago(now, a.archived_at)).size(16.0).color(TEXT_DIM));
                                        ui.label(RichText::new(space_name).size(16.0).color(c));
                                    });
                                });
                            });
                            if k == sel {
                                r.scroll_to_me(None);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("↑/↓ wybierz   ·   ↵ lub r przywróć do Todo   ·   ⌫ usuń na zawsze   ·   Esc lub ⌘0 zamknij")
                            .size(16.0)
                            .color(TEXT_DIM),
                    );
                });
            }
            Mode::Help => {
                Modal::new(Id::new("help")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w);
                    ui.label(RichText::new("Skróty").font(bold(26.0)).color(ac));
                    ui.add_space(6.0);
                    let global = format!("{sym}1 … {sym}9");
                    let rows: Vec<(&str, &str)> = vec![
                        (&global, "otwórz / schowaj przestrzeń z dowolnej aplikacji"),
                        ("← → ↑ ↓   h l k j", "poruszanie się"),
                        ("n", "nowe zadanie (trafia do Todo)"),
                        ("↵  /  e", "otwórz zadanie: tytuł i opis"),
                        ("⇧← / ⇧→", "przenieś do sąsiedniej kolumny"),
                        ("b  t  p", "przenieś do Blocked / Todo / In progress"),
                        ("⌥↑ / ⌥↓  (lub ⇧↑ / ⇧↓)", "przesuń wyżej / niżej"),
                        ("m", "przenieś do innej przestrzeni"),
                        ("d", "zrobione — trafia do archiwum"),
                        ("⌘0  /  a", "archiwum zrobionych (wszystkie przestrzenie)"),
                        ("⌫", "usuń zadanie"),
                        ("⌘Z", "cofnij"),
                        ("⌘1 … ⌘9   Tab", "przełącz przestrzeń"),
                        ("⌘N  /  ⌘,", "nowa przestrzeń  /  zarządzaj przestrzeniami"),
                        ("⌘+  ⌘−", "większy / mniejszy tekst"),
                        ("⌃F  (fn⌃F)", "wypełnij ekran / przywróć rozmiar"),
                        ("Esc", "schowaj okno"),
                        ("⌘Q", "zakończ aplikację"),
                    ];
                    egui::Grid::new("help-grid").num_columns(2).spacing([28.0, 10.0]).show(ui, |ui| {
                        for (k, v) in rows {
                            ui.label(RichText::new(k).font(bold(20.0)).color(ac));
                            ui.label(RichText::new(v).size(20.0));
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("dowolny klawisz zamyka").size(16.0).color(TEXT_DIM));
                });
            }
            Mode::Spaces(dlg) => {
                let mut commit: Option<(usize, String)> = None;
                let spaces = &self.data.spaces;
                Modal::new(Id::new("spaces")).frame(Self::modal_frame(ac)).show(ctx, |ui| {
                    ui.set_width(w);
                    ui.label(RichText::new("Przestrzenie").font(bold(26.0)).color(ac));
                    ui.add_space(6.0);
                    for (i, s) in spaces.iter().enumerate() {
                        let a = accent(s.color);
                        let selected = i == dlg.sel;
                        row(ui, selected, a, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 8.0, a);
                                let num = if i < 9 { format!("{sym}{}", i + 1) } else { "  ".into() };
                                ui.label(RichText::new(num).size(19.0).color(TEXT_DIM));
                                if selected && dlg.rename.is_some() {
                                    let buf = dlg.rename.as_mut().unwrap();
                                    let t = ui.add(
                                        TextEdit::singleline(buf)
                                            .desired_width(ui.available_width() - 160.0)
                                            .font(TextStyle::Body)
                                            .hint_text(s.name.as_str()),
                                    );
                                    if dlg.focus {
                                        t.request_focus();
                                        dlg.focus = false;
                                    }
                                    if t.lost_focus() {
                                        commit = Some((i, buf.trim().to_string()));
                                    }
                                } else {
                                    ui.label(RichText::new(&s.name).size(23.0));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(ACCENTS[s.color % ACCENTS.len()].0).size(16.0).color(a));
                                });
                            });
                        });
                    }
                    ui.add_space(8.0);
                    let hint = if dlg.confirm_delete {
                        format!(
                            "Usunąć „{}” razem ze wszystkimi zadaniami?   ↵ tak   ·   Esc nie",
                            space_names.get(dlg.sel).cloned().unwrap_or_default()
                        )
                    } else if dlg.rename.is_some() {
                        "↵ zapisz nazwę   ·   Esc anuluj".to_string()
                    } else {
                        "↵ zmień nazwę   ·   ←/→ kolor   ·   ⌥↑/↓ kolejność   ·   n nowa   ·   ⌫ usuń   ·   Esc zamknij"
                            .to_string()
                    };
                    ui.label(
                        RichText::new(hint)
                            .size(16.0)
                            .color(if dlg.confirm_delete { Color32::from_rgb(0xd9, 0x9a, 0x9a) } else { TEXT_DIM }),
                    );
                });
                if let Some((i, name)) = commit {
                    if let Mode::Spaces(dlg) = &mut self.mode {
                        dlg.rename = None;
                    }
                    if !name.is_empty() {
                        self.mutate(|d| d.spaces[i].name = name);
                    }
                }
            }
        }
    }

    fn ui_toast(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let Some((msg, until)) = &self.toast else { return };
        if now > *until {
            self.toast = None;
            return;
        }
        egui::Area::new(Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -56.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(mix(BG, CARD, 0.9))
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg.as_str()).size(19.0));
                    });
            });
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.05)));
    }
}

/// A selectable list row used by the dialogs.
fn row(ui: &mut Ui, selected: bool, ac: Color32, add: impl FnOnce(&mut Ui)) -> egui::Response {
    Frame::new()
        .fill(if selected { mix(CARD, ac, 0.14) } else { Color32::TRANSPARENT })
        .stroke(if selected { Stroke::new(2.0_f32, ac) } else { Stroke::NONE })
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .response
}

/// Archive row: tinted with the source space's colour even when not selected.
fn archive_row(ui: &mut Ui, selected: bool, c: Color32, add: impl FnOnce(&mut Ui)) -> egui::Response {
    Frame::new()
        .fill(mix(CARD, c, if selected { 0.18 } else { 0.07 }))
        .stroke(if selected { Stroke::new(2.0_f32, c) } else { Stroke::new(1.0_f32, mix(BORDER, c, 0.25)) })
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .response
}

fn names(d: &Data) -> Vec<String> {
    d.spaces.iter().map(|s| s.name.clone()).collect()
}

fn preview(desc: &str) -> String {
    let mut lines = desc.lines().filter(|l| !l.trim().is_empty());
    let mut out = String::new();
    for (i, l) in lines.by_ref().take(2).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(l.trim());
    }
    if out.chars().count() > 160 {
        out = out.chars().take(157).collect::<String>() + "…";
    } else if lines.next().is_some() {
        out.push_str(" …");
    }
    out
}

fn ago(now: u64, t: u64) -> String {
    let days = now.saturating_sub(t) / 86_400;
    match days {
        0 => "dziś".into(),
        1 => "wczoraj".into(),
        n => format!("{n} dni temu"),
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG).to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_truncates() {
        assert_eq!(preview("a\n\nb\nc"), "a\nb …");
        assert_eq!(preview("one"), "one");
        assert!(preview(&"x".repeat(300)).ends_with('…'));
    }
}
