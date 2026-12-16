use super::*;
use chrono::NaiveDate;

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
struct Palette {
    bg: Color32,
    side: Color32,
    ink: Color32,
    sub: Color32,
    line: Color32,
    tint: Color32,
    accent: Color32,
}
impl Palette {
    fn new(dark: bool) -> Self {
        let [bg, side, ink, sub, line, tint, accent] = if dark {
            [
                0x161a20, 0x101419, 0xf0f3f5, 0xa3afbc, 0x303740, 0x203d39, 0x75dfc1,
            ]
        } else {
            [
                0xffffff, 0xf2f5f6, 0x172327, 0x596a72, 0xdce3e6, 0xdaf3eb, 0x106854,
            ]
        }
        .map(rgb);
        Self {
            bg,
            side,
            ink,
            sub,
            line,
            tint,
            accent,
        }
    }
    fn style(&self, ctx: &Context, dark: bool) {
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.override_text_color = Some(self.ink);
        v.window_fill = self.bg;
        v.panel_fill = self.bg;
        v.extreme_bg_color = self.side;
        v.widgets.inactive.weak_bg_fill = self.line;
        v.widgets.hovered.weak_bg_fill = self.tint;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, self.line);
        v.widgets.hovered.bg_stroke = Stroke::new(1_f32, self.accent);
        v.selection.bg_fill = if dark { TEAL } else { rgb(0xbde9dd) };
        v.selection.stroke = Stroke::new(1_f32, self.accent);
        v.text_cursor.stroke.color = self.accent;
        ctx.set_visuals(v);
    }
}
fn date(s: &str) -> String {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_else(|_| s.into())
}
fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> Response {
    ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .margin(vec2(9., 8.))
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    )
}
impl App {
    fn dialogs(&mut self, ctx: &Context, a: &mut Option<Action>, c: &Palette) {
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        if let Some(id) = self.delete {
            Modal::new(Id::new("remove")).show(ctx, |ui| {
                ui.set_width(390.);
                ui.heading("Подтвердите удаление");
                ui.label(format!(
                    "«{}» и все вложенные задачи будут удалены без возможности восстановления.",
                    self.tree.items[&id].title
                ));
                if !self.error.is_empty() {
                    ui.colored_label(RED, &self.error);
                }
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        self.delete = None
                    }
                    if ui
                        .add_enabled(!self.saving, Button::new("Удалить").fill(rgb(0xb4323b)))
                        .clicked()
                    {
                        *a = Some(Delete(id))
                    }
                });
            });
        } else if let Some(t) = &mut self.editor {
            let project = t.parent.is_none();
            let new = t.id == 0;
            let parent = t.parent.map(|id| &self.tree.items[&id]);
            let nested = parent.is_some_and(|p| p.parent.is_some());
            let name = match (project, new, nested) {
                (true, true, _) => "Новый проект",
                (true, false, _) => "Изменить проект",
                (_, false, _) => "Изменить задачу",
                (_, true, true) => "Новая подзадача",
                _ => "Новая задача",
            };
            Modal::new(Id::new("edit"))
                .frame(
                    Frame::window(&ctx.style())
                        .inner_margin(22)
                        .corner_radius(14),
                )
                .show(ctx, |ui| {
                    ui.set_width(466.);
                    ui.label(RichText::new(name).size(23.).strong());
                    if let Some(p) = parent {
                        ui.add(
                            Label::new(
                                RichText::new(format!(
                                    "{}   /   {}",
                                    if nested {
                                        "Родительская задача"
                                    } else {
                                        "Проект"
                                    },
                                    p.title
                                ))
                                .color(c.sub),
                            )
                            .truncate(),
                        );
                    }
                    ui.add_space(6.);
                    let mut enter = false;
                    ScrollArea::vertical()
                        .scroll_bar_visibility(if !project && ctx.screen_rect().height() < 620. {
                            scroll_area::ScrollBarVisibility::AlwaysVisible
                        } else {
                            scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                        })
                        .max_height((ctx.screen_rect().height() - 224.).max(150.))
                        .show(ui, |ui| {
                            let title = field(
                                ui,
                                "Название",
                                &mut t.title,
                                if project {
                                    "Например, Ремонт"
                                } else {
                                    "Что нужно сделать?"
                                },
                            );
                            if self.focus {
                                title.request_focus();
                                self.focus = false;
                            }
                            enter = title.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                            if !project {
                                ui.add_space(4.);
                                ui.columns(2, |cols| {
                                    field(&mut cols[0], "Срок", &mut t.due, "ДД.ММ.ГГГГ");
                                    field(&mut cols[1], "Оценка, ч", &mut t.hours, "Например, 1,5");
                                });
                                ui.horizontal(|ui| {
                                    for (days, label) in [(0, "Сегодня"), (1, "Завтра")]
                                    {
                                        if ui.small_button(label).clicked() {
                                            t.due = (Local::now().date_naive()
                                                + chrono::Duration::days(days))
                                            .format("%d.%m.%Y")
                                            .to_string();
                                        }
                                    }
                                    if !t.due.is_empty() && ui.small_button("Без срока").clicked()
                                    {
                                        t.due.clear()
                                    }
                                });
                                ui.add_space(5.);
                                ui.label("Приоритет");
                                ui.horizontal_wrapped(|ui| {
                                    for (i, label) in LEVELS.iter().enumerate() {
                                        ui.selectable_value(&mut t.priority, i, *label);
                                    }
                                });
                                ui.add_space(4.);
                                field(ui, "Теги через запятую", &mut t.tags, "Работа, дизайн");
                                ui.label("Заметки");
                                ui.add(
                                    TextEdit::multiline(&mut t.notes)
                                        .desired_rows(2)
                                        .margin(vec2(9., 7.))
                                        .desired_width(f32::INFINITY),
                                );
                            }
                        });
                    if !self.error.is_empty() {
                        ui.colored_label(RED, &self.error);
                    }
                    ui.add_space(4.);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if !new
                            && ui
                                .add(Button::new(RichText::new("Удалить").color(RED)).frame(false))
                                .clicked()
                        {
                            self.delete = Some(t.id)
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let button = if !new {
                                "Сохранить"
                            } else if project {
                                "Создать проект"
                            } else if nested {
                                "Создать подзадачу"
                            } else {
                                "Создать задачу"
                            };
                            if !self.saving
                                && (ui.add(primary(button)).clicked()
                                    || enter
                                    || ctx.input(|i| {
                                        i.modifiers.command && i.key_pressed(Key::Enter)
                                    }))
                            {
                                *a = Some(Save(t.clone()))
                            }
                            if ui.button("Отмена").clicked() {
                                cancel = true
                            }
                        });
                    });
                });
        }
        if cancel && !self.saving {
            if self.delete.is_none() {
                self.editor = None;
            }
            self.delete = None;
            self.error.clear();
        }
    }

    fn target(&self, ui: &Ui, rect: Rect, to: i64, a: &mut Option<Action>, c: &Palette) {
        let Some(id) = DragAndDrop::payload::<i64>(ui.ctx()) else {
            return;
        };
        if !ui.rect_contains_pointer(rect) {
            return;
        }
        let valid = self.tree.allowed(*id, to);
        let color = if valid { c.accent } else { RED };
        ui.painter()
            .rect_stroke(rect, 5, Stroke::new(2_f32, color), StrokeKind::Inside);
        if let Some(pos) = ui.ctx().pointer_hover_pos() {
            let label = if !valid {
                "Недопустимый перенос".into()
            } else {
                let dest = &self.tree.items[&to];
                format!(
                    "{}: {}",
                    if dest.parent.is_none() {
                        "В проект"
                    } else {
                        "Подзадача для"
                    },
                    dest.title.chars().take(32).collect::<String>()
                )
            };
            let paint = ui.ctx().debug_painter();
            let galley = paint.layout_no_wrap(label, FontId::proportional(14.), c.ink);
            let screen = ui.ctx().screen_rect();
            let x = (pos.x + 14.)
                .min(screen.right() - galley.size().x - 25.)
                .max(6.);
            let y = if pos.y > screen.bottom() - 55. {
                pos.y - 44.
            } else {
                pos.y + 19.
            };
            let bounds = Rect::from_min_size(pos2(x, y), galley.size() + vec2(18., 12.));
            paint.rect(
                bounds,
                6,
                c.side,
                Stroke::new(1_f32, color),
                StrokeKind::Inside,
            );
            paint.galley(bounds.min + vec2(9., 6.), galley, c.ink);
        }
        if ui.input(|i| i.pointer.any_released()) {
            if valid {
                *a = Some(Move(*id, to))
            }
            DragAndDrop::clear_payload(ui.ctx());
        }
    }

    fn row(
        &self,
        ui: &mut Ui,
        id: i64,
        depth: usize,
        c: &Palette,
        today: &str,
        a: &mut Option<Action>,
        filtering: bool,
    ) -> bool {
        let t = &self.tree.items[&id];
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::hover());
        let p = ui.painter();
        let y = rect.center().y;
        let right = rect.right();
        let x = rect.left() + 8. + (depth.min(9) as f32) * 16.;
        let hit = |x: f32, w: f32| Rect::from_center_size(pos2(x, y), vec2(w, 36.));
        let control = |x: f32, w: f32, name: &str| {
            ui.interact(hit(x, w), ui.id().with((id, name)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
        };
        if ui.rect_contains_pointer(rect) {
            p.rect_filled(rect, 5, c.side);
        }
        p.hline(rect.x_range(), rect.bottom(), Stroke::new(1_f32, c.line));
        for i in 0..depth.min(9) {
            p.vline(
                rect.left() + 16. + i as f32 * 16.,
                rect.y_range(),
                Stroke::new(1_f32, c.line),
            );
        }
        let mut collapse = false;
        if !self.tree.kids(id).is_empty() && !filtering {
            let r = control(x + 8., 21., "fold");
            let offsets = if self.closed.contains(&id) {
                [(-2., -4.), (2., 0.), (-2., 4.)]
            } else {
                [(-4., -2.), (0., 2.), (4., -2.)]
            };
            p.add(Shape::line(
                offsets.map(|(dx, dy)| pos2(x + 8. + dx, y + dy)).to_vec(),
                Stroke::new(1.7_f32, c.sub),
            ));
            collapse = r.clicked();
        }
        let check = control(x + 34., 30., "done");
        let box_rect = hit(x + 34., 19.).shrink2(vec2(0., 8.5));
        p.rect(
            box_rect,
            6,
            if t.done { TEAL } else { Color32::TRANSPARENT },
            Stroke::new(
                1.5_f32,
                if check.hovered() || t.done {
                    c.accent
                } else {
                    c.sub
                },
            ),
            StrokeKind::Inside,
        );
        if t.done {
            p.add(Shape::line(
                vec![
                    pos2(x + 29., y),
                    pos2(x + 33., y + 4.),
                    pos2(x + 39., y - 4.),
                ],
                Stroke::new(2_f32, Color32::WHITE),
            ));
        }
        if check.clicked() {
            *a = Some(Toggle(id, !t.done))
        }
        let wide = rect.width() > 670.;
        let body = Rect::from_min_max(
            pos2(x + 50., rect.top()),
            rect.right_bottom() - vec2(104., 0.),
        );
        let drag = ui
            .interact(body, ui.id().with(("drag", id)), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Grab);
        drag.dnd_set_drag_payload(id);
        if drag.double_clicked() {
            *a = Some(Edit(id))
        }
        let start = x + 57.;
        let end = if wide { right - 295. } else { right - 110. };
        let paint = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
            pos2(start, rect.top()),
            pos2(end, rect.bottom()),
        )));
        let mut details = vec![];
        if !wide {
            details.push(LEVELS[t.priority].into());
            if !t.due.is_empty() {
                details.push(date(&t.due))
            }
        }
        if !t.hours.is_empty() {
            details.push(format!("{} ч", t.hours))
        }
        if !t.tags.is_empty() {
            details.push(t.tags.clone())
        }
        if !t.notes.is_empty() {
            details.push(t.notes.lines().next().unwrap_or_default().into())
        }
        let title = paint.text(
            pos2(start, if details.is_empty() { y } else { y - 10. }),
            Align2::LEFT_CENTER,
            &t.title,
            FontId::proportional(16.),
            if t.done { c.sub } else { c.ink },
        );
        if t.done {
            paint.hline(title.x_range(), title.center().y, Stroke::new(1_f32, c.sub));
        }
        let late = !t.done && !t.due.is_empty() && t.due.as_str() < today;
        paint.text(
            pos2(start, y + 12.),
            Align2::LEFT_CENTER,
            details.join("   ·   "),
            FontId::proportional(13.),
            if !wide && late { RED } else { c.sub },
        );
        if title.right() > end {
            drag.on_hover_text(&t.title);
        }
        if wide {
            p.text(
                pos2(right - 280., y),
                Align2::LEFT_CENTER,
                LEVELS[t.priority],
                FontId::proportional(13.),
                if !t.done && t.priority == 3 {
                    RED
                } else {
                    c.sub
                },
            );
            p.text(
                pos2(right - 190., y),
                Align2::LEFT_CENTER,
                if t.due.is_empty() {
                    "—".into()
                } else {
                    date(&t.due)
                },
                FontId::proportional(13.),
                if late { RED } else { c.sub },
            );
        }
        for (i, (sym, hint)) in [
            ("+", "Добавить подзадачу"),
            ("…", "Изменить задачу"),
            ("↑", "На уровень выше"),
        ]
        .iter()
        .enumerate()
        {
            let up = t.parent.and_then(|pid| self.tree.items[&pid].parent);
            if i == 2 && up.is_none() {
                continue;
            }
            let cx = right - 86. + i as f32 * 33.;
            let r = control(cx, 32., hint).on_hover_text(*hint);
            if r.hovered() {
                p.rect_filled(hit(cx, 30.), 6, c.tint);
            }
            if i == 2 {
                p.line_segment(
                    [pos2(cx, y - 6.), pos2(cx, y + 6.)],
                    Stroke::new(1.6_f32, c.sub),
                );
                p.add(Shape::line(
                    vec![
                        pos2(cx - 5., y - 1.),
                        pos2(cx, y - 6.),
                        pos2(cx + 5., y - 1.),
                    ],
                    Stroke::new(1.6_f32, c.sub),
                ));
            } else {
                p.text(
                    pos2(cx, y),
                    Align2::CENTER_CENTER,
                    *sym,
                    FontId::proportional(20.),
                    c.sub,
                );
            }
            if r.clicked() {
                *a = Some(match i {
                    0 => New(Some(id)),
                    1 => Edit(id),
                    _ => Move(id, up.unwrap()),
                })
            }
        }
        self.target(ui, rect, id, a, c);
        collapse
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        let c = Palette::new(self.dark);
        c.style(ctx, self.dark);
        let mut action = None;
        let free = self.editor.is_none() && self.delete.is_none() && !self.saving;
        if free && self.project != 0 && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::N))
        {
            action = Some(New(Some(self.project)))
        }
        let narrow = ctx.screen_rect().width() < 920.;
        SidePanel::left("projects")
            .exact_width(if narrow { 172. } else { 222. })
            .resizable(false)
            .frame(Frame::new().fill(c.side).inner_margin(16))
            .show(ctx, |ui| {
                ui.add_space(9.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(29., 29.), Sense::hover());
                    ui.painter().rect_filled(r, 9, TEAL);
                    ui.painter().add(Shape::line(
                        vec![
                            r.min + vec2(7., 15.),
                            r.min + vec2(13., 20.),
                            r.min + vec2(22., 9.),
                        ],
                        Stroke::new(2.6_f32, Color32::WHITE),
                    ));
                    ui.label(RichText::new("Tasks").size(23.).strong());
                });
                ui.add_space(27.);
                ui.label(RichText::new("Проекты").color(c.sub).size(14.));
                let h = ui.available_height();
                ScrollArea::vertical().max_height(h - 114.).show(ui, |ui| {
                    for &id in self.tree.kids(0) {
                        let r = ui.add_sized(
                            [ui.available_width(), 39.],
                            Button::new(
                                RichText::new(&self.tree.items[&id].title)
                                    .color(if self.project == id { c.accent } else { c.ink }),
                            )
                            .truncate()
                            .fill(if self.project == id {
                                c.tint
                            } else {
                                Color32::TRANSPARENT
                            }),
                        );
                        if r.clicked() {
                            self.project = id;
                            self.query.clear();
                            self.filter = 0;
                        }
                        if r.double_clicked() {
                            action = Some(Edit(id))
                        }
                        self.target(ui, r.rect, id, &mut action, &c);
                    }
                });
                if ui.add(Button::new("+  Проект").frame(false)).clicked() {
                    action = Some(New(None))
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if ui
                        .add(
                            Button::new(if self.dark {
                                "Светлая тема"
                            } else {
                                "Тёмная тема"
                            })
                            .frame(false),
                        )
                        .clicked()
                    {
                        action = Some(Theme(!self.dark))
                    }
                    ui.separator();
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.bg)
                    .inner_margin(if narrow { 16 } else { 30 }),
            )
            .show(ctx, |ui| {
                if self.project == 0 {
                    ui.vertical_centered(|ui| {
                        ui.add_space(100.);
                        ui.heading("Создайте первый проект");
                        ui.label("В нём можно собирать задачи и подзадачи.");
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
                let header = ui.horizontal(|ui| {
                    let w = ui.available_width() - 203.;
                    ui.allocate_ui_with_layout(
                        vec2(w, 40.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(w);
                            if ui
                                .add(
                                    Label::new(
                                        RichText::new(&self.tree.items[&p].title)
                                            .size(28.)
                                            .strong(),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                )
                                .clicked()
                            {
                                action = Some(Edit(p))
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized([142., 38.], primary("+  Новая задача"))
                            .clicked()
                        {
                            action = Some(New(Some(p)))
                        }
                        if ui.button("…").on_hover_text("Изменить проект").clicked()
                        {
                            action = Some(Edit(p))
                        }
                    });
                });
                self.target(ui, header.response.rect, p, &mut action, &c);
                ui.horizontal(|ui| {
                    ui.add(
                        ProgressBar::new(done as f32 / rows.len().max(1) as f32)
                            .fill(c.accent)
                            .desired_width(86.)
                            .desired_height(6.),
                    );
                    ui.colored_label(
                        c.sub,
                        format!("Выполнено {done} из {}     ·     {hours:.1} ч", rows.len()),
                    );
                });
                ui.add_space(14.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 34.;
                    let search = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .margin(vec2(10., 8.))
                            .desired_width(ui.available_width() - 193.)
                            .hint_text("Поиск по задачам, тегам и заметкам     Ctrl+F"),
                    );
                    if free && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
                        search.request_focus()
                    }
                    ComboBox::from_id_salt("sort")
                        .width(166.)
                        .height(130.)
                        .show_index(ui, &mut self.sort, 3, |i| {
                            ["По созданию", "По приоритету", "По сроку"][i]
                        });
                });
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = if narrow { 14. } else { 22. };
                    for (i, s) in ["Все", "Активные", "Сегодня", "Просрочено", "Готово"]
                        .iter()
                        .enumerate()
                    {
                        let active = self.filter == i;
                        let r = ui.add(
                            Button::new(RichText::new(*s).color(if active {
                                c.accent
                            } else {
                                c.sub
                            }))
                            .frame(false),
                        );
                        if r.clicked() {
                            self.filter = i
                        }
                        if active {
                            ui.painter().hline(
                                r.rect.x_range(),
                                r.rect.bottom(),
                                Stroke::new(2_f32, c.accent),
                            );
                        }
                    }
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
                ui.separator();
                if rows.is_empty() {
                    ui.add_space(30.);
                    ui.vertical_centered(|ui| {
                        ui.colored_label(
                            c.sub,
                            if filtering {
                                "Нет совпадений"
                            } else {
                                "Здесь пока нет задач"
                            },
                        );
                        if filtering && ui.button("Сбросить фильтры").clicked() {
                            self.query.clear();
                            self.filter = 0;
                        }
                    });
                }
                let mut scroll = ScrollArea::vertical().id_salt(p).drag_to_scroll(false);
                if let Some(id) = self.reveal.take() {
                    if let Some(index) = rows.iter().position(|(key, _)| *key == id) {
                        scroll = scroll.vertical_scroll_offset(
                            (index as f32 * 62. - ui.available_height() / 2.).max(0.),
                        );
                    }
                }
                ui.spacing_mut().item_spacing.y = 0.;
                let area = ui.available_rect_before_wrap();
                scroll.show_rows(ui, 62., rows.len(), |ui, range| {
                    for &(id, d) in &rows[range] {
                        if self.row(ui, id, d, &c, &today, &mut action, filtering)
                            && !self.closed.remove(&id)
                        {
                            self.closed.insert(id);
                        }
                    }
                    if DragAndDrop::has_any_payload(ctx) {
                        if let Some(pos) = ctx.pointer_hover_pos().filter(|pos| area.contains(*pos))
                        {
                            let dy = if pos.y < area.top() + 24. {
                                9.
                            } else if pos.y > area.bottom() - 24. {
                                -9.
                            } else {
                                0.
                            };
                            if dy != 0. {
                                ui.scroll_with_delta(vec2(0., dy));
                                ctx.request_repaint();
                            }
                        }
                    }
                });
            });
        self.dialogs(ctx, &mut action, &c);
        if let Some(a) = action {
            if !self.saving {
                self.apply(a);
                ctx.request_repaint();
            }
        }
    }
}
