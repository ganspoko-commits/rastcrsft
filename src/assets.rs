//! Project-local resources. JNI only receives commands, metadata and small previews.
use crate::{patch, STOP};
use anyhow::{anyhow, ensure, Result};
use bevy_ecs::prelude::Resource;
use lru::LruCache;
use serde_json::json;
use sha2::{Digest, Sha256};
#[cfg(any(target_os = "android", test))]
use std::io::Write;
use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::{Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
};

const CHUNK: usize = 65536;
const MIB: usize = 1024 * 1024;
type Bytes = Arc<Vec<u8>>;
#[derive(PartialEq, Eq, Clone, Copy)]
struct Stamp(u64, u64, i64, i64);
fn stamp(m: Metadata) -> Result<Stamp> {
    ensure!(m.is_file(), "Нужен обычный файл");
    Ok(Stamp(m.ino(), m.len(), m.ctime(), m.ctime_nsec()))
}

struct Job {
    stamp: Stamp,
    result: Mutex<Option<Result<Bytes, String>>>,
    done: Condvar,
    cancelled: AtomicBool,
    progress: AtomicU64,
}
impl Job {
    fn new(stamp: Stamp) -> Self {
        Self {
            stamp,
            result: Mutex::new(None),
            done: Condvar::new(),
            cancelled: AtomicBool::new(false),
            progress: AtomicU64::new(0),
        }
    }
    fn finish(&self, r: Result<Bytes, String>) {
        let mut slot = self.result.lock().unwrap();
        if slot.is_none() {
            *slot = Some(r);
            self.done.notify_all();
        }
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.finish(Err("Загрузка отменена".into()));
    }
    fn wait(&self) -> Result<Bytes> {
        let mut slot = self.result.lock().unwrap();
        while slot.is_none() {
            if STOP.load(Ordering::Relaxed) {
                anyhow::bail!("Остановлено")
            }
            slot = self
                .done
                .wait_timeout(slot, std::time::Duration::from_millis(50))
                .unwrap()
                .0;
        }
        slot.as_ref().unwrap().clone().map_err(|s| anyhow!(s))
    }
    fn fetch(&self, path: &Path) -> Result<Bytes> {
        let mut f = File::open(path)?;
        ensure!(stamp(f.metadata()?)? == self.stamp, "Файл изменился");
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(self.stamp.1 as usize)?;
        let mut buf = [0; CHUNK];
        while (bytes.len() as u64) < self.stamp.1 {
            ensure!(!self.cancelled.load(Ordering::Relaxed), "Отмена");
            let n = f.read(&mut buf)?;
            ensure!(
                n != 0 && bytes.len() + n <= self.stamp.1 as usize,
                "Файл изменился"
            );
            bytes.extend_from_slice(&buf[..n]);
            self.progress.store(bytes.len() as u64, Ordering::Relaxed);
        }
        ensure!(stamp(fs::metadata(path)?)? == self.stamp, "Файл изменился");
        Ok(Arc::new(bytes))
    }
}
struct State {
    cache: LruCache<String, (Stamp, Bytes)>,
    bytes: usize,
    budget: usize,
    jobs: HashMap<String, (i64, Arc<Job>)>,
    running: bool,
    hits: u64,
    misses: u64,
    merged: u64,
    evictions: u64,
    last_error: Option<String>,
}
impl State {
    fn remove(&mut self, name: &str) -> bool {
        let mut removed = false;
        if let Some((_, data)) = self.cache.pop(name) {
            self.bytes -= data.len();
            removed = true;
        }
        if let Some((_, j)) = self.jobs.remove(name) {
            j.cancel();
            removed = true;
        }
        removed
    }
    fn trim(&mut self, needed: usize) {
        while self.bytes > self.budget.saturating_sub(needed) {
            if let Some((_, (_, bytes))) = self.cache.pop_lru() {
                self.bytes -= bytes.len();
                self.evictions += 1;
            } else {
                break;
            }
        }
    }
    fn cancel_all(&mut self) {
        for (_, (_, j)) in self.jobs.drain() {
            j.cancel()
        }
    }
}

#[derive(Resource, Clone)]
pub struct Assets {
    root: PathBuf,
    state: Arc<Mutex<State>>,
}
static CURRENT: Mutex<Option<Assets>> = Mutex::new(None);
pub fn relieve_pressure() {
    if let Some(manager) = CURRENT.lock().unwrap().as_ref() {
        let mut state = manager.state.lock().unwrap();
        state.cache.clear();
        state.bytes = 0;
    }
}

pub fn invalidate_project(root: &Path) {
    if let Some(active) = CURRENT.lock().unwrap().as_ref().filter(|a| a.root == root) {
        active.clear();
    }
}

pub fn project(root: &Path) -> Assets {
    let mut entry = CURRENT.lock().unwrap();
    if let Some(old) = entry.as_ref() {
        if old.root == root {
            return old.clone();
        }
        // Retire speculative preloads only. A synchronous reader may still
        // be waiting on a job promoted from the preload queue.
        let mut state = old.state.lock().unwrap();
        state.jobs.retain(|_, (priority, job)| {
            if *priority == i64::MAX {
                return true;
            }
            job.cancel();
            false
        });
        state.cache.clear();
        state.bytes = 0;
    }
    let budget = fs::read_to_string(root.join(".resource-limit"))
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(16 * MIB);
    let assets = Assets::new(root, budget);
    *entry = Some(assets.clone());
    assets
}

impl Assets {
    fn new(root: &Path, budget: usize) -> Self {
        Self {
            root: root.to_owned(),
            state: Arc::new(Mutex::new(State {
                cache: LruCache::unbounded(),
                bytes: 0,
                budget,
                jobs: HashMap::new(),
                running: false,
                hits: 0,
                misses: 0,
                merged: 0,
                evictions: 0,
                last_error: None,
            })),
        }
    }
    fn path(&self, name: &str) -> Result<PathBuf> {
        patch::path(&self.root, name)
    }
    fn size(&self, name: &str) -> Result<u64> {
        Ok(stamp(fs::metadata(self.path(name)?)?)?.1)
    }
    fn request(&self, name: &str, priority: i64) -> Result<Arc<Job>> {
        let tag = stamp(fs::metadata(self.path(name)?)?)?;
        let mut s = self.state.lock().unwrap();
        if let Some((old, data)) = s.cache.get(name) {
            if *old == tag {
                let job = Arc::new(Job::new(tag));
                job.finish(Ok(data.clone()));
                s.hits += 1;
                return Ok(job);
            }
        }
        if let Some((rank, j)) = s.jobs.get_mut(name) {
            if j.stamp == tag {
                *rank = (*rank).max(priority);
                let j = j.clone();
                s.merged += 1;
                return Ok(j);
            }
        }
        s.remove(name);
        ensure!(
            s.budget > 0 && tag.1 <= s.budget as u64,
            "Файл больше бюджета кеша. Используйте asset_read или asset_stream"
        );
        let job = Arc::new(Job::new(tag));
        s.misses += 1;
        s.jobs.insert(name.into(), (priority, job.clone()));
        if !s.running {
            s.running = true;
            let manager = self.clone();
            if let Err(e) = thread::Builder::new()
                .name("base-assets".into())
                .spawn(move || manager.worker())
            {
                s.running = false;
                s.remove(name);
                return Err(e.into());
            }
        }
        Ok(job)
    }
    // A single worker bounds peak staging memory. Foreground reads have priority over preloads.
    fn worker(&self) {
        loop {
            let (name, job) = {
                let mut s = self.state.lock().unwrap();
                let Some((name, (_, j))) = s.jobs.iter().max_by_key(|(_, v)| v.0) else {
                    s.running = false;
                    return;
                };
                (name.clone(), j.clone())
            };
            let result = self
                .path(&name)
                .and_then(|p| job.fetch(&p))
                .map_err(|e| e.to_string());
            let mut s = self.state.lock().unwrap();
            if !s.jobs.get(&name).is_some_and(|(_, j)| Arc::ptr_eq(j, &job)) {
                continue;
            }
            s.jobs.remove(&name);
            match &result {
                Ok(data) => {
                    s.trim(data.len());
                    s.bytes += data.len();
                    s.cache.put(name, (job.stamp, data.clone()));
                }
                Err(e) => s.last_error = Some(format!("{name} • {e}")),
            }
            job.finish(result);
        }
    }
    pub fn load(&self, name: &str) -> Result<Bytes> {
        self.request(name, i64::MAX)?.wait()
    }
    pub fn preload(&self, name: &str, priority: i64) -> Result<()> {
        self.request(name, priority.min(i64::MAX - 1))?;
        Ok(())
    }
    pub fn release(&self, name: &str) -> bool {
        self.state.lock().unwrap().remove(name)
    }
    pub fn clear(&self) {
        let mut s = self.state.lock().unwrap();
        s.cancel_all();
        s.cache.clear();
        s.bytes = 0;
    }
    fn set_limit(&self, mib: usize) -> Result<()> {
        let budget = mib
            .checked_mul(MIB)
            .ok_or_else(|| anyhow!("Размер слишком велик"))?;
        patch::write(&self.root.join(".resource-limit"), &budget.to_string())?;
        let mut s = self.state.lock().unwrap();
        s.cancel_all();
        s.budget = budget;
        s.trim(0);
        Ok(())
    }
    pub fn stats(&self) -> String {
        let s = self.state.lock().unwrap();
        let jobs:Vec<_>=s.jobs.iter().map(|(name,(priority,j))|json!({
            "path":name,"priority":priority,"bytes":j.progress.load(Ordering::Relaxed),"total":j.stamp.1
        })).collect();
        json!({"budget":s.budget,"bytes":s.bytes,"entries":s.cache.len(),"hits":s.hits,"misses":s.misses,"merged":s.merged,"evictions":s.evictions,"pending":jobs,"lastError":s.last_error}).to_string()
    }
    pub fn json<T: serde::de::DeserializeOwned>(&self, name: &str) -> Result<T> {
        let budget = self.state.lock().unwrap().budget;
        if budget > 0 && self.size(name)? <= budget as u64 {
            return Ok(serde_json::from_slice(self.load(name)?.as_slice())?);
        }
        let reader = std::io::BufReader::new(self.stream(name)?);
        Ok(serde_json::from_reader(reader)?)
    }

    pub fn stream(&self, name: &str) -> Result<File> {
        let path = self.path(name)?;
        stamp(fs::metadata(&path)?)?;
        Ok(File::open(path)?)
    }
    pub fn read(&self, name: &str, offset: u64, count: usize) -> Result<Vec<u8>> {
        let mut f = self.stream(name)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut out = Vec::new();
        f.take(count as u64).read_to_end(&mut out)?;
        Ok(out)
    }
    fn hash(&self, name: &str) -> Result<String> {
        let mut f = self.stream(name)?;
        let tag = stamp(f.metadata()?)?;
        let mut hash = Sha256::new();
        let mut buf = [0; CHUNK];
        loop {
            ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        ensure!(
            stamp(fs::metadata(self.path(name)?)?)? == tag,
            "Файл изменился"
        );
        Ok(format!("{:x}", hash.finalize()))
    }
    fn list(&self, dir: &str) -> Result<String> {
        let path = if dir.is_empty() {
            self.root.clone()
        } else {
            self.path(dir)?
        };
        let mut rows = vec![];
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().to_string();
            let kind = item.file_type()?;
            if name.starts_with('.') || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            rows.push((
                !kind.is_dir(),
                name,
                if kind.is_file() {
                    item.metadata()?.len()
                } else {
                    0
                },
            ));
        }
        rows.sort();
        Ok(serde_json::to_string(&rows)?)
    }
    pub fn command(&self, line: &str) -> Result<String> {
        let (cmd, name) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        const HELP: &str = concat!(
            "asset ls [DIR] • size PATH • sha256 PATH • load PATH • preload PRIORITY PATH",
            " • read OFFSET COUNT PATH • release PATH • clear • limit MiB • stats"
        );
        match cmd {
            "ls" => self.list(name),
            "load" => Ok(format!("{} байт", self.load(name)?.len())),
            "preload" => {
                let (priority, path) = name
                    .split_once(' ')
                    .ok_or_else(|| anyhow!("preload PRIORITY PATH"))?;
                self.preload(path, priority.parse()?)?;
                Ok("Запрос принят".into())
            }
            "release" | "cancel" => Ok(self.release(name).to_string()),
            "clear" => {
                self.clear();
                Ok(self.stats())
            }
            "limit" => {
                self.set_limit(name.parse()?)?;
                Ok(self.stats())
            }
            "stats" | "" => Ok(self.stats()),
            "sha256" => self.hash(name),
            "size" => Ok(self.size(name)?.to_string()),
            "read" => {
                let mut parts = name.splitn(3, ' ');
                let offset = parts.next().unwrap().parse()?;
                let count: usize = parts.next().unwrap_or("").parse()?;
                ensure!(
                    count <= CHUNK,
                    "Для терминала читайте до 65536 байт за запрос"
                );
                let data = self.read(parts.next().unwrap_or(""), offset, count)?;
                let mut lines = vec![];
                for (i, row) in data.chunks(16).enumerate() {
                    let hex = row
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let ascii: String = row
                        .iter()
                        .map(|b| {
                            if b.is_ascii_graphic() || *b == 32 {
                                *b as char
                            } else {
                                '.'
                            }
                        })
                        .collect();
                    lines.push(format!(
                        "{:08x}  {hex:47}  {ascii}",
                        offset + (i * 16) as u64
                    ))
                }
                Ok(lines.join("\n"))
            }
            "help" => Ok(HELP.into()),
            _ => anyhow::bail!(HELP),
        }
    }
}

type Script<T> = std::result::Result<T, Box<rhai::EvalAltResult>>;
fn script<T>(r: Result<T>) -> Script<T> {
    r.map_err(|e| e.to_string().into())
}
#[derive(Clone)]
struct Asset(Bytes);
#[derive(Clone)]
struct Stream(Arc<Mutex<File>>);
fn range_count(count: i64) -> Result<usize> {
    ensure!(
        (0..=1_000_000).contains(&count),
        "Для Blob используйте блоки до 1000000 байт"
    );
    Ok(count as usize)
}
pub fn bind(engine: &mut rhai::Engine, assets: Assets) {
    engine
        .register_type_with_name::<Asset>("Asset")
        .register_type_with_name::<Stream>("AssetStream");
    let a = assets.clone();
    engine.register_fn("asset_load", move |path: &str| {
        script(a.load(path).map(Asset))
    });
    let a = assets.clone();
    engine.register_fn("asset_preload", move |path: &str, rank: i64| {
        script(a.preload(path, rank))
    });
    let a = assets.clone();
    engine.register_fn("asset_read", move |path: &str, offset: i64, count: i64| {
        script((|| {
            ensure!(offset >= 0, "Отрицательное смещение");
            a.read(path, offset as u64, range_count(count)?)
        })())
    });
    let a = assets.clone();
    engine.register_fn("asset_size", move |path: &str| {
        script(a.size(path).map(|v| v as i64))
    });
    let a = assets.clone();
    engine.register_fn("asset_stream", move |path: &str| {
        script(a.stream(path).map(|f| Stream(Arc::new(Mutex::new(f)))))
    });
    engine.register_fn("next_bytes", |s: &mut Stream, count: i64| {
        script((|| {
            let mut bytes = Vec::new();
            Read::by_ref(&mut *s.0.lock().unwrap())
                .take(range_count(count)? as u64)
                .read_to_end(&mut bytes)?;
            Ok(bytes)
        })())
    });
    engine.register_fn("byte_count", |a: &mut Asset| a.0.len() as i64);
    engine.register_fn("bytes", |a: &mut Asset, start: i64, count: i64| {
        script((|| {
            ensure!(start >= 0, "Отрицательное смещение");
            let start = (start as usize).min(a.0.len());
            Ok(a.0[start..(start + range_count(count)?).min(a.0.len())].to_vec())
        })())
    });
    engine.register_fn("text_utf8", |a: &mut Asset| -> Script<String> {
        if a.0.len() > 4 * MIB {
            return Err("Текст превышает лимит строки Rhai. Используйте поток".into());
        }
        std::str::from_utf8(&a.0)
            .map(str::to_owned)
            .map_err(|e| e.to_string().into())
    });
    let a = assets.clone();
    engine.register_fn("asset_release", move |path: &str| a.release(path));
    let a = assets.clone();
    engine.register_fn("asset_clear", move || a.clear());
    let a = assets.clone();
    engine.register_fn("asset_sha256", move |path: &str| script(a.hash(path)));
    engine.register_fn("asset_stats", move || assets.stats());
}

#[cfg(any(target_os = "android", test))]
fn import(root: &Path, name: &str, mut input: impl Read, progress: &AtomicU64) -> Result<String> {
    let path = patch::path(root, name)?;
    ensure!(!path.try_exists()?, "Файл уже существует");
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; CHUNK];
    loop {
        ensure!(!STOP.load(Ordering::Relaxed), "Импорт отменён");
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        tmp.write_all(&buffer[..n])?;
        hash.update(&buffer[..n]);
        progress.fetch_add(n as u64, Ordering::Relaxed);
    }
    tmp.as_file().sync_all()?;
    ensure!(!STOP.load(Ordering::Relaxed), "Импорт отменён");
    tmp.persist_noclobber(&path)?;
    File::open(dir)?.sync_all()?;
    Ok(format!(
        "{name} • {} байт\nSHA-256 {:x}",
        progress.load(Ordering::Relaxed),
        hash.finalize()
    ))
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use jni::{
        objects::{JObject, JString},
        sys::jstring,
        JNIEnv,
    };
    use std::os::fd::BorrowedFd;
    static PROGRESS: AtomicU64 = AtomicU64::new(0);
    #[no_mangle]
    pub extern "system" fn Java_dev_rastcraft_base_MainActivity_importProgress(
        _: JNIEnv,
        _: JObject,
    ) -> i64 {
        PROGRESS.load(Ordering::Relaxed) as i64
    }
    #[no_mangle]
    pub extern "system" fn Java_dev_rastcraft_base_MainActivity_importResource(
        mut env: JNIEnv,
        _: JObject,
        raw: JString,
        fd: i32,
    ) -> jstring {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<String> {
                let _guard = crate::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                PROGRESS.store(0, Ordering::Relaxed);
                STOP.store(false, Ordering::Relaxed);
                let raw: String = env.get_string(&raw)?.into();
                let [base, project, name]: [String; 3] = serde_json::from_str(&raw)?;
                ensure!(
                    !project.contains('/') && fd >= 0,
                    "Проверьте проект и документ"
                );
                let root = patch::path(Path::new(&base), &project)?;
                ensure!(root.is_dir(), "Проект отсутствует");
                patch::recover(&root)?;
                // Kotlin keeps its ParcelFileDescriptor open for this entire JNI call.
                let owned = unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned()?;
                import(&root, &name, File::from(owned), &PROGRESS)
            }))
            .unwrap_or_else(|_| Err(anyhow!("Ошибка импорта")));
        let msg = match result {
            Ok(s) => s,
            Err(e) => format!("Ошибка • {e}"),
        };
        env.new_string(msg)
            .map(|s| s.into_raw())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalidation_lru_and_live_handles() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = Assets::new(dir.path(), 6);
        for f in ["a", "b", "c"] {
            patch::write(&dir.path().join(f), "abc")?;
        }
        let held = a.load("a")?;
        a.load("b")?;
        assert!(Arc::ptr_eq(&held, &a.load("a")?));
        a.load("c")?;
        assert!(!a.state.lock().unwrap().cache.contains("b"));
        patch::write(&dir.path().join("a"), "xyz")?;
        assert_eq!(&**a.load("a")?, b"xyz");
        a.clear();
        assert_eq!(a.state.lock().unwrap().bytes, 0);
        assert_eq!(&**held, b"abc");
        a.set_limit(0)?;
        assert!(a.load("a").is_err());
        assert_eq!(a.read("a", 1, 3)?, b"yz");
        Ok(())
    }
    #[test]
    fn project_change_preserves_foreground_read() -> Result<()> {
        let d = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        fs::write(d.path().join("asset"), "bytes")?;
        let a = project(d.path());
        a.state.lock().unwrap().running = true;
        let pending = a.request("asset", i64::MAX)?;
        project(other.path());
        invalidate_project(other.path());
        a.worker();
        assert_eq!(&pending.wait()?[..], b"bytes");
        Ok(())
    }

    #[test]
    fn dedup_priority_and_cancellation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = Assets::new(dir.path(), 3);
        for name in ["low", "high", "cancel"] {
            fs::write(dir.path().join(name), "abc")?;
        }
        // Hold the worker until all requests have been queued, to avoid timing assumptions.
        a.state.lock().unwrap().running = true;
        let low = a.request("low", 1)?;
        let high = a.request("high", 0)?;
        assert!(Arc::ptr_eq(&high, &a.request("high", 9)?));
        let cancelled = a.request("cancel", 10)?;
        assert!(a.release("cancel"));
        assert!(cancelled.wait().is_err());
        a.worker();
        assert!(high.wait().is_ok() && low.wait().is_ok());
        let state = a.state.lock().unwrap();
        assert_eq!(state.merged, 1);
        assert_eq!(state.evictions, 1);
        assert!(state.cache.contains("low"));
        Ok(())
    }
    #[test]
    fn scene_reader_with_cache_disabled() -> Result<()> {
        let d = tempfile::tempdir()?;
        let a = Assets::new(d.path(), MIB);
        patch::write(&d.path().join("scene.json"), r#"{"version":1}"#)?;
        let cached: serde_json::Value = a.json("scene.json")?;
        assert_eq!(a.state.lock().unwrap().cache.len(), 1);
        a.set_limit(0)?;
        assert_eq!(a.json::<serde_json::Value>("scene.json")?, cached);
        assert_eq!(a.state.lock().unwrap().cache.len(), 0);
        Ok(())
    }
    #[test]
    fn sparse_and_sandbox() -> Result<()> {
        let d = tempfile::tempdir()?;
        let a = Assets::new(d.path(), MIB);
        let mut f = File::create(d.path().join("large"))?;
        let offset = 5_u64 << 30;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(b"end")?;
        assert_eq!(a.read("large", offset, 32)?, b"end");
        assert_eq!(a.size("large")?, offset + 3);
        assert!(a.load("large").is_err());
        assert!(a.read("large", offset + 4, 32)?.is_empty());
        assert_eq!(a.state.lock().unwrap().bytes, 0);
        std::os::unix::fs::symlink(d.path().join("large"), d.path().join("link"))?;
        for path in ["../bad", "/tmp/file", ".history", "link", "a/../b"] {
            assert!(a.stream(path).is_err())
        }
        Ok(())
    }
    #[test]
    fn streamed_import_and_integrity() -> Result<()> {
        let d = tempfile::tempdir()?;
        let a = Assets::new(d.path(), 1024);
        let count = AtomicU64::new(0);
        import(d.path(), "nested/file", &b"abc"[..], &count)?;
        assert_eq!(count.load(Ordering::Relaxed), 3);
        assert!(import(d.path(), "nested/file", &b"other"[..], &count).is_err());
        assert_eq!(
            a.hash("nested/file")?,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("disconnected"))
            }
        }
        assert!(import(d.path(), "interrupted", Broken, &count).is_err());
        assert_eq!(fs::read_dir(d.path())?.count(), 1);
        Ok(())
    }
    #[test]
    fn script_and_terminal() -> Result<()> {
        let d = tempfile::tempdir()?;
        let call = |cmd: &str, data: &str| crate::execute(d.path(), "p", cmd, "main.rhai", data);
        call("init", "")?;
        crate::execute(
            d.path(),
            "p",
            "save",
            "assets/colors.txt",
            include_str!("../examples/palette/assets/colors.txt"),
        )?;
        call("save", include_str!("../examples/palette/main.rhai"))?;
        let result = call("run", "")?;
        assert!(result.contains(&call("asset", "sha256 assets/colors.txt")?));
        assert!(call("asset", "read 0 3 assets/colors.txt")?.contains("167"));
        call(
            "save",
            r#"let a=asset_load("assets/colors.txt"); let b=asset_read("assets/colors.txt",0,3); asset_release("assets/colors.txt"); print(bytes(a,0,3)==b);"#,
        )?;
        assert_eq!(call("run", "")?, "true\n");
        Ok(())
    }
}
