//! Per-launch in-memory storage for the bootstrap host before a verified data
//! root exists. It only displaces NSH's built-in storage backend; it is not a
//! sandbox for arbitrary `data_dir` writes.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use nsh_core::storage::{StorageBackend, StorageChange};

pub(super) fn new_startup_storage() -> Arc<dyn StorageBackend> {
    Arc::new(StartupStorage::new())
}

struct StartupStorage {
    entries: Mutex<BTreeMap<String, String>>,
}

impl StartupStorage {
    fn new() -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    fn lock_entries(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, String>>, String> {
        // A panicked writer must not turn later reads or writes into panics or
        // into a silently reset store; surface poisoning as an explicit error.
        self.entries
            .lock()
            .map_err(|_| "startup storage lock poisoned".to_owned())
    }
}

impl StorageBackend for StartupStorage {
    fn load(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(self.lock_entries()?.clone())
    }

    fn write(&self, change: StorageChange) -> Result<(), String> {
        let mut entries = self.lock_entries()?;
        match change {
            StorageChange::Set(key, value) => {
                entries.insert(key, value);
            }
            StorageChange::Remove(key) => {
                entries.remove(&key);
            }
            StorageChange::Clear => entries.clear(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use nsh_core::storage::StorageBackend;

    use super::{StartupStorage, new_startup_storage};

    fn set(key: &str, value: &str) -> nsh_core::storage::StorageChange {
        nsh_core::storage::StorageChange::Set(key.to_owned(), value.to_owned())
    }

    #[test]
    fn factory_starts_empty_and_load_returns_a_clone() {
        let storage = new_startup_storage();
        assert!(storage.load().unwrap().is_empty());

        storage.write(set("key", "value")).unwrap();
        let mut loaded = storage.load().unwrap();
        assert_eq!(loaded.get("key").map(String::as_str), Some("value"));

        loaded.insert("key".to_owned(), "changed".to_owned());
        loaded.insert("new".to_owned(), "local".to_owned());
        assert_eq!(
            storage.load().unwrap(),
            [("key".to_owned(), "value".to_owned())]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn set_overwrites_and_remove_missing_is_a_no_op() {
        let storage = new_startup_storage();
        storage.write(set("key", "first")).unwrap();
        storage.write(set("key", "second")).unwrap();
        storage.write(set("kept", "stay")).unwrap();
        assert_eq!(storage.load().unwrap()["key"], "second");

        storage
            .write(nsh_core::storage::StorageChange::Remove(
                "missing".to_owned(),
            ))
            .unwrap();
        let after_missing = storage.load().unwrap();
        assert_eq!(after_missing.get("key").map(String::as_str), Some("second"));
        assert_eq!(after_missing.get("kept").map(String::as_str), Some("stay"));

        storage
            .write(nsh_core::storage::StorageChange::Remove("key".to_owned()))
            .unwrap();
        let after_remove = storage.load().unwrap();
        assert_eq!(after_remove.len(), 1);
        assert!(!after_remove.contains_key("key"));
        assert_eq!(after_remove.get("kept").map(String::as_str), Some("stay"));
    }

    #[test]
    fn clear_works_for_empty_and_non_empty_storage() {
        let storage = new_startup_storage();
        storage
            .write(nsh_core::storage::StorageChange::Clear)
            .unwrap();
        assert!(storage.load().unwrap().is_empty());

        storage.write(set("a", "1")).unwrap();
        storage.write(set("b", "2")).unwrap();
        storage
            .write(nsh_core::storage::StorageChange::Clear)
            .unwrap();
        assert!(storage.load().unwrap().is_empty());
    }

    #[test]
    fn two_factories_have_independent_contents() {
        let first = new_startup_storage();
        let second = new_startup_storage();
        first.write(set("key", "first")).unwrap();

        assert_eq!(
            first.load().unwrap().get("key").map(String::as_str),
            Some("first")
        );
        assert!(second.load().unwrap().is_empty());
    }

    #[test]
    fn cloned_arc_shares_and_concurrent_writes_do_not_lose_keys() {
        let storage = new_startup_storage();
        let barrier = Arc::new(std::sync::Barrier::new(3));
        let mut handles = Vec::new();

        for worker in 0..2 {
            let storage = Arc::clone(&storage);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                barrier.wait();
                for index in 0..128 {
                    storage
                        .write(set(
                            &format!("{worker}-{index}"),
                            &format!("value-{worker}-{index}"),
                        ))
                        .unwrap();
                }
            }));
        }

        barrier.wait();
        for handle in handles {
            handle.join().unwrap();
        }

        let loaded = storage.load().unwrap();
        assert_eq!(loaded.len(), 256);
        assert_eq!(loaded["0-127"], "value-0-127");
        assert_eq!(loaded["1-127"], "value-1-127");
    }

    #[test]
    fn poisoned_mutex_returns_errors_for_load_and_write_without_panicking() {
        let storage = Arc::new(StartupStorage::new());
        let poisoned = Arc::clone(&storage);
        let panic_result = thread::spawn(move || {
            let _guard = poisoned.entries.lock().unwrap();
            panic!("poison startup storage for test");
        })
        .join();
        assert!(panic_result.is_err());

        assert_eq!(storage.load().unwrap_err(), "startup storage lock poisoned");
        assert_eq!(
            storage.write(set("key", "value")).unwrap_err(),
            "startup storage lock poisoned"
        );
    }
}
