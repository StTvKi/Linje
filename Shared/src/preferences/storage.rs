//! Persist only this window's changes. Keep a separate lock across atomic replacement.
use crate::{file_io, locale::pick as tr};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{fs, io, path::Path};

pub struct Snapshot(serde_json::Result<Value>);

impl Snapshot {
    pub fn new(local: &impl Serialize) -> Self {
        Self(serde_json::to_value(local))
    }

    pub fn save<T: Serialize + DeserializeOwned + Default>(
        &mut self,
        path: &Path,
        local: &T,
    ) -> io::Result<()> {
        self.save_if(path, local, |_, _| true)
    }

    pub fn save_if<T: Serialize + DeserializeOwned>(
        &mut self,
        path: &Path,
        local: &T,
        compatible: impl FnOnce(&T, &T) -> bool,
    ) -> io::Result<()> {
        let before = self
            .0
            .as_ref()
            .map_err(|e| io::Error::other(e.to_string()))?;
        let after = serde_json::to_value(local)?;
        let directory = path.parent().ok_or_else(file_io::changed)?;
        fs::create_dir_all(directory)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join("Settings.lock"))?;
        // Never block the editor indefinitely on a stalled instance.
        let mut tries = 0;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) if tries < 10 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(e) => return Err(e.into()),
            }
        }
        let (mut raw, revision) = match file_io::read(path) {
            Ok((text, rev)) => (serde_json::from_str::<Value>(&text)?, Some(rev)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (after.clone(), None),
            Err(e) => return Err(e),
        };
        if revision.is_some() {
            // Compare typed defaults even if an older file omits those keys.
            let disk = serde_json::from_value::<T>(raw.clone())?;
            if !compatible(&disk, local) {
                return Err(conflict());
            }
            let current = serde_json::to_value(disk)?;
            merge(&mut raw, before, &after, &current)?;
            serde_json::from_value::<T>(raw.clone())?;
        }
        file_io::write_checked(path, &serde_json::to_vec_pretty(&raw)?, revision.as_ref())?;
        self.0 = Ok(after);
        Ok(())
    }
}

fn conflict() -> io::Error {
    io::Error::other(tr(
        "Settings changed in another window. Reopen the app before changing them again.",
        "Innstillingene er endret i et annet vindu. Åpne appen på nytt før du endrer dem igjen.",
    ))
}

fn merge(raw: &mut Value, before: &Value, after: &Value, current: &Value) -> io::Result<()> {
    let out = raw.as_object_mut().ok_or_else(conflict)?;
    let old = before.as_object().ok_or_else(conflict)?;
    let new = after.as_object().ok_or_else(conflict)?;
    for key in old
        .keys()
        .chain(new.keys().filter(|k| !old.contains_key(*k)))
    {
        let (was, want, now) = (old.get(key), new.get(key), current.get(key));
        if was == want || now == want {
            continue;
        }
        if let (Some(a), Some(b), Some(c)) = (was, want, now)
            && a.is_object()
            && b.is_object()
            && c.is_object()
        {
            merge(out.entry(key).or_insert_with(|| c.clone()), a, b, c)?;
        } else if now != was {
            return Err(conflict());
        } else if let Some(value) = want {
            out.insert(key.clone(), value.clone());
        } else {
            out.remove(key);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn concurrent_instances_do_not_lose_fields() {
        let dir = std::env::temp_dir().join(format!("Linje concurrent ø {}", std::process::id()));
        let path = dir.join("Settings.json");
        let barrier = std::sync::Barrier::new(2);
        let pending = std::thread::scope(|scope| {
            let writers = ["a", "b"].map(|field| {
                let path = &path;
                let barrier = &barrier;
                scope.spawn(move || {
                    let mut local = json!({"a":false,"b":false});
                    let mut view = Snapshot::new(&local);
                    local[field] = json!(true);
                    barrier.wait();
                    match view.save(path, &local) {
                        Ok(()) => None,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Some((view, local)),
                        Err(e) => panic!("{e}"),
                    }
                })
            });
            writers.map(|writer| writer.join().unwrap())
        });
        // The editor has a bounded lock wait. On a slow disk the other
        // writer can still be committing when that wait expires.
        assert!(pending.iter().any(Option::is_none));
        for (mut view, local) in pending.into_iter().flatten() {
            view.save(&path, &local).unwrap();
        }
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
            json!({"a":true,"b":true})
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn busy_settings_preserve_disk_and_pending_changes() {
        let dir = std::env::temp_dir().join(format!("Linje locked ø {}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Settings.json");
        let mut view = Snapshot::new(&json!({"a":false,"b":false}));
        let local = json!({"a":true,"b":false});
        let lock = fs::File::create(dir.join("Settings.lock")).unwrap();
        lock.try_lock().unwrap();
        let other = json!({"a":false,"b":true}).to_string();
        fs::write(&path, &other).unwrap();
        assert_eq!(
            view.save(&path, &local).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), other);
        drop(lock);
        view.save(&path, &local).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
            json!({"a":true,"b":true})
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn independent_changes_merge_and_conflicting_edits_preserve_disk() {
        let dir = std::env::temp_dir().join(format!("Linje ø prefs {}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Settings.json");
        let initial = json!({"auto_save":true,"dark":false,"layout":{"size":10}});
        let mut a = Snapshot::new(&initial);
        let mut b = Snapshot::new(&initial);
        let mut disk = initial.clone();
        disk["future"] = json!(42);
        fs::write(&path, disk.to_string()).unwrap();
        let mut first = initial.clone();
        first["auto_save"] = json!(false);
        first["layout"]["size"] = json!(11);
        a.save(&path, &first).unwrap();
        let mut second = initial.clone();
        second["dark"] = json!(true);
        b.save(&path, &second).unwrap();
        let data = fs::read(&path).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&data).unwrap(),
            json!({"auto_save":false,"dark":true,"layout":{"size":11},"future":42})
        );
        second["layout"]["size"] = json!(12);
        assert!(b.save(&path, &second).is_err());
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::write(&path, "broken").unwrap();
        assert!(b.save(&path, &second).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        fs::remove_dir_all(dir).unwrap();
    }
}
