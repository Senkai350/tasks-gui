import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tasks import Tasks, database, tk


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

    @patch("tasks.simpledialog.askstring", side_effect=["A", "One", "Two", "Three", "B", "Edited"])
    def test_gui(self, prompt):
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
        self.assertEqual(app.tasks.item("4", "text"), "☑  Edited")
        with patch("tasks.messagebox.askyesno", return_value=True):
            app.select(app.tasks, "3")
            app.delete(app.tasks)
        self.assertFalse(app.tasks.exists("4"))
        self.assertTrue(app.tasks.exists("2"))
