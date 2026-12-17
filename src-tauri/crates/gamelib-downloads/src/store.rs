//! The persisted half of the download manager: the `store/download-manager` row, over the one store
//! owner ([`gamelib_store::host::Store`], D-13).
//!
//! Two keys, `queue` and `finished`, each an array of queue elements. Elements are handed out and
//! taken back as [`Json`], never as a struct, so an unknown key at any depth is kept where it was
//! (FND-06). The renderer's store mirror and a rollback to the previous build read the same file.

use std::io;
use std::sync::Arc;

use gamelib_store::host::Store;
use gamelib_store::json::Json;

/// The store table key of the row this crate owns.
pub const ROW_KEY: &str = "store/download-manager";

const QUEUE: &str = "queue";
const FINISHED: &str = "finished";

/// One write a [`DownloadStore`] has made.
#[derive(Debug, Clone, Copy)]
pub enum StoreWrite<'a> {
    Set { key: &'a str, value: &'a Json },
    Delete { key: &'a str },
}

type WriteObserver = Arc<dyn Fn(StoreWrite<'_>) + Send + Sync>;

/// The download manager's row. Cheap to clone: it shares the host's open [`Store`].
#[derive(Clone)]
pub struct DownloadStore {
    store: Arc<Store>,
    observer: Option<WriteObserver>,
}

impl DownloadStore {
    /// Wraps the open [`ROW_KEY`] row. The caller opens it from its one `StoreHost`.
    pub fn new(store: Arc<Store>) -> DownloadStore {
        DownloadStore {
            store,
            observer: None,
        }
    }

    /// Calls `observer` after every write this makes, on the writing thread. Unlike a
    /// [`Store::on_change`] listener it also hears a set of the value the key already holds, which
    /// is what the golden replays compare.
    pub fn observed(
        mut self,
        observer: impl Fn(StoreWrite<'_>) + Send + Sync + 'static,
    ) -> DownloadStore {
        self.observer = Some(Arc::new(observer));
        self
    }

    /// Whether the row holds a `queue` key at all (the TS `downloadManager.has('queue')`).
    pub fn has_queue(&self) -> bool {
        self.store.get(QUEUE).is_some()
    }

    fn set(&self, key: &str, elements: &[Json]) -> io::Result<()> {
        let value = Json::Arr(elements.to_vec());
        self.store.set(key, value.clone())?;
        if let Some(observer) = &self.observer {
            observer(StoreWrite::Set { key, value: &value });
        }
        Ok(())
    }

    /// `(queue, finished)` as persisted. A key that is absent, or that holds something other than
    /// an array (a hand-edited file, T-93-03), is an empty list. Elements are returned as they are;
    /// a malformed one is for the accessors in `element` to answer `None` about.
    pub fn load(&self) -> (Vec<Json>, Vec<Json>) {
        (self.list(QUEUE), self.list(FINISHED))
    }

    /// The finished history as persisted now. The renderer clears it through the same store, so a
    /// reader takes it from here and not from a copy of its own.
    pub fn finished(&self) -> Vec<Json> {
        self.list(FINISHED)
    }

    fn list(&self, key: &str) -> Vec<Json> {
        match self.store.get(key) {
            Some(Json::Arr(items)) => items,
            _ => Vec::new(),
        }
    }

    /// Writes the queue (the TS `downloadManager.set('queue', elements)`).
    pub fn save_queue(&self, elements: &[Json]) -> io::Result<()> {
        self.set(QUEUE, elements)
    }

    /// Writes the queue after a removal, as one atomic write: the file always holds either the old
    /// queue or the new one. The observer hears the delete and the set the TS `removeFromQueue`
    /// made, both after the write.
    pub fn clear_then_save_queue(&self, elements: &[Json]) -> io::Result<()> {
        let value = Json::Arr(elements.to_vec());
        self.store.set(QUEUE, value.clone())?;
        if let Some(observer) = &self.observer {
            observer(StoreWrite::Delete { key: QUEUE });
            observer(StoreWrite::Set {
                key: QUEUE,
                value: &value,
            });
        }
        Ok(())
    }

    /// Writes the finished history (the TS `downloadManager.set('finished', elements)`).
    pub fn save_finished(&self, elements: &[Json]) -> io::Result<()> {
        self.set(FINISHED, elements)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_store::atomic::write_atomic;
    use gamelib_store::host::{StoreHost, Writer};
    use gamelib_store::json;
    use gamelib_store::table::row_for_key;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    fn open(host: &StoreHost, path: &Path) -> DownloadStore {
        let row = row_for_key(ROW_KEY).expect("the store table lists the row");
        DownloadStore::new(host.open_row(row, path.to_path_buf()).expect("row opens"))
    }

    fn file_in(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("download-manager.json")
    }

    fn parse(text: &str) -> Json {
        json::parse(text.as_bytes()).expect("fixture parses")
    }

    fn element() -> Json {
        // `zFuture` sits between known keys and `aFuture` inside `params`, so both a dropped key
        // and a re-sorted one would show.
        parse(
            r#"{"type":"install","zFuture":{"b":1,"a":[2.5,null]},"params":{"appName":"g1","aFuture":"kept","runner":"gog"},"addToQueueTime":1,"startTime":2,"endTime":3}"#,
        )
    }

    #[test]
    fn an_absent_file_loads_as_two_empty_lists() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&StoreHost::new(), &file_in(&dir));
        assert_eq!(store.load(), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_row_with_no_keys_loads_as_two_empty_lists() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file_in(&dir), "{}").unwrap();
        let store = open(&StoreHost::new(), &file_in(&dir));
        assert_eq!(store.load(), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_non_array_key_loads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file_in(&dir), r#"{"queue":"nope","finished":{"a":1}}"#).unwrap();
        let store = open(&StoreHost::new(), &file_in(&dir));
        assert_eq!(store.load(), (Vec::new(), Vec::new()));
    }

    #[test]
    fn unknown_keys_survive_a_save_and_a_reopen_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(&dir);
        let store = open(&StoreHost::new(), &path);
        store.save_queue(&[element()]).unwrap();
        store.save_finished(&[element()]).unwrap();

        // A second host reads the bytes back from disk, not the first one's memory.
        let (queue, finished) = open(&StoreHost::new(), &path).load();
        assert_eq!(queue, vec![element()]);
        assert_eq!(finished, vec![element()]);
        assert_eq!(
            queue[0].to_value().to_string(),
            element().to_value().to_string()
        );
    }

    #[test]
    fn a_loaded_element_is_saved_back_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(&dir);
        open(&StoreHost::new(), &path)
            .save_queue(&[element()])
            .unwrap();
        let before = std::fs::read(&path).unwrap();

        // Saved into a second, empty file, so the bytes are really written again (setting an equal
        // value writes nothing, and a remove and set moves the key behind the envelope).
        let (queue, _) = open(&StoreHost::new(), &path).load();
        let copy = dir.path().join("copy.json");
        open(&StoreHost::new(), &copy).save_queue(&queue).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), before);
    }

    // A removal runs on every completed or cancelled download. Written as a remove and then a set,
    // a kill or a failure between the two left no queue on disk at all (93 review WR-03).
    #[test]
    fn a_save_after_a_removal_is_one_write_that_holds_the_new_queue() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(&dir);
        let writes: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = writes.clone();
        let writer: Writer = Arc::new(move |path, bytes, durability| {
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(bytes).into_owned());
            write_atomic(path, bytes, durability)
        });
        let heard: Arc<Mutex<Vec<String>>> = Arc::default();
        let events = heard.clone();
        let store = open(&StoreHost::with_writer(writer), &path).observed(move |write| {
            events.lock().unwrap().push(match write {
                StoreWrite::Set { key, .. } => format!("set {key}"),
                StoreWrite::Delete { key } => format!("delete {key}"),
            });
        });

        let other = parse(r#"{"params":{"appName":"g2","runner":"nile"}}"#);
        store.save_queue(&[element(), other.clone()]).unwrap();
        writes.lock().unwrap().clear();
        heard.lock().unwrap().clear();

        store
            .clear_then_save_queue(std::slice::from_ref(&other))
            .unwrap();

        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(
            parse(&writes[0]).get("queue"),
            Some(&Json::Arr(vec![other]))
        );
        assert_eq!(*heard.lock().unwrap(), ["delete queue", "set queue"]);
    }

    #[test]
    fn a_failed_save_after_a_removal_leaves_the_queue_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(&dir);
        let other = parse(r#"{"params":{"appName":"g2","runner":"nile"}}"#);
        let before = vec![element(), other.clone()];
        open(&StoreHost::new(), &path).save_queue(&before).unwrap();

        let writer: Writer = Arc::new(|_, _, _| Err(io::Error::other("disk full")));
        let heard: Arc<Mutex<usize>> = Arc::default();
        let events = heard.clone();
        let store = open(&StoreHost::with_writer(writer), &path)
            .observed(move |_| *events.lock().unwrap() += 1);

        assert!(store
            .clear_then_save_queue(std::slice::from_ref(&other))
            .is_err());
        assert_eq!(store.load().0, before);
        assert_eq!(open(&StoreHost::new(), &path).load().0, before);
        assert_eq!(*heard.lock().unwrap(), 0);
    }
}
