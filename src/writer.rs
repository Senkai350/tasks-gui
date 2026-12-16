use crate::{model::*, Action};
use eframe::egui::Context;
use rusqlite::Connection;
use std::{sync::mpsc, thread};

pub struct Writer {
    tx: Option<mpsc::Sender<Action>>,
    pub results: mpsc::Receiver<(Action, Result<(), String>)>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Writer {
    pub fn start(db: Connection, ctx: Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (send, results) = mpsc::channel();
        let worker = thread::spawn(move || {
            for mut cmd in rx {
                let status = write(&db, &mut cmd).map_err(|e| e.to_string());
                if send.send((cmd, status)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            tx: Some(tx),
            results,
            worker: Some(worker),
        }
    }
    pub fn submit(&self, a: Action) -> bool {
        self.tx.as_ref().unwrap().send(a).is_ok()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn write(db: &Connection, a: &mut Action) -> rusqlite::Result<()> {
    use Action::*;
    match a {
        Toggle(id, value) => {
            db.execute(
                "UPDATE items SET done=? WHERE id=?",
                rusqlite::params![*value, *id],
            )?;
        }
        Move(id, to) => {
            if !relocate(db, *id, *to)? {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
        }
        Save(t) => {
            t.save(db)?;
            if t.id == 0 {
                t.id = db.last_insert_rowid()
            }
        }
        Delete(id) => {
            db.execute("DELETE FROM items WHERE id=?", [*id])?;
        }
        Theme(dark) => {
            db.execute(
                "INSERT OR REPLACE INTO settings VALUES('theme',?)",
                [if *dark { "dark" } else { "light" }],
            )?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queued_checks_are_acknowledged_in_order() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        db.execute_batch("INSERT INTO items(title) VALUES('Project'); INSERT INTO items(parent,title) VALUES(1,'Task')").unwrap();
        let writer = Writer::start(db, Context::default());
        for done in [true, false, true] {
            assert!(writer.submit(Action::Toggle(2, done)));
        }
        for done in [true, false, true] {
            let (cmd, result) = writer
                .results
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            result.unwrap();
            assert!(matches!(cmd,Action::Toggle(2,v) if v==done));
        }
    }
}
