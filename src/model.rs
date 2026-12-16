use chrono::NaiveDate;
use rusqlite::{params, Connection, Result};
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
pub struct Item {
    pub id: i64,
    pub parent: Option<i64>,
    pub title: String,
    pub done: bool,
    pub hours: String,
    pub tags: String,
    pub due: String,
    pub priority: usize,
    pub notes: String,
}

pub const LEVELS: [&str; 4] = ["Низкий", "Обычный", "Высокий", "Срочный"];

pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA foreign_keys=ON;
 CREATE TABLE IF NOT EXISTS items(id INTEGER PRIMARY KEY AUTOINCREMENT,parent INTEGER REFERENCES items(id) ON DELETE CASCADE,title TEXT NOT NULL,done INTEGER DEFAULT 0);
 CREATE INDEX IF NOT EXISTS children ON items(parent);
 CREATE UNIQUE INDEX IF NOT EXISTS project_names ON items(title COLLATE NOCASE) WHERE parent IS NULL;
 CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT);")?;
    for (name, kind) in [
        ("hours", "REAL"),
        ("tags", "TEXT"),
        ("due", "TEXT"),
        ("priority", "INTEGER DEFAULT 1"),
        ("notes", "TEXT"),
    ] {
        if !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('items') WHERE name=?)",
            [name],
            |r| r.get::<_, bool>(0),
        )? {
            db.execute(&format!("ALTER TABLE items ADD COLUMN {name} {kind}"), [])?;
        }
    }
    Ok(())
}

impl Item {
    pub fn validate(&mut self) -> Result<(), String> {
        self.title = self.title.trim().to_owned();
        if self.title.is_empty() {
            return Err("Введите название".into());
        }
        self.hours = self.hours.trim().replace(',', ".");
        if !self.hours.is_empty()
            && !self
                .hours
                .parse::<f64>()
                .is_ok_and(|v| v.is_finite() && v >= 0.)
        {
            return Err("Введите часы, например 1,5".into());
        }
        self.due = self.due.trim().into();
        if !self.due.is_empty() {
            self.due = NaiveDate::parse_from_str(&self.due, "%Y-%m-%d")
                .or_else(|_| NaiveDate::parse_from_str(&self.due, "%d.%m.%Y"))
                .map_err(|_| "Дата в формате ДД.ММ.ГГГГ")?
                .to_string();
        }
        let mut seen = HashSet::new();
        self.tags = self
            .tags
            .split(',')
            .map(|s| s.trim().trim_start_matches('#'))
            .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(())
    }
    pub fn save(&self, db: &Connection) -> Result<()> {
        let args = params![
            self.parent,
            self.title,
            self.hours.parse::<f64>().ok(),
            self.tags,
            (!self.due.is_empty()).then_some(&self.due),
            self.priority as i64,
            self.notes
        ];
        if self.id == 0 {
            db.execute("INSERT INTO items(parent,title,hours,tags,due,priority,notes) VALUES(?,?,?,?,?,?,?)",args)?;
        } else {
            db.execute(
                "UPDATE items SET title=?,hours=?,tags=?,due=?,priority=?,notes=? WHERE id=?",
                params![
                    self.title,
                    self.hours.parse::<f64>().ok(),
                    self.tags,
                    (!self.due.is_empty()).then_some(&self.due),
                    self.priority as i64,
                    self.notes,
                    self.id
                ],
            )?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Tree {
    pub items: HashMap<i64, Item>,
    pub children: HashMap<i64, Vec<i64>>,
}
impl Tree {
    pub fn load(db: &Connection) -> Result<Self> {
        let mut tree = Self::default();
        let mut q=db.prepare("SELECT id,parent,title,done,hours,coalesce(tags,''),coalesce(due,''),priority,coalesce(notes,'') FROM items ORDER BY id")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let t = Item {
                id: r.get(0)?,
                parent: r.get(1)?,
                title: r.get(2)?,
                done: r.get(3)?,
                hours: r
                    .get::<_, Option<f64>>(4)?
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                tags: r.get(5)?,
                due: r.get(6)?,
                priority: r.get::<_, i64>(7)?.clamp(0, 3) as usize,
                notes: r.get(8)?,
            };
            tree.children
                .entry(t.parent.unwrap_or(0))
                .or_default()
                .push(t.id);
            tree.items.insert(t.id, t);
        }
        Ok(tree)
    }
    pub fn kids(&self, id: i64) -> &[i64] {
        self.children
            .get(&id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn branch(&self, project: i64) -> Vec<(i64, usize)> {
        let mut stack = vec![(project, 0)];
        let mut out = vec![];
        while let Some((id, d)) = stack.pop() {
            if d > 0 {
                out.push((id, d - 1))
            }
            stack.extend(self.kids(id).iter().rev().map(|&child| (child, d + 1)));
        }
        out
    }
}
pub fn relocate(db: &Connection, id: i64, to: i64) -> Result<bool> {
    Ok(db.execute("UPDATE items SET parent=?1 WHERE id=?2 AND parent IS NOT NULL AND id NOT IN
 (WITH RECURSIVE path(id) AS (SELECT ?1 UNION SELECT parent FROM items JOIN path ON items.id=path.id WHERE parent IS NOT NULL) SELECT id FROM path)",[to,id])?==1)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sqlite_version_and_task_round_trip() -> Result<()> {
        assert!(rusqlite::version_number() >= 3_054_000);
        let db = Connection::open_in_memory()?;
        init(&db)?;
        db.execute("INSERT INTO items(title) VALUES ('Project')", [])?;
        let mut t = Item {
            title: "Задача".into(),
            parent: Some(1),
            priority: 3,
            ..Default::default()
        };
        t.save(&db)?;
        t.id = db.last_insert_rowid();
        assert_eq!(Tree::load(&db)?.items[&t.id].priority, 3);
        t.priority = 0;
        t.save(&db)?;
        assert_eq!(Tree::load(&db)?.items[&t.id].priority, 0);
        Ok(())
    }
    #[test]
    fn upgrade_and_move() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY,parent INTEGER REFERENCES items(id) ON DELETE CASCADE,title TEXT,done INTEGER DEFAULT 0);
 INSERT INTO items VALUES(1,NULL,'A',0),(2,1,'X',1),(3,2,'Y',0),(4,1,'Z',0);")?;
        init(&db)?;
        init(&db)?;
        let mut ui_tree = Tree::load(&db)?;
        assert!(ui_tree.allowed(2, 4));
        ui_tree.attach(2, 4);
        assert!(!ui_tree.allowed(4, 3));
        assert!(!ui_tree.allowed(2, 2));
        assert!(relocate(&db, 2, 4)?);
        assert!(!relocate(&db, 4, 3)?);
        assert!(!relocate(&db, 2, 2)?);
        let tree = Tree::load(&db)?;
        assert_eq!(tree.branch(1), ui_tree.branch(1));
        assert_eq!(tree.branch(1), vec![(4, 0), (2, 1), (3, 2)]);
        assert!(tree.items[&2].done);
        db.execute("DELETE FROM items WHERE id=4", [])?;
        assert!(Tree::load(&db)?.branch(1).is_empty());
        Ok(())
    }
    #[test]
    fn fields() {
        let mut t = Item {
            title: " Тест ".into(),
            hours: "1,5".into(),
            tags: "#Дом, дом, ещё".into(),
            due: "29.02.2024".into(),
            ..Default::default()
        };
        t.validate().unwrap();
        assert_eq!(t.tags, "Дом, ещё");
        assert_eq!(t.hours, "1.5");
        assert_eq!(t.due, "2024-02-29");
        t.due = "31.02.2024".into();
        assert!(t.validate().is_err());
    }
}

impl Tree {
    pub fn allowed(&self, source: i64, target: i64) -> bool {
        if self.items.get(&source).and_then(|t| t.parent).is_none() {
            return false;
        }
        let mut cursor = Some(target);
        while let Some(id) = cursor {
            if id == source {
                return false;
            }
            let Some(t) = self.items.get(&id) else {
                return false;
            };
            cursor = t.parent;
        }
        true
    }
    pub fn attach(&mut self, id: i64, parent: i64) {
        let t = self.items.get_mut(&id).unwrap();
        if let Some(old) = t.parent.replace(parent) {
            if let Some(ids) = self.children.get_mut(&old) {
                ids.retain(|v| *v != id)
            }
        }
        let ids = self.children.entry(parent).or_default();
        ids.insert(ids.partition_point(|v| *v < id), id);
    }
    pub fn remove(&mut self, id: i64) {
        let parent = self.items[&id].parent.unwrap_or(0);
        self.children.get_mut(&parent).unwrap().retain(|v| *v != id);
        let mut stack = vec![id];
        while let Some(key) = stack.pop() {
            self.items.remove(&key);
            stack.extend(self.children.remove(&key).unwrap_or_default());
        }
    }
}
