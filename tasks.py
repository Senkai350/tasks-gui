"""A local project and task organizer."""
from datetime import date, datetime
from math import isfinite
import sqlite3
import tkinter as tk
from pathlib import Path
from tkinter import messagebox, simpledialog, ttk


def database(path):
    db = sqlite3.connect(path)
    db.executescript("""
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            parent INTEGER REFERENCES items(id) ON DELETE CASCADE,
            title TEXT NOT NULL CHECK(length(trim(title)) > 0),
            done INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS children ON items(parent);
        CREATE UNIQUE INDEX IF NOT EXISTS project_names
            ON items(title COLLATE NOCASE) WHERE parent IS NULL;
    """)
    with db:
        columns = {row[1] for row in db.execute("PRAGMA table_info(items)")}
        for name, datatype in (("hours", "REAL"), ("tags", "TEXT"), ("due", "TEXT"),
                               ("priority", "INTEGER DEFAULT 1")):
            if name not in columns:
                db.execute(f"ALTER TABLE items ADD COLUMN {name} {datatype}")
        db.execute("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT)")
    return db


PRIORITIES = ("Низкий", "Обычный", "Высокий", "Срочный")
THEMES = {
    "dark": ("#10121b", "#191d2b", "#252a3d", "#f0f1fc", "#a4acc6", "#473e81", "#6ee1bd", "#ff9587"),
    "light": ("#f4f5fb", "#ffffff", "#e7eaf5", "#191c32", "#555d77", "#ded9ff", "#007354", "#b73933"),
}


def details(title, hours="", tags="", due="", priority=1):
    if not title.strip():
        raise ValueError("Введите название")
    try:
        estimate = float(hours.replace(",", ".")) if hours.strip() else None
        if estimate is not None and (not isfinite(estimate) or estimate < 0):
            raise ValueError
    except ValueError:
        raise ValueError("Укажите часы числом, например 1,5") from None
    try:
        deadline = datetime.strptime(due.strip(), "%d.%m.%Y").date().isoformat() if due.strip() else None
    except ValueError:
        raise ValueError("Укажите дату в формате ДД.ММ.ГГГГ") from None
    labels = dict.fromkeys(tag.strip().lstrip("#").strip() for tag in tags.split(","))
    return title.strip(), estimate, ", ".join(filter(None, labels)), deadline, priority


def move_task(db, key, target):
    """Only tasks can move. Reject cycles even when descendants are collapsed."""
    with db:
        return bool(db.execute("""
            WITH RECURSIVE ancestors(id) AS (
                SELECT id FROM items WHERE id=?
                UNION ALL
                SELECT i.parent FROM items i JOIN ancestors a ON i.id=a.id
                WHERE i.parent IS NOT NULL
            )
            UPDATE items SET parent=? WHERE id=? AND parent IS NOT NULL
                AND EXISTS (SELECT 1 FROM ancestors)
                AND id NOT IN (SELECT id FROM ancestors)
            RETURNING id
        """, (target, target, key)).fetchone())


class Editor(simpledialog.Dialog):
    def __init__(self, root, caption, values, project):
        self.values = values
        self.project = project
        super().__init__(root, caption)

    def body(self, frame):
        self.fields = []
        title, hours, tags, due, priority = self.values
        entries = [("Название", title)]
        if not self.project:
            entries += [("Оценка в часах", "" if hours is None else str(hours)),
                        ("Теги через запятую", tags or ""),
                        ("Дедлайн  ·  ДД.ММ.ГГГГ", display_date(due))]
        for label, value in entries:
            ttk.Label(frame, text=label, style="Muted.TLabel").pack(anchor="w", padx=18, pady=(12, 4))
            entry = ttk.Entry(frame, width=42)
            entry.insert(0, value)
            entry.pack(fill="x", padx=18)
            self.fields.append(entry)
        if not self.project:
            ttk.Label(frame, text="Приоритет", style="Muted.TLabel").pack(anchor="w", padx=18, pady=(12, 4))
            self.level = ttk.Combobox(frame, values=PRIORITIES, state="readonly")
            self.level.current(priority)
            self.level.pack(fill="x", padx=18)
        self.error = ttk.Label(frame, style="Error.TLabel")
        self.error.pack(pady=8)
        return self.fields[0]

    def buttonbox(self):
        ttk.Button(self, text="Сохранить", command=self.ok, style="Accent.TButton").pack(
            side="right", padx=22, pady=(0, 18))
        ttk.Button(self, text="Отмена", command=self.cancel).pack(side="right", pady=(0, 18))
        self.bind("<Return>", self.ok)
        self.bind("<Escape>", self.cancel)

    def validate(self):
        try:
            self.result = details(*(entry.get() for entry in self.fields),
                                  priority=1 if self.project else self.level.current())
            return True
        except ValueError as error:
            self.error.configure(text=str(error))
            return False


def display_date(value):
    return date.fromisoformat(value).strftime("%d.%m.%Y") if value else ""


class Tasks:
    def __init__(self, root, db):
        self.root, self.db = root, db
        self.drag = None
        root.title("Tasks  /  Мои проекты")
        root.geometry("1180x720")
        root.minsize(940, 490)
        self.style = ttk.Style(root)
        self.style.theme_use("clam")
        row = db.execute("SELECT value FROM settings WHERE key='theme'").fetchone()
        self.theme = row[0] if row else "dark"
        self.apply_theme()

        side = ttk.Frame(root, padding=16, style="Side.TFrame")
        side.pack(side="left", fill="y")
        ttk.Label(side, text="◈  Tasks", style="Brand.TLabel").pack(anchor="w", pady=(6, 28))
        self.button(side, "+  Новый проект", lambda: self.add(None)).pack(fill="x")
        ttk.Label(side, text="ПРОЕКТЫ", style="Section.TLabel").pack(anchor="w", pady=(26, 8))
        self.projects = ttk.Treeview(side, show="tree", selectmode="browse", height=5)
        self.projects.column("#0", width=194)
        self.projects.pack(fill="both", expand=True)
        actions = ttk.Frame(side, style="Side.TFrame")
        actions.pack(fill="x", pady=12)
        self.button(actions, "Изменить", lambda: self.rename(self.projects)).pack(side="left")
        self.button(actions, "Удалить", lambda: self.delete(self.projects)).pack(side="right")
        self.switch = self.button(side, self.theme_label(), self.change_theme)
        self.switch.pack(fill="x")

        main = ttk.Frame(root, padding=24)
        main.pack(fill="both", expand=True)
        self.heading = ttk.Label(main, style="Title.TLabel")
        self.heading.pack(anchor="w", fill="x")
        self.summary = ttk.Label(main, style="Muted.TLabel")
        self.summary.pack(anchor="w", pady=(4, 12))
        self.progress = ttk.Progressbar(main)
        self.progress.pack(fill="x", pady=(0, 22))
        bar = ttk.Frame(main)
        bar.pack(fill="x", pady=(0, 14))
        for label, callback in [("+  Задача", lambda: self.add(self.projects)),
                                ("+  Подзадача", lambda: self.add(self.tasks)),
                                ("↑  На уровень выше", self.promote),
                                ("Изменить", lambda: self.rename(self.tasks)),
                                ("Удалить", lambda: self.delete(self.tasks))]:
            self.button(bar, label, callback, label == "+  Задача").pack(side="left", padx=(0, 6))

        self.hint = ttk.Label(main, style="Muted.TLabel")
        self.hint.pack(side="bottom", anchor="w", pady=(12, 0))
        self.reset_hint()
        tree = self.tasks = ttk.Treeview(main, columns=("tags", "hours", "due", "priority"),
                                         selectmode="browse", height=4)
        for key, title, size in [("#0", "Задача", 295), ("tags", "Теги", 150),
                                 ("hours", "Часы", 66), ("due", "Дедлайн", 116),
                                 ("priority", "Приоритет", 116)]:
            tree.column(key, width=size, minwidth=size, stretch=key in ("#0", "tags"))
            tree.heading(key, text=title, anchor="w")
        for orient, side, fill, view in [("vertical", "right", "y", tree.yview),
                                         ("horizontal", "bottom", "x", tree.xview)]:
            scroll = ttk.Scrollbar(main, orient=orient, command=view)
            scroll.pack(side=side, fill=fill)
            tree.configure(**{fill + "scrollcommand": scroll.set})
        tree.pack(fill="both", expand=True)
        self.colors()
        tree.bind("<ButtonPress-1>", self.press)
        tree.bind("<B1-Motion>", self.motion)
        tree.bind("<ButtonRelease-1>", self.release)
        tree.bind("<Escape>", lambda e: self.cancel_drag())
        tree.bind("<space>", lambda e: self.toggle())
        tree.bind("<Insert>", lambda e: self.add(tree))
        tree.bind("<Alt-Left>", lambda e: self.promote())
        root.bind("<Control-n>", lambda e: self.add(self.projects))
        for widget in (tree, self.projects):
            widget.bind("<F2>", lambda e: self.rename(e.widget))
            widget.bind("<Delete>", lambda e: self.delete(e.widget))
            widget.bind("<Double-1>", self.double_click)
        self.projects.bind("<<TreeviewSelect>>", lambda e: self.load_tasks())
        self.load_projects()

    @staticmethod
    def button(frame, text, callback, primary=False):
        return ttk.Button(frame, text=text, command=callback, width=-1,
                          style="Accent.TButton" if primary else "TButton")

    def theme_label(self):
        return "☀   Светлая тема" if self.theme == "dark" else "☾   Тёмная тема"

    def change_theme(self):
        self.theme = "light" if self.theme == "dark" else "dark"
        with self.db:
            self.db.execute("INSERT OR REPLACE INTO settings VALUES ('theme',?)", (self.theme,))
        self.switch.configure(text=self.theme_label())
        self.apply_theme()
        self.colors()

    def apply_theme(self):
        bg, panel, raised, fg, muted, selected, green, red = THEMES[self.theme]
        self.root.configure(bg=bg)
        self.root.option_add("*Background", bg)
        self.root.option_add("*Listbox.foreground", fg)
        s = self.style
        s.configure(".", background=bg, foreground=fg, bordercolor=bg,
                    lightcolor=bg, darkcolor=bg, font=("Segoe UI", 10))
        s.configure("Side.TFrame", background=panel)
        for name, size, color, surface in [("Title", 21, fg, bg), ("Brand", 19, fg, panel),
                                           ("Section", 9, muted, panel), ("Muted", 10, muted, bg),
                                           ("Error", 10, red, bg)]:
            s.configure(name+".TLabel", background=surface, foreground=color,
                        font=("Segoe UI", size, "bold" if size > 10 else "normal"))
        for name, color, hover, ink in [("TButton", raised, selected, fg),
                                        ("Accent.TButton", "#6752d9", "#7864eb", "white")]:
            s.configure(name, background=color, foreground=ink, padding=(12, 9), borderwidth=0)
            s.map(name, background=[("active", hover)])
        for name in ("TEntry", "TCombobox"):
            s.configure(name, fieldbackground=raised, foreground=fg, insertcolor=fg,
                        padding=8, arrowcolor=fg, background=raised)
            s.map(name, fieldbackground=[("readonly", raised)], foreground=[("readonly", fg)])
        s.configure("Treeview", background=panel, fieldbackground=panel, foreground=fg,
                    rowheight=43, borderwidth=0, indent=22)
        s.map("Treeview", background=[("selected", selected)], foreground=[("selected", fg)])
        s.configure("Treeview.Heading", padding=9, background=raised, foreground=muted,
                    relief="flat", borderwidth=0)
        s.map("Treeview.Heading", background=[("active", raised)])
        for axis in ("Horizontal", "Vertical"):
            s.configure(axis+".TScrollbar", background=raised, troughcolor=bg, arrowcolor=muted)
        s.configure("Horizontal.TProgressbar", background="#8973ff", troughcolor=raised,
                    thickness=5, borderwidth=0)

    def colors(self):
        _, _, _, _, muted, selected, green, red = THEMES[self.theme]
        self.tasks.tag_configure("done", foreground=green)
        self.tasks.tag_configure("late", foreground=red)
        self.tasks.tag_configure("drop", background=selected)
        self.projects.tag_configure("drop", background=selected)

    def load_projects(self, selected=None):
        tree = self.projects
        tree.delete(*tree.get_children())
        for key, name in self.db.execute("SELECT id,title FROM items WHERE parent IS NULL ORDER BY id"):
            tree.insert("", "end", iid=str(key), text=name)
        if tree.get_children():
            self.select(tree, selected or tree.get_children()[0])
        else:
            self.load_tasks()

    @staticmethod
    def select(tree, key):
        tree.selection_set(key)
        tree.focus(key)
        tree.see(key)

    def load_tasks(self, selected=None):
        tree = self.tasks
        project = self.projects.focus()
        self.heading.configure(text=self.projects.item(project, "text") if project else "Создайте первый проект")
        rows = self.db.execute("""
            WITH RECURSIVE branch(id, depth) AS (
                SELECT id, 0 FROM items WHERE parent=?
                UNION ALL
                SELECT i.id, b.depth+1 FROM items i JOIN branch b ON i.parent=b.id
            )
            SELECT i.id,parent,title,done,hours,tags,due,priority
            FROM branch JOIN items i ON i.id=branch.id ORDER BY depth,i.id
        """, (project,)).fetchall()
        closed = {str(row[0]) for row in rows if tree.exists(str(row[0]))
                  and tree.get_children(str(row[0])) and not tree.item(str(row[0]), "open")}
        tree.delete(*tree.get_children())
        today = date.today().isoformat()
        complete = 0
        total = 0
        for key, parent, title, done, hours, tags, due, priority in rows:
            complete += done
            total += hours or 0
            status = "done" if done else "late" if due and due < today else "pending"
            tree.insert("" if str(parent) == project else str(parent), "end",
                        iid=str(key), open=str(key) not in closed,
                        text=("☑   " if done else "☐   ") + title, tags=(status,),
                        values=(tags or "", "" if hours is None else f"{hours:g}",
                                display_date(due), PRIORITIES[priority]))
        self.summary.configure(text=f"Выполнено   {complete} из {len(rows)}     •     Оценка   {total:g} ч"
                               if rows else "Добавьте задачу, чтобы начать" if project else "Нажмите «Новый проект» слева")
        self.progress.configure(value=100 * complete / max(len(rows), 1))
        if rows:
            self.select(tree, selected if selected and tree.exists(selected) else tree.get_children()[0])

    def add(self, source):
        parent = source.focus() if source is not None else None
        if parent == "":
            self.hint.configure(text="Сначала выберите проект или родительскую задачу")
            return
        self.edit(parent)

    def rename(self, tree):
        key = tree.focus()
        if key:
            parent, *values = self.db.execute(
                "SELECT parent,title,hours,tags,due,priority FROM items WHERE id=?", (key,)).fetchone()
            self.edit(parent, key, values)

    def edit(self, parent, key=None, values=("", None, "", None, 1)):
        project = parent is None
        caption = ("Изменить проект" if project else "Изменить задачу") if key else (
            "Новый проект" if project else "Новая задача")
        result = Editor(self.root, caption, values, project).result
        if result is None:
            return
        try:
            with self.db:
                if key:
                    self.db.execute("UPDATE items SET title=?,hours=?,tags=?,due=?,priority=? WHERE id=?",
                                    (*result, key))
                else:
                    key = self.db.execute(
                        "INSERT INTO items(title,hours,tags,due,priority,parent) VALUES (?,?,?,?,?,?)",
                        (*result, parent)).lastrowid
        except sqlite3.IntegrityError:
            messagebox.showerror("Проект уже существует", "Выберите другое название.")
            return
        if project:
            self.load_projects(str(key))
        else:
            self.load_tasks(str(key))

    def toggle(self):
        key = self.tasks.focus()
        if key:
            with self.db:
                self.db.execute("UPDATE items SET done=1-done WHERE id=?", (key,))
            self.load_tasks(key)

    def delete(self, tree):
        key = tree.focus()
        if key and messagebox.askyesno("Удаление", f"Удалить «{tree.item(key, 'text')}» и все вложенные задачи?"):
            with self.db:
                self.db.execute("DELETE FROM items WHERE id=?", (key,))
            if tree is self.projects:
                self.load_projects()
            else:
                self.load_tasks()

    def promote(self):
        tree = self.tasks
        key = tree.focus()
        if key and tree.parent(key):
            self.move(key, tree.parent(tree.parent(key)) or self.projects.focus())

    def move(self, key, target):
        if not move_task(self.db, key, target):
            self.hint.configure(text="Нельзя перенести задачу в саму себя или её подзадачу")
            return
        if self.projects.exists(target) and target != self.projects.focus():
            self.select(self.projects, target)
            self.root.after_idle(lambda: self.load_tasks(key))
        else:
            self.load_tasks(key)

    def reset_hint(self):
        self.hint.configure(text="Перетащите задачу на другую задачу или проект   ·   Пробел — готово   ·   F2 — изменить")

    def double_click(self, event):
        tree = event.widget
        if tree.identify_row(event.y) and "indicator" not in tree.identify_element(event.x, event.y):
            self.cancel_drag()
            self.rename(tree)
            return "break"

    def press(self, event):
        self.cancel_drag()
        tree = self.tasks
        key = tree.identify_row(event.y)
        if not key or "indicator" in tree.identify_element(event.x, event.y):
            return
        if tree.identify_column(event.x) == "#0":
            start = tree.bbox(key, "#0")[0]
            # The tree cell already includes the nesting offset.
            if 0 <= event.x - start - 20 < 19:
                self.select(tree, key)
                self.toggle()
                return "break"
        self.drag = (key, event.x, event.y)
        self.destination = None

    def target(self, event):
        for tree in (self.projects, self.tasks):
            x = event.x_root - tree.winfo_rootx()
            y = event.y_root - tree.winfo_rooty()
            if 0 <= x < tree.winfo_width() and 0 <= y < tree.winfo_height():
                key = tree.identify_row(y)
                if key:
                    return tree, key
                if tree is self.tasks and y > 40:
                    return self.projects, self.projects.focus()
        return None

    def highlight(self, target):
        if self.destination:
            tree, key = self.destination
            if tree.exists(key):
                tree.item(key, tags=tuple(t for t in tree.item(key, "tags") if t != "drop"))
        self.destination = target
        if target:
            tree, key = target
            tree.item(key, tags=(*tree.item(key, "tags"), "drop"))
            self.hint.configure(text="Переместить в   →   " + tree.item(key, "text"))
        else:
            self.reset_hint()

    def motion(self, event):
        if self.drag:
            key, x, y = self.drag
            if abs(event.x-x) + abs(event.y-y) >= 6:
                self.tasks.configure(cursor="fleur")
                self.highlight(self.target(event))
            return "break"

    def cancel_drag(self):
        if self.drag:
            self.highlight(None)
            self.tasks.configure(cursor="")
            self.drag = None

    def release(self, event):
        if self.drag:
            key = self.drag[0]
            target = self.target(event) if self.destination else None
            self.cancel_drag()
            if target:
                self.move(key, target[1])
if __name__ == "__main__":
    connection = database(Path.home() / ".tasks-gui.sqlite3")
    try:
        window = tk.Tk()
        Tasks(window, connection)
        window.mainloop()
    finally:
        connection.close()
