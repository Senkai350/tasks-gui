import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tasks import details, move_task, Tasks, database, tk


class TaskTests(unittest.TestCase):
    def test_storage(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "test.db"
            db = database(path)
            with db:
                db.executemany("INSERT INTO items(parent,title) VALUES (?,?)",
                               [(None, "A"), (1, "Task"), (2, "Child"), (None, "B")])
            db.close()
            db = database(path)
            self.addCleanup(db.close)
            self.assertEqual(db.execute("SELECT parent FROM items WHERE id=3").fetchone(), (2,))
            db.execute("DELETE FROM items WHERE id=1")
            self.assertEqual(db.execute("SELECT title FROM items").fetchall(), [("B",)])

    @patch("tasks.Editor")
    def test_gui(self, prompt):
        prompt.side_effect = [unittest.mock.Mock(result=details(name)) for name in ("A","One","Two","Three","B","Edited")]
        try:
            root = tk.Tk()
        except tk.TclError as error:
            self.skipTest(str(error))
        self.addCleanup(root.destroy)
        db = database(":memory:")
        self.addCleanup(db.close)
        app = Tasks(root, db)
        app.add(None)
        root.update()
        app.add(app.projects)
        app.add(app.tasks)
        app.add(app.tasks)
        app.toggle()
        app.add(None)
        root.update()
        self.assertFalse(app.tasks.get_children())
        app.select(app.projects, "1")
        root.update()
        self.assertEqual(app.tasks.parent("4"), "3")
        self.assertEqual(app.tasks.parent("3"), "2")
        app.select(app.tasks, "4")
        app.rename(app.tasks)
        self.assertEqual(app.tasks.item("4", "text"), "☑   Edited")
        with patch("tasks.messagebox.askyesno", return_value=True):
            app.select(app.tasks, "3")
            app.delete(app.tasks)
        self.assertFalse(app.tasks.exists("4"))
        self.assertTrue(app.tasks.exists("2"))

    def test_move_and_details(self):
        db = database(":memory:")
        self.addCleanup(db.close)
        db.executemany("INSERT INTO items(parent,title) VALUES (?,?)",
                       [(None, "A"), (1, "First"), (2, "Child"), (1, "Last")])
        self.assertTrue(move_task(db, 2, 4))
        self.assertFalse(move_task(db, 4, 3))
        self.assertFalse(move_task(db, 2, 2))
        self.assertFalse(move_task(db, 1, 3))
        self.assertEqual(details("Test", "1,5", "a, #b, a", "01.03.2027", 3),
                         ("Test", 1.5, "a, b", "2027-03-01", 3))
        with self.assertRaises(ValueError):
            details("Test", "-1")
        with self.assertRaises(ValueError):
            details("Test", due="31.02.2027")

    def test_drag(self):
        try:
            root = tk.Tk()
        except tk.TclError as error:
            self.skipTest(str(error))
        self.addCleanup(root.destroy)
        db = database(":memory:")
        self.addCleanup(db.close)
        db.executemany("INSERT INTO items(parent,title) VALUES (?,?)",
                       [(None, "A"), (1, "First"), (2, "Child"), (1, "Last")])
        app = Tasks(root, db)
        root.update()
        tree = app.tasks
        y = tree.bbox("2")[1]+15
        end = tree.bbox("4")[1]+15
        tree.event_generate("<ButtonPress-1>", x=90, y=y)
        tree.event_generate("<B1-Motion>", x=90, y=end)
        tree.event_generate("<ButtonRelease-1>", x=90, y=end)
        root.update()
        self.assertEqual(tree.parent("2"), "4")
        self.assertEqual(tree.parent("3"), "2")
        app.promote()
        self.assertEqual(tree.parent("2"), "")
        app.change_theme()
        self.assertEqual(db.execute("SELECT value FROM settings").fetchone(), ("light",))
        root.update()
        tree.event_generate("<ButtonPress-1>", x=52, y=tree.bbox("3")[1]+21)
        tree.event_generate("<ButtonRelease-1>", x=52, y=tree.bbox("3")[1]+21)
        self.assertTrue(tree.item("3", "text").startswith("☑"))

    def test_editor(self):
        from tasks import Editor
        try:
            root = tk.Tk()
        except tk.TclError as error:
            self.skipTest(str(error))
        self.addCleanup(root.destroy)
        db = database(":memory:")
        self.addCleanup(db.close)
        Tasks(root, db)
        root.update()
        root.after(100, lambda: next(w for w in root.winfo_children() if isinstance(w, Editor)).ok())
        result = Editor(root, "Edit", ("Test", 2.5, "a, b", "2027-01-01", 3), False).result
        self.assertEqual(result, ("Test", 2.5, "a, b", "2027-01-01", 3))

    def test_upgrade(self):
        import sqlite3
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "old.db"
            db = sqlite3.connect(path)
            db.executescript("""
                CREATE TABLE items(id INTEGER PRIMARY KEY, parent INTEGER, title TEXT, done INTEGER);
                INSERT INTO items VALUES (1,NULL,'Project',0),(2,1,'Task',1);
            """)
            db.close()
            db = database(path)
            self.addCleanup(db.close)
            self.assertEqual(db.execute("SELECT title,done,priority FROM items WHERE id=2").fetchone(),
                             ("Task", 1, 1))
