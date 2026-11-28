//! Global hotkeys (⌃⌥1…9 by default) and the menu-bar icon.
//! Both deliver events on the main thread; we show the panel right there,
//! then hand the requested space to the UI through `Shared`.

use crate::macos;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Default)]
pub struct SharedState {
    /// Space index the UI should switch to (set by hotkey / tray).
    pub open_space: Option<usize>,
    /// Space currently displayed by the UI.
    pub current_space: usize,
    pub quit: bool,
}

pub type Shared = Arc<Mutex<SharedState>>;

const DIGITS: [Code; 9] = [
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];

pub fn parse_modifiers(s: &str) -> Modifiers {
    let mut m = Modifiers::empty();
    for part in s.split('+').map(|p| p.trim().to_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" | "⌃" => m |= Modifiers::CONTROL,
            "alt" | "option" | "opt" | "⌥" => m |= Modifiers::ALT,
            "cmd" | "command" | "super" | "⌘" => m |= Modifiers::SUPER,
            "shift" | "⇧" => m |= Modifiers::SHIFT,
            _ => {}
        }
    }
    if m.is_empty() {
        Modifiers::CONTROL | Modifiers::ALT
    } else {
        m
    }
}

pub fn modifiers_symbol(s: &str) -> String {
    let m = parse_modifiers(s);
    let mut out = String::new();
    if m.contains(Modifiers::CONTROL) {
        out.push('⌃');
    }
    if m.contains(Modifiers::ALT) {
        out.push('⌥');
    }
    if m.contains(Modifiers::SHIFT) {
        out.push('⇧');
    }
    if m.contains(Modifiers::SUPER) {
        out.push('⌘');
    }
    out
}

fn request_space(shared: &Shared, ctx: &egui::Context, idx: usize) {
    let toggle_off = {
        let s = shared.lock().unwrap();
        s.current_space == idx && macos::is_active()
    };
    if toggle_off {
        macos::hide();
        return;
    }
    shared.lock().unwrap().open_space = Some(idx);
    macos::show();
    ctx.request_repaint();
}

pub struct System {
    _hotkeys: GlobalHotKeyManager,
    tray: TrayIcon,
    menu_ids: Arc<Mutex<Vec<(tray_icon::menu::MenuId, MenuAction)>>>,
}

#[derive(Clone, Copy)]
enum MenuAction {
    Space(usize),
    Quit,
}

impl System {
    pub fn new(ctx: &egui::Context, shared: Shared, modifiers: &str, space_names: &[String]) -> Self {
        // --- hotkeys ---
        let manager = GlobalHotKeyManager::new().expect("hotkey manager");
        let mods = parse_modifiers(modifiers);
        let mut ids = Vec::new();
        for (i, code) in DIGITS.iter().enumerate() {
            let hk = HotKey::new(Some(mods), *code);
            match manager.register(hk) {
                Ok(()) => ids.push((hk.id(), i)),
                Err(e) => eprintln!("pawel-todo: cannot register hotkey {}: {e}", i + 1),
            }
        }
        {
            let shared = shared.clone();
            let ctx = ctx.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
                if ev.state != HotKeyState::Pressed {
                    return;
                }
                if let Some(&(_, i)) = ids.iter().find(|(id, _)| *id == ev.id) {
                    request_space(&shared, &ctx, i);
                }
            }));
        }

        // --- tray ---
        let menu_ids = Arc::new(Mutex::new(Vec::new()));
        let menu = build_menu(space_names, modifiers, &menu_ids);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(tray_icon())
            .with_icon_as_template(true)
            .with_tooltip("pawel-todo")
            .build()
            .expect("tray icon");
        {
            let shared = shared.clone();
            let ctx = ctx.clone();
            let menu_ids = menu_ids.clone();
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                let action = menu_ids
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|(id, _)| *id == ev.id)
                    .map(|(_, a)| *a);
                match action {
                    Some(MenuAction::Space(i)) => {
                        shared.lock().unwrap().open_space = Some(i);
                        macos::show();
                        ctx.request_repaint();
                    }
                    Some(MenuAction::Quit) => {
                        shared.lock().unwrap().quit = true;
                        macos::show();
                        ctx.request_repaint();
                    }
                    None => {}
                }
            }));
        }

        System {
            _hotkeys: manager,
            tray,
            menu_ids,
        }
    }

    /// Rebuild the tray menu after spaces were added / renamed / reordered.
    pub fn update_spaces(&self, space_names: &[String], modifiers: &str) {
        let menu = build_menu(space_names, modifiers, &self.menu_ids);
        self.tray.set_menu(Some(Box::new(menu)));
    }
}

fn build_menu(
    names: &[String],
    modifiers: &str,
    ids: &Arc<Mutex<Vec<(tray_icon::menu::MenuId, MenuAction)>>>,
) -> Menu {
    let menu = Menu::new();
    let mut v = Vec::new();
    let sym = modifiers_symbol(modifiers);
    for (i, n) in names.iter().enumerate() {
        let label = if i < 9 {
            format!("{n}\t{sym}{}", i + 1)
        } else {
            n.clone()
        };
        let item = MenuItem::new(label, true, None);
        v.push((item.id().clone(), MenuAction::Space(i)));
        let _ = menu.append(&item);
    }
    let _ = menu.append(&PredefinedMenuItem::separator());
    let quit = MenuItem::new("Zakończ pawel-todo", true, None);
    v.push((quit.id().clone(), MenuAction::Quit));
    let _ = menu.append(&quit);
    *ids.lock().unwrap() = v;
    menu
}

/// A small checklist glyph drawn in code (template image: macOS tints it).
fn tray_icon() -> Icon {
    const S: usize = 36;
    let mut px = vec![0u8; S * S * 4];
    let mut set = |x: usize, y: usize| {
        if x < S && y < S {
            let i = (y * S + x) * 4;
            px[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
        }
    };
    // three rows: a box + a line
    for row in 0..3 {
        let y0 = 5 + row * 10;
        for d in 0..7 {
            for t in 0..2 {
                set(4 + d, y0 + t);
                set(4 + d, y0 + 5 + t);
                set(4 + t, y0 + d);
                set(9 + t, y0 + d);
            }
        }
        for x in 15..32 {
            for t in 0..3 {
                set(x, y0 + 2 + t);
            }
        }
    }
    Icon::from_rgba(px, S as u32, S as u32).expect("icon")
}
