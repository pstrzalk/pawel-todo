//! Data model and pure operations. No UI, no IO — everything here is unit-tested.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Column {
    Blocked,
    Todo,
    InProgress,
}

impl Column {
    pub const ALL: [Column; 3] = [Column::Blocked, Column::Todo, Column::InProgress];

    pub fn index(self) -> usize {
        match self {
            Column::Blocked => 0,
            Column::Todo => 1,
            Column::InProgress => 2,
        }
    }

    pub fn from_index(i: usize) -> Column {
        Column::ALL[i.min(2)]
    }

    pub fn label(self) -> &'static str {
        match self {
            Column::Blocked => "Blocked",
            Column::Todo => "Todo",
            Column::InProgress => "In progress",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub id: u64,
    pub name: String,
    /// Index into the theme's accent palette.
    pub color: usize,
    /// Columns in `Column::ALL` order.
    pub columns: [Vec<Card>; 3],
}

impl Space {
    pub fn col(&self, c: Column) -> &Vec<Card> {
        &self.columns[c.index()]
    }
    pub fn col_mut(&mut self, c: Column) -> &mut Vec<Card> {
        &mut self.columns[c.index()]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArchivedCard {
    pub card: Card,
    pub space_id: u64,
    pub archived_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// UI zoom (⌘+ / ⌘−).
    pub zoom: f32,
    /// Hide the panel when it loses focus.
    pub hide_on_blur: bool,
    /// Modifiers of the global hotkeys, e.g. "ctrl+alt" → ⌃⌥1…9.
    pub hotkey_modifiers: String,
    /// Window fills the screen (⌃F / fn⌃F).
    #[serde(default)]
    pub filled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            zoom: 1.0,
            hide_on_blur: true,
            hotkey_modifiers: "ctrl+alt".into(),
            filled: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Data {
    pub version: u32,
    pub next_id: u64,
    pub spaces: Vec<Space>,
    #[serde(default)]
    pub archive: Vec<ArchivedCard>,
    #[serde(default)]
    pub settings: Settings,
}

impl Default for Data {
    fn default() -> Self {
        let mut d = Data {
            version: 1,
            next_id: 1,
            spaces: vec![],
            archive: vec![],
            settings: Settings::default(),
        };
        d.add_space("Praca".into());
        d
    }
}

/// Position of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub space: usize,
    pub col: Column,
    pub idx: usize,
}

impl Data {
    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn card_mut(&mut self, p: Pos) -> Option<&mut Card> {
        self.spaces.get_mut(p.space)?.col_mut(p.col).get_mut(p.idx)
    }

    pub fn card(&self, p: Pos) -> Option<&Card> {
        self.spaces.get(p.space)?.col(p.col).get(p.idx)
    }

    // ---- spaces -------------------------------------------------------

    /// Adds a space with the first unused accent colour. Returns its index.
    pub fn add_space(&mut self, name: String) -> usize {
        let id = self.new_id();
        let used: Vec<usize> = self.spaces.iter().map(|s| s.color).collect();
        let color = (0..crate::theme::ACCENTS.len())
            .find(|c| !used.contains(c))
            .unwrap_or(self.spaces.len() % crate::theme::ACCENTS.len());
        self.spaces.push(Space {
            id,
            name,
            color,
            columns: [vec![], vec![], vec![]],
        });
        self.spaces.len() - 1
    }

    /// Deletes a space (never the last one). Its open cards are dropped;
    /// its archived cards stay in the archive (shown grey).
    pub fn delete_space(&mut self, i: usize) -> bool {
        if self.spaces.len() <= 1 || i >= self.spaces.len() {
            return false;
        }
        self.spaces.remove(i);
        true
    }

    /// Moves space `i` by `delta` positions. Returns the new index.
    pub fn move_space(&mut self, i: usize, delta: isize) -> usize {
        let j = i as isize + delta;
        if i >= self.spaces.len() || j < 0 || j as usize >= self.spaces.len() {
            return i;
        }
        self.spaces.swap(i, j as usize);
        j as usize
    }

    // ---- cards --------------------------------------------------------

    /// New cards always land at the bottom of Todo.
    pub fn add_card(&mut self, space: usize, title: String, description: String) -> Option<Pos> {
        let id = self.new_id();
        let t = now();
        let s = self.spaces.get_mut(space)?;
        let col = s.col_mut(Column::Todo);
        col.push(Card {
            id,
            title,
            description,
            created_at: t,
            updated_at: t,
        });
        Some(Pos {
            space,
            col: Column::Todo,
            idx: col.len() - 1,
        })
    }

    pub fn edit_card(&mut self, p: Pos, title: String, description: String) -> bool {
        match self.card_mut(p) {
            Some(c) => {
                if c.title != title || c.description != description {
                    c.title = title;
                    c.description = description;
                    c.updated_at = now();
                }
                true
            }
            None => false,
        }
    }

    /// Moves a card to another column (appended at the bottom). Returns new position.
    pub fn move_to_column(&mut self, p: Pos, to: Column) -> Option<Pos> {
        if p.col == to {
            return Some(p);
        }
        let s = self.spaces.get_mut(p.space)?;
        if p.idx >= s.col(p.col).len() {
            return None;
        }
        let card = s.col_mut(p.col).remove(p.idx);
        let dst = s.col_mut(to);
        dst.push(card);
        Some(Pos {
            space: p.space,
            col: to,
            idx: dst.len() - 1,
        })
    }

    /// Moves a card up (`delta` < 0) or down within its column. Returns new position.
    pub fn reorder(&mut self, p: Pos, delta: isize) -> Pos {
        let Some(s) = self.spaces.get_mut(p.space) else {
            return p;
        };
        let col = s.col_mut(p.col);
        let j = p.idx as isize + delta;
        if p.idx >= col.len() || j < 0 || j as usize >= col.len() {
            return p;
        }
        let card = col.remove(p.idx);
        col.insert(j as usize, card);
        Pos { idx: j as usize, ..p }
    }

    /// Moves a card to the same column of another space (bottom).
    pub fn move_to_space(&mut self, p: Pos, to_space: usize) -> Option<Pos> {
        if to_space == p.space || to_space >= self.spaces.len() {
            return None;
        }
        if p.idx >= self.spaces.get(p.space)?.col(p.col).len() {
            return None;
        }
        let card = self.spaces[p.space].col_mut(p.col).remove(p.idx);
        let dst = self.spaces[to_space].col_mut(p.col);
        dst.push(card);
        Some(Pos {
            space: to_space,
            col: p.col,
            idx: dst.len() - 1,
        })
    }

    pub fn archive_card(&mut self, p: Pos) -> bool {
        let Some(s) = self.spaces.get_mut(p.space) else {
            return false;
        };
        if p.idx >= s.col(p.col).len() {
            return false;
        }
        let space_id = s.id;
        let card = s.col_mut(p.col).remove(p.idx);
        self.archive.push(ArchivedCard {
            card,
            space_id,
            archived_at: now(),
        });
        true
    }

    pub fn delete_card(&mut self, p: Pos) -> bool {
        let Some(s) = self.spaces.get_mut(p.space) else {
            return false;
        };
        if p.idx >= s.col(p.col).len() {
            return false;
        }
        s.col_mut(p.col).remove(p.idx);
        true
    }

    /// Indices into `archive`, newest first (all spaces).
    pub fn archive_newest_first(&self) -> Vec<usize> {
        (0..self.archive.len()).rev().collect()
    }

    /// Index of the space an archived card came from, if it still exists.
    pub fn archive_space(&self, archive_idx: usize) -> Option<usize> {
        let id = self.archive.get(archive_idx)?.space_id;
        self.spaces.iter().position(|s| s.id == id)
    }

    /// Restores an archived card to the bottom of Todo in its space
    /// (or in `fallback` when that space no longer exists).
    pub fn restore(&mut self, archive_idx: usize, fallback: usize) -> Option<Pos> {
        self.archive.get(archive_idx)?;
        let space = self.archive_space(archive_idx).unwrap_or(fallback);
        if space >= self.spaces.len() {
            return None;
        }
        let a = self.archive.remove(archive_idx);
        let col = self.spaces[space].col_mut(Column::Todo);
        col.push(a.card);
        Some(Pos {
            space,
            col: Column::Todo,
            idx: col.len() - 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_with(titles: &[&str]) -> Data {
        let mut d = Data::default();
        for t in titles {
            d.add_card(0, t.to_string(), String::new());
        }
        d
    }

    fn titles(d: &Data, space: usize, c: Column) -> Vec<String> {
        d.spaces[space].col(c).iter().map(|c| c.title.clone()).collect()
    }

    #[test]
    fn default_has_one_space() {
        let d = Data::default();
        assert_eq!(d.spaces.len(), 1);
    }

    #[test]
    fn add_goes_to_bottom_of_todo() {
        let d = data_with(&["a", "b"]);
        assert_eq!(titles(&d, 0, Column::Todo), ["a", "b"]);
        assert!(d.spaces[0].col(Column::Blocked).is_empty());
    }

    #[test]
    fn move_between_columns() {
        let mut d = data_with(&["a", "b"]);
        let p = d
            .move_to_column(Pos { space: 0, col: Column::Todo, idx: 0 }, Column::InProgress)
            .unwrap();
        assert_eq!(p, Pos { space: 0, col: Column::InProgress, idx: 0 });
        assert_eq!(titles(&d, 0, Column::Todo), ["b"]);
        assert_eq!(titles(&d, 0, Column::InProgress), ["a"]);
        let p = d.move_to_column(p, Column::Blocked).unwrap();
        assert_eq!(p.col, Column::Blocked);
        assert_eq!(titles(&d, 0, Column::Blocked), ["a"]);
    }

    #[test]
    fn reorder_within_bounds() {
        let mut d = data_with(&["a", "b", "c"]);
        let p = Pos { space: 0, col: Column::Todo, idx: 2 };
        let p = d.reorder(p, -1);
        assert_eq!(p.idx, 1);
        assert_eq!(titles(&d, 0, Column::Todo), ["a", "c", "b"]);
        let p = d.reorder(p, -1);
        let p2 = d.reorder(p, -1); // already at top
        assert_eq!(p2.idx, 0);
        assert_eq!(titles(&d, 0, Column::Todo), ["c", "a", "b"]);
    }

    #[test]
    fn move_to_other_space() {
        let mut d = data_with(&["a"]);
        d.add_space("Dom".into());
        let p = d
            .move_to_space(Pos { space: 0, col: Column::Todo, idx: 0 }, 1)
            .unwrap();
        assert_eq!(p.space, 1);
        assert!(d.spaces[0].col(Column::Todo).is_empty());
        assert_eq!(titles(&d, 1, Column::Todo), ["a"]);
        assert!(d.move_to_space(p, 1).is_none());
        assert!(d.move_to_space(p, 7).is_none());
    }

    #[test]
    fn archive_and_restore() {
        let mut d = data_with(&["a", "b"]);
        d.move_to_column(Pos { space: 0, col: Column::Todo, idx: 0 }, Column::InProgress);
        assert!(d.archive_card(Pos { space: 0, col: Column::InProgress, idx: 0 }));
        assert_eq!(d.archive_newest_first(), vec![0]);
        let p = d.restore(0, 0).unwrap();
        assert_eq!(p.col, Column::Todo);
        assert_eq!(titles(&d, 0, Column::Todo), ["b", "a"]);
        assert!(d.archive.is_empty());
    }

    #[test]
    fn archive_survives_space_deletion() {
        let mut d = Data::default();
        d.add_space("Dom".into());
        d.add_card(1, "x".into(), String::new());
        d.archive_card(Pos { space: 1, col: Column::Todo, idx: 0 });
        assert_eq!(d.archive_space(0), Some(1));
        d.delete_space(1);
        assert_eq!(d.archive.len(), 1);
        assert_eq!(d.archive_space(0), None);
        let p = d.restore(0, 0).unwrap();
        assert_eq!(p.space, 0);
        assert_eq!(titles(&d, 0, Column::Todo), ["x"]);
    }

    #[test]
    fn spaces_colors_and_deletion() {
        let mut d = Data::default();
        let i = d.add_space("Dom".into());
        assert_ne!(d.spaces[0].color, d.spaces[i].color);
        assert!(d.delete_space(1));
        assert!(!d.delete_space(0), "last space cannot be deleted");
        d.add_space("x".into());
        assert_eq!(d.move_space(1, -1), 0);
        assert_eq!(d.spaces[0].name, "x");
        assert_eq!(d.move_space(0, -1), 0);
    }

    #[test]
    fn edit_updates_text() {
        let mut d = data_with(&["a"]);
        let p = Pos { space: 0, col: Column::Todo, idx: 0 };
        assert!(d.edit_card(p, "A".into(), "opis".into()));
        assert_eq!(d.card(p).unwrap().description, "opis");
    }

    #[test]
    fn serde_roundtrip() {
        let mut d = data_with(&["zażółć gęślą jaźń"]);
        d.archive_card(Pos { space: 0, col: Column::Todo, idx: 0 });
        let s = serde_json::to_string(&d).unwrap();
        let back: Data = serde_json::from_str(&s).unwrap();
        assert_eq!(d, back);
    }
}
