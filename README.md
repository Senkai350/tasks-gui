# Tasks GUI

A desktop to-do list built with Python 3, Tkinter and SQLite.

Run `python3 tasks.py` from the repository directory. On Windows use
`py tasks.py`. If Tkinter is missing on Debian or Ubuntu, install
`python3-tk`. No pip packages are needed.

1. Click **+ Project** to create your first project.
2. Select a project and click **+ Task**.
3. Select any task and click **+ Subtask**. Repeat to nest deeper.
4. Press Space in the task list or use **Done / Reopen**. Each task has
   its own completion status, independent of its children.

Use the arrows to collapse or expand branches. Deleting a project or task
also deletes its descendants after confirmation. Changes save automatically
to `.tasks-gui.sqlite3` in your home folder. Copy that file with the app
closed to back up your data.

Run `python3 -m unittest -v` for tests. The GUI test needs a display.
