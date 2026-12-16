#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod model;
use chrono::Local;
use eframe::egui::*;
use model::*;
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashSet;
mod view;
mod writer;
use writer::Writer;
const TEAL: Color32 = Color32::from_rgb(24, 113, 98);
const RED: Color32 = Color32::from_rgb(232, 85, 92);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1130., 735.])
            .with_min_inner_size([760., 500.]),
        ..Default::default()
    };
    eframe::run_native(
        "Tasks",
        options,
        Box::new(|cc| {
            let db = Connection::open(
                dirs::home_dir()
                    .ok_or("Нет домашней папки")?
                    .join(".tasks-gui.sqlite3"),
            )?;
            init(&db)?;
            let dark = db
                .query_row("SELECT value FROM settings WHERE key='theme'", [], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .as_deref()
                != Some("light");
            let tree = Tree::load(&db)?;
            let project = tree.kids(0).first().copied().unwrap_or_default();
            cc.egui_ctx.all_styles_mut(|s| {
                s.spacing.button_padding = vec2(11., 7.);
                s.spacing.item_spacing = vec2(7., 7.);
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
            });
            Ok(Box::new(App {
                tree,
                project,
                writer: Writer::start(db, cc.egui_ctx.clone()),
                pending: Default::default(),
                saving: false,
                focus: false,
                reveal: None,
                dark,
                filter: 0,
                sort: 0,
                query: String::new(),
                closed: HashSet::new(),
                editor: None,
                delete: None,
                error: String::new(),
            }))
        }),
    )
}

struct App {
    writer: Writer,
    pending: std::collections::HashMap<i64, (usize, bool)>,
    saving: bool,
    focus: bool,
    reveal: Option<i64>,
    tree: Tree,
    project: i64,
    dark: bool,
    query: String,
    filter: usize,
    sort: usize,
    closed: HashSet<i64>,
    editor: Option<Item>,
    delete: Option<i64>,
    error: String,
}
enum Action {
    New(Option<i64>),
    Edit(i64),
    Save(Item),
    Delete(i64),
    Toggle(i64, bool),
    Move(i64, i64),
    Theme(bool),
}
use Action::*;
fn primary(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).color(Color32::WHITE).strong())
        .fill(TEAL)
        .corner_radius(8)
}
impl App {
    fn apply(&mut self, mut a: Action) {
        self.error.clear();
        match &mut a {
            New(parent) => {
                self.editor = Some(Item {
                    parent: *parent,
                    priority: 1,
                    ..Default::default()
                });
                self.focus = true;
                return;
            }
            Edit(id) => {
                self.editor = Some(self.tree.items[id].clone());
                self.focus = true;
                return;
            }
            Toggle(id, value) => {
                let item = self.tree.items.get_mut(id).unwrap();
                self.pending.entry(*id).or_insert((0, item.done)).0 += 1;
                item.done = *value;
            }
            Save(t) => {
                if let Err(e) = t.validate() {
                    self.error = e;
                    return;
                }
                if t.parent.is_none()
                    && self.tree.kids(0).iter().any(|id| {
                        *id != t.id
                            && self.tree.items[id].title.to_lowercase() == t.title.to_lowercase()
                    })
                {
                    self.error = "Проект с таким названием уже есть".into();
                    return;
                }
                self.saving = true;
            }
            Move(id, to) => {
                if !self.tree.allowed(*id, *to) {
                    return;
                }
                self.saving = true;
            }
            Delete(_) => self.saving = true,
            Theme(dark) => self.dark = *dark,
        }
        if !self.writer.submit(a) {
            self.error = "Не удалось сохранить изменения. Перезапустите приложение.".into();
            self.saving = false;
        }
    }
    fn receive(&mut self) {
        while let Ok((cmd, status)) = self.writer.results.try_recv() {
            if let Err(e) = &status {
                self.error = format!("Ошибка сохранения: {e}")
            }
            if let Toggle(id, value) = cmd {
                let (count, confirmed) = self.pending.get_mut(&id).unwrap();
                if status.is_ok() {
                    *confirmed = value
                }
                *count -= 1;
                if *count == 0 {
                    if let Some(t) = self.tree.items.get_mut(&id) {
                        t.done = *confirmed
                    }
                    self.pending.remove(&id);
                }
                continue;
            }
            if matches!(cmd, Theme(_)) {
                continue;
            }
            self.saving = false;
            if status.is_err() {
                continue;
            }
            match cmd {
                Save(mut t) => {
                    if let Some(old) = self.tree.items.get(&t.id) {
                        t.done = old.done
                    } else {
                        self.tree
                            .children
                            .entry(t.parent.unwrap_or(0))
                            .or_default()
                            .push(t.id);
                        if let Some(parent) = t.parent {
                            self.closed.remove(&parent);
                            self.reveal = Some(t.id)
                        } else {
                            self.project = t.id
                        }
                        self.query.clear();
                        self.filter = 0;
                    }
                    self.tree.items.insert(t.id, t);
                    self.editor = None;
                }
                Delete(id) => {
                    self.tree.remove(id);
                    self.delete = None;
                    self.editor = None;
                    if id == self.project {
                        self.project = self.tree.kids(0).first().copied().unwrap_or_default()
                    }
                }
                Move(id, to) => {
                    self.tree.attach(id, to);
                    let mut cursor = to;
                    self.closed.remove(&cursor);
                    while let Some(parent) = self.tree.items[&cursor].parent {
                        cursor = parent;
                        self.closed.remove(&cursor);
                    }
                    self.project = cursor;
                    self.reveal = Some(id);
                    self.query.clear();
                    self.filter = 0;
                }
                _ => {}
            }
        }
    }
}
