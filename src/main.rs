#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod model;
use chrono::Local;
use eframe::egui::*;
use model::*;
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashSet;
const VIOLET: Color32 = Color32::from_rgb(112, 85, 224);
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
                db,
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
    db: Connection,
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
    Toggle(i64),
    Move(i64, i64),
    Theme,
}
use Action::*;
fn primary(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).color(Color32::WHITE).strong())
        .fill(VIOLET)
        .corner_radius(8)
}
fn drop_target(r: &Response, to: i64, action: &mut Option<Action>) {
    if r.dnd_hover_payload::<i64>().is_some() {
        r.ctx.layer_painter(r.layer_id).rect_stroke(
            r.rect,
            8,
            Stroke::new(2_f32, VIOLET),
            StrokeKind::Inside,
        );
    }
    if let Some(id) = r.dnd_release_payload::<i64>() {
        *action = Some(Move(*id, to))
    }
}

impl App {
    fn apply(&mut self, a: Action) -> rusqlite::Result<()> {
        self.error.clear();
        match a {
            New(parent) => {
                self.editor = Some(Item {
                    parent,
                    priority: 1,
                    ..Default::default()
                });
                return Ok(());
            }
            Edit(id) => {
                self.editor = Some(self.tree.items[&id].clone());
                return Ok(());
            }
            Theme => {
                self.dark = !self.dark;
                self.db.execute(
                    "INSERT OR REPLACE INTO settings VALUES('theme',?)",
                    [if self.dark { "dark" } else { "light" }],
                )?;
                return Ok(());
            }
            Toggle(id) => {
                self.db
                    .execute("UPDATE items SET done=1-done WHERE id=?", [id])?;
            }
            Move(id, to) => {
                if !relocate(&self.db, id, to)? {
                    self.error = "Нельзя переместить задачу внутрь своей ветки".into();
                    return Ok(());
                }
                self.closed.remove(&to);
                if self.tree.items[&to].parent.is_none() {
                    self.project = to;
                }
            }
            Delete(id) => {
                self.db.execute("DELETE FROM items WHERE id=?", [id])?;
                self.delete = None;
            }
            Save(mut item) => {
                if let Err(e) = item.validate() {
                    self.error = e;
                    return Ok(());
                }
                if item.parent.is_none()
                    && self.tree.kids(0).iter().any(|id| {
                        *id != item.id
                            && self.tree.items[id].title.to_lowercase() == item.title.to_lowercase()
                    })
                {
                    self.error = "Такой проект уже есть".into();
                    return Ok(());
                }
                item.save(&self.db)?;
                if item.id == 0 {
                    if let Some(p) = item.parent {
                        self.closed.remove(&p);
                    } else {
                        self.project = self.db.last_insert_rowid();
                    }
                    self.filter = 0;
                    self.query.clear();
                }
                self.editor = None;
            }
        }
        self.tree = Tree::load(&self.db)?;
        if !self.tree.items.contains_key(&self.project) {
            self.project = self.tree.kids(0).first().copied().unwrap_or(0);
        }
        Ok(())
    }
    fn dialogs(&mut self, ctx: &Context, action: &mut Option<Action>) {
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        if let Some(id) = self.delete {
            Modal::new(Id::new("remove")).show(ctx, |ui| {
                ui.set_width(355.);
                ui.heading("Удалить вместе с подзадачами?");
                ui.label(&self.tree.items[&id].title);
                ui.colored_label(RED, &self.error);
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        cancel = true
                    }
                    if ui.add(Button::new("Удалить").fill(RED)).clicked() {
                        *action = Some(Delete(id))
                    }
                });
            });
        } else if let Some(t) = &mut self.editor {
            Modal::new(Id::new("editor")).show(ctx, |ui| {
                ui.set_width(400.);
                ui.heading(if t.parent.is_none() {
                    "Проект"
                } else {
                    "Задача"
                });
                ui.add(
                    TextEdit::singleline(&mut t.title)
                        .hint_text("Название")
                        .desired_width(f32::INFINITY),
                );
                if t.parent.is_some() {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Оценка, ч");
                            ui.add(TextEdit::singleline(&mut t.hours).desired_width(100.));
                        });
                        ui.vertical(|ui| {
                            ui.label("Дедлайн");
                            ui.add(
                                TextEdit::singleline(&mut t.due)
                                    .hint_text("ДД.ММ.ГГГГ")
                                    .desired_width(135.),
                            );
                        });
                        ui.vertical(|ui| {
                            ui.label("Срок");
                            if ui.button("Сегодня").clicked() {
                                t.due = Local::now().date_naive().to_string()
                            }
                        });
                    });
                    ui.label("Приоритет");
                    ui.horizontal(|ui| {
                        for (i, label) in LEVELS.iter().enumerate() {
                            ui.selectable_value(&mut t.priority, i, *label);
                        }
                    });
                    ui.add(
                        TextEdit::singleline(&mut t.tags)
                            .hint_text("Теги через запятую")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add(
                        TextEdit::multiline(&mut t.notes)
                            .hint_text("Заметки")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                }
                ui.colored_label(RED, &self.error);
                ui.horizontal(|ui| {
                    if ui.add(primary("Сохранить")).clicked()
                        || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Enter))
                    {
                        *action = Some(Save(t.clone()))
                    }
                    if ui.button("Отмена").clicked() {
                        cancel = true
                    }
                    if t.id != 0
                        && ui
                            .colored_label(RED, "Удалить")
                            .interact(Sense::click())
                            .clicked()
                    {
                        self.delete = Some(t.id);
                    }
                });
            });
        }
        if cancel {
            self.editor = None;
            self.delete = None;
            self.error.clear();
        }
        if self.delete.is_some() {
            self.editor = None;
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let (bg, card, text, muted, active) = if self.dark {
            (0x10121b, 0x1b1e2d, 0xf2f3ff, 0xa5aec8, 0x393259)
        } else {
            (0xf1f3fa, 0xffffff, 0x20243c, 0x586180, 0xe6e1ff)
        };
        let rgb = |v: i32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let mut v = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = rgb(bg);
        v.widgets.inactive.weak_bg_fill = rgb(if self.dark { 0x292d42 } else { 0xe6e9f4 });
        v.widgets.inactive.bg_fill = rgb(if self.dark { 0x414865 } else { 0xcdd4ea });
        v.widgets.hovered.weak_bg_fill = rgb(active);
        v.widgets.hovered.bg_stroke = Stroke::new(1_f32, VIOLET);
        v.text_cursor.stroke.color = VIOLET;
        v.window_fill = rgb(card);
        v.override_text_color = Some(rgb(text));
        v.selection.bg_fill = VIOLET;
        ctx.set_visuals(v);
        let mut action = None;
        let free = self.editor.is_none() && self.delete.is_none();
        if free && self.project != 0 && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::N))
        {
            action = Some(New(Some(self.project)))
        }
        SidePanel::left("projects")
            .exact_width(212.)
            .resizable(false)
            .frame(Frame::new().fill(rgb(card)).inner_margin(16))
            .show(ctx, |ui| {
                ui.add_space(10.);
                ui.label(RichText::new("Tasks").size(25.).strong());
                ui.add_space(22.);
                ui.label(RichText::new("ПРОЕКТЫ").size(12.).color(rgb(muted)));
                if ui
                    .add_sized([ui.available_width(), 34.], Button::new("+  Новый проект"))
                    .clicked()
                {
                    action = Some(New(None))
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if ui
                        .button(if self.dark {
                            "Светлая тема"
                        } else {
                            "Тёмная тема"
                        })
                        .clicked()
                    {
                        action = Some(Theme)
                    }
                    ui.separator();
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ScrollArea::vertical().show(ui, |ui| {
                            for &id in self.tree.kids(0) {
                                let r = ui.add_sized(
                                    [ui.available_width(), 38.],
                                    Button::new(&self.tree.items[&id].title).truncate().fill(
                                        if self.project == id {
                                            rgb(active)
                                        } else {
                                            Color32::TRANSPARENT
                                        },
                                    ),
                                );
                                if r.clicked() {
                                    self.project = id;
                                    self.query.clear();
                                    self.filter = 0;
                                }
                                if r.double_clicked() {
                                    action = Some(Edit(id))
                                }
                                drop_target(&r, id, &mut action);
                            }
                        });
                    });
                });
            });
        CentralPanel::default()
            .frame(Frame::new().fill(rgb(bg)).inner_margin(22))
            .show(ctx, |ui| {
                if self.project == 0 {
                    ui.vertical_centered(|ui| {
                        ui.add_space(120.);
                        ui.heading("С чего начнём?");
                        if ui.add(primary("+ Создать проект")).clicked() {
                            action = Some(New(None))
                        }
                    });
                    return;
                }
                let p = self.project;
                let mut rows = self.tree.branch(p);
                let done = rows
                    .iter()
                    .filter(|(id, _)| self.tree.items[id].done)
                    .count();
                let hours: f64 = rows
                    .iter()
                    .filter_map(|(id, _)| self.tree.items[id].hours.parse::<f64>().ok())
                    .sum();
                ui.horizontal(|ui| {
                    ui.add(
                        Label::new(RichText::new(&self.tree.items[&p].title).strong().size(26.))
                            .truncate()
                            .sense(Sense::click()),
                    )
                    .clicked()
                    .then(|| action = Some(Edit(p)));
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.add(primary("+  Задача")).clicked() {
                        action = Some(New(Some(p)))
                    }
                    if ui.button("Проект…").clicked() {
                        action = Some(Edit(p))
                    }
                    ui.colored_label(
                        rgb(muted),
                        format!("Готово  {done} / {}     •     {hours:.1} ч", rows.len()),
                    );
                });
                ui.add(
                    ProgressBar::new(done as f32 / rows.len().max(1) as f32)
                        .fill(VIOLET)
                        .desired_height(5.),
                );
                ui.add_space(7.);
                ui.horizontal_wrapped(|ui| {
                    let search = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .desired_width(180.)
                            .hint_text("Поиск   Ctrl+F"),
                    );
                    if free && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
                        search.request_focus()
                    }
                    for (i, s) in ["Все", "Активные", "Сегодня", "Просрочено", "Готово"]
                        .iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut self.filter, i, *s);
                    }
                    ComboBox::from_id_salt("sort").show_index(ui, &mut self.sort, 3, |i| {
                        ["По созданию", "Приоритет", "Дедлайн"][i]
                    });
                });
                if free && !self.error.is_empty() {
                    ui.colored_label(RED, &self.error);
                }
                let today = Local::now().date_naive().to_string();
                let query = self.query.trim().to_lowercase();
                let filtering = self.filter != 0 || !query.is_empty();
                if self.sort != 0 {
                    let mut order = self.tree.children.clone();
                    for ids in order.values_mut() {
                        ids.sort_by(|a, b| {
                            let a = &self.tree.items[a];
                            let b = &self.tree.items[b];
                            if self.sort == 1 {
                                b.priority.cmp(&a.priority)
                            } else {
                                (a.due.is_empty(), &a.due).cmp(&(b.due.is_empty(), &b.due))
                            }
                        });
                    }
                    let sorted = Tree {
                        children: order,
                        ..Default::default()
                    };
                    rows = sorted.branch(p);
                }
                let mut hidden = None;
                rows.retain(|&(id, d)| {
                    let t = &self.tree.items[&id];
                    if !filtering {
                        if hidden.is_some_and(|depth| d > depth) {
                            return false;
                        }
                        hidden = self.closed.contains(&id).then_some(d);
                        return true;
                    }
                    (match self.filter {
                        1 => !t.done,
                        2 => !t.done && t.due == today,
                        3 => !t.done && !t.due.is_empty() && t.due < today,
                        4 => t.done,
                        _ => true,
                    }) && [&t.title, &t.tags, &t.notes]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query))
                });
                ui.add_space(5.);
                if rows.is_empty() {
                    ui.label(if filtering {
                        "Ничего не найдено"
                    } else {
                        "Добавьте первую задачу   Ctrl+N"
                    });
                }
                ScrollArea::vertical()
                    .id_salt(p)
                    .show_rows(ui, 65., rows.len(), |ui, range| {
                        for &(id, d) in &rows[range] {
                            let t = &self.tree.items[&id];
                            ui.push_id(id, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_space((d.min(10) * 16) as f32);
                                    let r = Frame::new()
                                        .fill(rgb(card))
                                        .corner_radius(11)
                                        .inner_margin(9)
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.set_height(47.);
                                            ui.horizontal_centered(|ui| {
                                                if !self.tree.kids(id).is_empty() && !filtering {
                                                    if ui
                                                        .small_button(
                                                            if self.closed.contains(&id) {
                                                                ">"
                                                            } else {
                                                                "–"
                                                            },
                                                        )
                                                        .clicked()
                                                        && !self.closed.remove(&id)
                                                    {
                                                        self.closed.insert(id);
                                                    }
                                                } else {
                                                    ui.add_space(21.);
                                                }
                                                let mut checked = t.done;
                                                if ui.checkbox(&mut checked, "").changed() {
                                                    action = Some(Toggle(id))
                                                }
                                                let width = (ui.available_width() - 155.).max(60.);
                                                ui.allocate_ui_with_layout(
                                                    vec2(width, 47.),
                                                    Layout::top_down(Align::Min),
                                                    |ui| {
                                                        ui.set_width(width);
                                                        let title =
                                                            RichText::new(&t.title).size(16.);
                                                        let title = if t.done {
                                                            title.strikethrough().color(rgb(muted))
                                                        } else {
                                                            title.strong()
                                                        };
                                                        let label = ui
                                                            .add(
                                                                Label::new(title)
                                                                    .truncate()
                                                                    .sense(Sense::click_and_drag()),
                                                            )
                                                            .on_hover_cursor(CursorIcon::Grab);
                                                        label.dnd_set_drag_payload(id);
                                                        if label.double_clicked() {
                                                            action = Some(Edit(id))
                                                        }
                                                        let mut meta =
                                                            vec![LEVELS[t.priority].to_owned()];
                                                        if !t.due.is_empty() {
                                                            meta.push(t.due.clone())
                                                        }
                                                        if !t.hours.is_empty() {
                                                            meta.push(format!("{} ч", t.hours))
                                                        }
                                                        if !t.tags.is_empty() {
                                                            meta.push(format!(
                                                                "#{}",
                                                                t.tags.replace(", ", "  #")
                                                            ))
                                                        }
                                                        let color = if !t.done
                                                            && (!t.due.is_empty() && t.due < today
                                                                || t.priority == 3)
                                                        {
                                                            RED
                                                        } else {
                                                            rgb(muted)
                                                        };
                                                        ui.add(
                                                            Label::new(
                                                                RichText::new(meta.join("   ·   "))
                                                                    .size(12.)
                                                                    .color(color),
                                                            )
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(meta.join("   "));
                                                    },
                                                );
                                                if ui
                                                    .small_button("+")
                                                    .on_hover_text("Подзадача")
                                                    .clicked()
                                                {
                                                    action = Some(New(Some(id)))
                                                }
                                                if ui
                                                    .small_button("…")
                                                    .on_hover_text("Редактировать")
                                                    .clicked()
                                                {
                                                    action = Some(Edit(id))
                                                }
                                                if let Some(up) = t
                                                    .parent
                                                    .and_then(|pid| self.tree.items[&pid].parent)
                                                {
                                                    if ui
                                                        .small_button("Выше")
                                                        .on_hover_text("На уровень выше")
                                                        .clicked()
                                                    {
                                                        action = Some(Move(id, up))
                                                    }
                                                }
                                            });
                                        })
                                        .response;
                                    drop_target(&r, id, &mut action);
                                });
                            });
                        }
                    });
            });
        self.dialogs(ctx, &mut action);
        if let Some(a) = action {
            if let Err(err) = self.apply(a) {
                self.error = err.to_string();
            }
            ctx.request_repaint();
        }
    }
}
