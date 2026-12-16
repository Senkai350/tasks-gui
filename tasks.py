"""A local project and task organizer."""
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
    return db


class Tasks:
    def __init__(self, root, db):
        self.db = db
        root.title("Tasks")
        root.geometry("900x560")
        root.minsize(740, 360)
        style = ttk.Style(root)
        style.theme_use("clam")
        style.configure("Treeview", rowheight=32, foreground="#19314a")
        style.map("Treeview", background=[("selected", "#245d88")])
        style.configure("TButton", padding=6)
        root.columnconfigure(1, weight=1)
        root.rowconfigure(0, weight=1)
        self.projects = self.panel(root, 0, "Projects", [
            ("+ Project", lambda: self.add(None)),
            ("Rename", lambda: self.rename(self.projects)),
            ("Delete", lambda: self.delete(self.projects)),
        ])
        self.tasks = self.panel(root, 1, "Tasks", [
            ("+ Task", lambda: self.add(self.projects)),
            ("+ Subtask", lambda: self.add(self.tasks)),
            ("Done / Reopen", self.toggle),
            ("Rename", lambda: self.rename(self.tasks)),
            ("Delete", lambda: self.delete(self.tasks)),
        ])
        self.tasks.tag_configure("done", foreground="#628475")
        style.map("Treeview", foreground=[("selected", "white")])
        self.tasks.bind("<space>", lambda e: self.toggle())
        self.projects.bind("<<TreeviewSelect>>", lambda e: self.load_tasks())
        self.load_projects()

    def panel(self, root, column, heading, actions):
        frame = ttk.Frame(root, padding=10)
        frame.grid(row=0, column=column, sticky="nsew")
        ttk.Label(frame, text=heading, font=("TkDefaultFont", 16, "bold")).pack(anchor="w", pady=8)
        bar = ttk.Frame(frame)
        bar.pack(fill="x", pady=(0, 10))
        for label, command in actions:
            ttk.Button(bar, text=label, width=-1, command=command).pack(side="left", padx=2)
        tree = ttk.Treeview(frame, show="tree", selectmode="browse")
        tree.column("#0", width=210 if column == 0 else 420)
        scroll = ttk.Scrollbar(frame, command=tree.yview)
        scroll.pack(side="right", fill="y")
        horizontal = ttk.Scrollbar(frame, orient="horizontal", command=tree.xview)
        horizontal.pack(side="bottom", fill="x")
        tree.configure(yscrollcommand=scroll.set, xscrollcommand=horizontal.set)
        tree.pack(fill="both", expand=True)
        return tree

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

    def load_tasks(self):
        tree = self.tasks
        tree.delete(*tree.get_children())
        project = self.projects.focus()
        if not project:
            return
        rows = self.db.execute("""
            WITH RECURSIVE branch(id,parent,title,done) AS (
                SELECT * FROM items WHERE parent = ?
                UNION ALL
                SELECT i.* FROM items i JOIN branch b ON i.parent = b.id
            )
            SELECT * FROM branch ORDER BY id
        """, (project,))
        # Parents are created first, so their tree rows already exist.
        for key, parent, title, done in rows:
            tree.insert("" if str(parent) == project else str(parent), "end",
                        iid=str(key), open=True, text=("☑  " if done else "☐  ") + title,
                        tags=("done" if done else "pending",))
        if tree.get_children():
            self.select(tree, tree.get_children()[0])

    def add(self, source):
        parent = source.focus() if source is not None else None
        if parent == "":
            kind = "project" if source is self.projects else "task"
            messagebox.showinfo("Add", f"Create or select a {kind} first.")
            return
        self.edit(parent)

    def rename(self, tree):
        key = tree.focus()
        if key:
            parent, name = self.db.execute(
                "SELECT parent,title FROM items WHERE id=?", (key,)).fetchone()
            self.edit(parent, key, name)

    def edit(self, parent, key=None, name=""):
        kind = "project" if parent is None else "task"
        title = simpledialog.askstring(("Rename " if key else "New ") + kind,
                                       "Name", initialvalue=name)
        if not title or not title.strip():
            return
        try:
            with self.db:
                if key:
                    self.db.execute("UPDATE items SET title=? WHERE id=?", (title.strip(), key))
                else:
                    key = self.db.execute("INSERT INTO items(parent,title) VALUES (?,?)",
                                          (parent, title.strip())).lastrowid
        except sqlite3.IntegrityError:
            messagebox.showerror("Duplicate project", "Choose a different project name.")
            return
        if parent is None:
            self.load_projects(str(key))
        else:
            self.load_tasks()
            self.select(self.tasks, str(key))

    def toggle(self):
        key = self.tasks.focus()
        if key:
            with self.db:
                self.db.execute("UPDATE items SET done=1-done WHERE id=?", (key,))
            self.load_tasks()
            self.select(self.tasks, key)

    def delete(self, tree):
        key = tree.focus()
        if key and messagebox.askyesno("Delete", f"Delete “{tree.item(key, 'text')}” and all nested tasks?"):
            with self.db:
                self.db.execute("DELETE FROM items WHERE id=?", (key,))
            if tree is self.projects:
                self.load_projects()
            else:
                self.load_tasks()


if __name__ == "__main__":
    connection = database(Path.home() / ".tasks-gui.sqlite3")
    try:
        window = tk.Tk()
        Tasks(window, connection)
        window.mainloop()
    finally:
        connection.close()
