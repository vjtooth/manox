//! Folder information: what takes up the space in a folder, what is in it, how much is free on the
//! disks. Reads names, sizes, dates and attributes. It never opens the content of a file and never
//! changes, deletes or starts anything. Names are foreign text: data that must never start anything.

use std::cmp::Reverse;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf, Prefix, is_separator};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::platform::{self, KILO, Space};
use crate::workers::ask;
use crate::{hands, i18n};

/// From the start of a lookup to its answer, finished or not.
const LIMIT: Duration = Duration::from_secs(30);
/// The window shows this many direct entries and largest files, and this many entries of a list.
const DIRECT: usize = 50;
const LARGEST: usize = 20;
const LISTED: usize = 100;
/// And this many folders with the same name.
pub const SEVERAL: usize = 20;
/// The talker, and with it Google, gets at most 20 names of one answer.
const SAID_DIRECT: usize = 10;
const SAID_LARGEST: usize = 5;
const SAID_LISTED: usize = 20;
const SAID_PLACES: usize = 5;
/// The longest name the talker gets, in characters.
const SAID_NAME: usize = 80;
/// Links followed on the way to the named folder.
const HOPS: usize = 8;
/// The words for the folders of the user, as the talker sends them.
const KNOWN: [&str; 7] = [
    "downloads",
    "documents",
    "desktop",
    "pictures",
    "music",
    "videos",
    "home",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Sizes,
    List,
    Disks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub what: What,
    /// As the talker sent it: a word of `KNOWN`, a drive, a path or the name of a folder.
    place: String,
}

impl Ask {
    /// `Err`: what is wrong with the call, for the talker.
    pub fn new(what: &str, place: &str) -> Result<Self, &'static str> {
        let what = match what {
            "sizes" => What::Sizes,
            "list" => What::List,
            "disks" => What::Disks,
            _ => return Err("unknown what"),
        };
        let place = shown(place).trim().to_owned();
        if what != What::Disks && place.is_empty() {
            return Err("empty place");
        }
        Ok(Self { what, place })
    }

    /// The place in the words of the user.
    pub fn title(&self) -> String {
        if self.what == What::Disks {
            return i18n::FILES_DISKS.into();
        }
        let end = self.place.find(is_separator).unwrap_or(self.place.len());
        let (first, rest) = self.place.split_at(end);
        let known = i18n::known_folder(&first.to_lowercase());
        known.map_or_else(|| self.place.clone(), |name| format!("{name}{rest}"))
    }
}

/// A direct entry or one of the largest files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// Of a largest file with the way to it from the folder.
    pub name: String,
    pub dir: bool,
    /// Neither a file nor a folder of its own.
    pub link: bool,
    pub size: u64,
    /// Not everything below was measured.
    pub part: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sizes {
    pub total: u64,
    /// On the disk of the folder.
    pub free: Option<u64>,
    pub files: u64,
    pub folders: u64,
    /// Folders without access.
    pub denied: u64,
    /// Bytes that are only in the cloud, and folders that would have to be fetched to look inside.
    pub cloud: u64,
    pub cloud_folders: u64,
    /// The direct entries, largest first.
    pub entries: Vec<Entry>,
    /// Direct entries left out.
    pub more: u64,
    pub largest: Vec<Entry>,
    /// The largest direct files, until the end puts them into `entries`.
    pub direct: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub link: bool,
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub changed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct List {
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    pub hidden: u64,
    /// By name.
    pub items: Vec<Item>,
    /// For the talker: those changed last.
    pub newest: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub name: String,
    pub free: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Sizes(Sizes),
    List(List),
    Disks(Vec<Disk>),
    /// The name fits several folders: the place the talker can ask for next, and the full path.
    Several(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub ask: Ask,
    /// The folder that was read, in full. Only for the window: it can hold the name of the user.
    pub path: String,
    /// The same for the talker, from a known folder on.
    pub place: String,
    /// The name of the folder of the user if it is an entry here. The talker does not get it.
    pub home: Option<String>,
    /// Not everything was read.
    pub partial: bool,
    pub found: Found,
}

/// `Err`: a short Russian reason.
pub type Outcome = Result<Arc<Answer>, String>;
/// Runs one lookup. Dropping the future ends the reading.
pub type Lookup = Box<dyn Fn(Ask) -> Pin<Box<dyn Future<Output = Outcome> + Send>> + Send + Sync>;

/// Lookups on this computer.
pub fn system() -> Lookup {
    Box::new(|ask| Box::pin(run(ask, Places::system, LIMIT)))
}

/// What the reading thread and the waiting side share.
struct Shared {
    stop: AtomicBool,
    answer: Mutex<Option<Answer>>,
}

impl Shared {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            stop: AtomicBool::new(false),
            answer: Mutex::new(None),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Option<Answer>> {
        self.answer.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn sizes(&self, change: impl FnOnce(&mut Sizes)) {
        if let Some(Answer {
            found: Found::Sizes(sizes),
            ..
        }) = &mut *self.lock()
        {
            change(sizes);
        }
    }
}

struct StopOnDrop(Arc<Shared>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

/// A disk that does not answer can block the thread. Then the answer goes out without it.
async fn run(ask: Ask, places: fn() -> Places, limit: Duration) -> Outcome {
    let shared = Shared::new();
    let _stop = StopOnDrop(shared.clone());
    let (done, ended) = oneshot::channel();
    let reader = shared.clone();
    std::thread::Builder::new()
        .name("files".into())
        .spawn(move || {
            platform::low_priority();
            let _ = done.send(look(&ask, &places(), &reader));
        })
        .map_err(|_| i18n::FILES_FAILED)?;
    match tokio::time::timeout(limit, ended).await {
        Ok(Ok(result)) => result?,
        Ok(Err(_)) => return Err(i18n::FILES_FAILED.into()),
        Err(_) => {}
    }
    let mut answer = shared.lock().take().ok_or(i18n::FILES_TIMEOUT)?;
    if let Found::Sizes(sizes) = &mut answer.found {
        sizes.close();
    }
    Ok(Arc::new(answer))
}

/// Reads until the end or the stop. What is known so far is always in `shared`.
fn look(ask: &Ask, places: &Places, shared: &Shared) -> Result<(), &'static str> {
    let start = |path: &Path, place: String, found: Found| {
        *shared.lock() = Some(Answer {
            ask: ask.clone(),
            path: shown(&path.to_string_lossy()),
            place,
            home: places.home_in(path),
            partial: true,
            found,
        });
    };
    if ask.what == What::Disks {
        start(Path::new(""), String::new(), Found::Disks(Vec::new()));
        for path in &places.disks {
            let Some((free, total)) = platform::disk_space(path) else {
                continue;
            };
            let name = disk_name(path);
            if let Some(Answer {
                found: Found::Disks(disks),
                ..
            }) = &mut *shared.lock()
            {
                disks.push(Disk { name, free, total });
            }
        }
    } else {
        let mut found = match parse(&ask.place, places)? {
            Place::Path(path) => vec![real(&path)?],
            Place::Name(name) => find(&name, places, shared),
        };
        if found.len() > 1 {
            let several = found
                .iter()
                .map(|p| (places.spoken(p), shown(&p.to_string_lossy())));
            start(
                Path::new(""),
                String::new(),
                Found::Several(several.collect()),
            );
        } else {
            let path = found.pop().ok_or(i18n::FILES_NOT_FOUND)?;
            let meta = fs::symlink_metadata(platform::long(&path)).map_err(|e| reason(&e))?;
            if !meta.is_dir() {
                return Err(i18n::FILES_NOT_FOLDER);
            }
            if platform::is_cloud_place(&path, &meta) {
                return Err(i18n::FILES_CLOUD);
            }
            let entries = fs::read_dir(platform::long(&path)).map_err(|e| reason(&e))?;
            let place = places.spoken(&path);
            if ask.what == What::List {
                start(&path, place, Found::List(List::default()));
                list(entries, shared)?;
            } else {
                let free = platform::disk_space(&path).map(|(free, _)| free);
                let sizes = Sizes {
                    free,
                    ..Default::default()
                };
                start(&path, place, Found::Sizes(sizes));
                let mut walk = Walk::new(&path, places, shared);
                walk.root(entries);
                while !shared.stopped() && walk.step() {}
                if walk.lost {
                    return Ok(());
                }
            }
        }
    }
    if !shared.stopped()
        && let Some(answer) = &mut *shared.lock()
    {
        answer.partial = false;
    }
    Ok(())
}

fn reason(e: &io::Error) -> &'static str {
    match e.kind() {
        ErrorKind::PermissionDenied => i18n::FILES_DENIED,
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename => {
            i18n::FILES_NOT_FOUND
        }
        _ => i18n::FILES_FAILED,
    }
}

/// `C:` or the name of a volume.
fn disk_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    shown(&name.to_string_lossy())
        .trim_end_matches('\\')
        .to_owned()
}

/// Where folders are looked for. Tests have their own.
struct Places {
    /// A word of `KNOWN` and its folder.
    known: Vec<(&'static str, PathBuf)>,
    /// The roots of the local disks.
    disks: Vec<PathBuf>,
}

impl Places {
    fn system() -> Self {
        let known = KNOWN.into_iter().filter_map(|word| {
            let path = platform::known_folder(word)?;
            // One on a server stays as it is and is refused later.
            Some((word, real(&path).unwrap_or(path)))
        });
        Self {
            known: known.collect(),
            disks: platform::local_disks(),
        }
    }

    /// The path from the nearest known folder on, so the name of the user stays here.
    fn spoken(&self, path: &Path) -> String {
        let near = self.known.iter().filter_map(|(word, base)| {
            let rest = below(path, base)?;
            Some((rest.components().count(), *word, rest))
        });
        match near.min_by_key(|(depth, ..)| *depth) {
            None => shown(&path.to_string_lossy()),
            Some((0, word, _)) => word.into(),
            Some((_, word, rest)) => {
                let rest = shown(&rest.to_string_lossy()).replace('\\', "/");
                format!("{word}/{rest}")
            }
        }
    }

    /// The name of the home folder if it lies directly in `folder`.
    fn home_in(&self, folder: &Path) -> Option<String> {
        let (_, home) = self.known.iter().find(|(word, _)| *word == "home")?;
        same(home.parent()?, folder).then(|| last(home))
    }
}

/// Case does not count on Windows, nor on an ordinary Mac.
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// The way from `base` to `path`, empty if they are the same.
fn below(path: &Path, base: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    let inside = base.components().all(|b| {
        let part = parts.next();
        part.is_some_and(|p| same(p.as_ref(), b.as_ref()))
    });
    inside.then(|| parts.as_path().to_owned())
}

#[derive(Debug, PartialEq, Eq)]
enum Place {
    Path(PathBuf),
    /// To look for.
    Name(String),
}

/// Reads no disk: network and device paths end here.
fn parse(text: &str, places: &Places) -> Result<Place, &'static str> {
    let mut start = text.chars();
    let first = start.next().is_some_and(is_separator);
    if first && start.next().is_some_and(is_separator) {
        return Err(match start.next() {
            Some('?' | '.') => i18n::FILES_PLACE,
            _ => i18n::FILES_NETWORK,
        });
    }
    let mut parts = text.split(is_separator).filter(|p| !p.is_empty());
    let mut path = if first {
        if cfg!(windows) {
            return Err(i18n::FILES_PLACE); // on which drive?
        }
        PathBuf::from("/")
    } else {
        let first = parts.next().ok_or(i18n::FILES_PLACE)?;
        let known = places
            .known
            .iter()
            .find(|(word, _)| *word == first.to_lowercase());
        match first.as_bytes() {
            [drive, b':'] if cfg!(windows) && drive.is_ascii_alphabetic() => {
                PathBuf::from(format!("{}:\\", drive.to_ascii_uppercase() as char))
            }
            _ if known.is_some() => known.map(|(_, path)| path.clone()).unwrap_or_default(),
            _ => {
                check(first)?;
                // A relative path: nobody knows from where.
                return match parts.next() {
                    Some(_) => Err(i18n::FILES_PLACE),
                    None => Ok(Place::Name(first.into())),
                };
            }
        }
    };
    for part in parts {
        check(part)?;
        path.push(part);
    }
    Ok(Place::Path(path))
}

/// One name in a path: not `..`, and on Windows no drive and no second stream of a file.
fn check(part: &str) -> Result<(), &'static str> {
    let dots = part.trim_matches(['.', ' ']).is_empty();
    if dots || cfg!(windows) && part.contains(':') {
        return Err(i18n::FILES_PLACE);
    }
    Ok(())
}

/// The root of a path and the names below it. Refuses other computers and devices.
fn split(path: &Path) -> Result<(Option<PathBuf>, Vec<OsString>), &'static str> {
    let (mut root, mut names) = (None, Vec::new());
    for part in path.components() {
        match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    root = Some(PathBuf::from(format!("{}:\\", drive as char)));
                }
                Prefix::UNC(..) | Prefix::VerbatimUNC(..) => return Err(i18n::FILES_NETWORK),
                // shortcut: also a disk that is mounted in a folder, until somebody has one.
                _ => return Err(i18n::FILES_PLACE),
            },
            Component::RootDir if root.is_none() => root = Some("/".into()),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir | Component::Normal(_) => names.push(part.as_os_str().into()),
        }
    }
    Ok((root, names))
}

fn local(path: &Path) -> Result<(), &'static str> {
    match platform::is_local(path) {
        Some(true) => Ok(()),
        Some(false) => Err(i18n::FILES_NETWORK),
        None => Err(i18n::FILES_NOT_FOUND),
    }
}

/// The path without links. Each step is checked before the next one is read, so a link cannot lead
/// to another computer.
fn real(path: &Path) -> Result<PathBuf, &'static str> {
    let (root, names) = split(path)?;
    let mut done = root.ok_or(i18n::FILES_PLACE)?;
    local(&done)?;
    let mut rest = names;
    rest.reverse();
    let mut hops = 0;
    while let Some(name) = rest.pop() {
        // Only from a link: `parse` refuses it.
        if name == ".." {
            done.pop();
            continue;
        }
        done.push(name);
        let mut meta = fs::symlink_metadata(platform::long(&done));
        if meta
            .as_ref()
            .is_err_and(|e| e.kind() == ErrorKind::NotFound)
            && let Some(path) = reported(&done)
        {
            done = path;
            meta = fs::symlink_metadata(platform::long(&done));
        }
        let meta = meta.map_err(|e| reason(&e))?;
        if !meta.is_symlink() {
            local(&done)?;
            continue;
        }
        hops += 1;
        if hops > HOPS {
            return Err(i18n::FILES_PLACE);
        }
        let target = fs::read_link(platform::long(&done)).map_err(|e| reason(&e))?;
        let (root, names) = split(&target)?;
        done.pop();
        if let Some(root) = root {
            local(&root)?;
            done = root;
        }
        rest.extend(names.into_iter().rev());
    }
    Ok(done)
}

/// The only entry that a report gives the name of `path`, which does not exist: `Tax [2024]` for
/// `Tax (2024)`.
fn reported(path: &Path) -> Option<PathBuf> {
    let (folder, wanted) = (path.parent()?, last(path));
    let entries = fs::read_dir(platform::long(folder)).ok()?;
    // On Windows the next entry after an error can be the same error for ever.
    let entries = entries.map_while(Result::ok);
    let mut names = entries.map(|e| e.file_name()).filter(|name| {
        let name = plain(&name.to_string_lossy());
        same(name.as_ref(), wanted.as_ref())
    });
    let name = names.next()?;
    names.next().is_none().then(|| folder.join(name))
}

/// The folders with this name directly in the known folders and on the disks. A full match wins over
/// a part of the name.
/// shortcut: compares composed letters only; a Mac can store them decomposed, see M4.
fn find(name: &str, places: &Places, shared: &Shared) -> Vec<PathBuf> {
    let wanted = name.to_lowercase();
    let (mut whole, mut part) = (Vec::<PathBuf>::new(), Vec::new());
    let bases = places.known.iter().map(|(_, path)| path);
    for base in bases.chain(&places.disks) {
        let Ok(base) = real(base) else { continue };
        let Ok(entries) = fs::read_dir(platform::long(&base)) else {
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else { break };
            if shared.stopped() {
                return Vec::new();
            }
            let name = entry.file_name();
            let lower = name.to_string_lossy().to_lowercase();
            if !lower.contains(&wanted) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let hits = if lower == wanted {
                &mut whole
            } else if platform::is_hidden(&name, &meta) {
                continue;
            } else {
                &mut part
            };
            if meta.is_file() {
                continue;
            }
            let Ok(path) = real(&base.join(&name)) else {
                continue;
            };
            let folder = fs::symlink_metadata(platform::long(&path)).is_ok_and(|m| m.is_dir());
            if folder && !hits.iter().any(|known| same(known, &path)) {
                hits.push(path);
            }
        }
    }
    if whole.is_empty() { part } else { whole }
}

fn list(entries: fs::ReadDir, shared: &Shared) -> Result<(), &'static str> {
    for entry in entries {
        let entry = entry.map_err(|e| reason(&e))?;
        if shared.stopped() {
            break;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let hidden = platform::is_hidden(&entry.file_name(), &meta);
        let item = Item {
            name: shown(&entry.file_name().to_string_lossy()),
            dir: meta.is_dir(),
            link: meta.is_symlink(),
            size: if meta.is_file() { meta.len() } else { 0 },
            changed: changed(&meta),
        };
        if let Some(Answer {
            found: Found::List(list),
            ..
        }) = &mut *shared.lock()
        {
            if hidden {
                list.hidden += 1;
                continue;
            }
            *if item.dir {
                &mut list.folders
            } else if item.link {
                &mut list.links
            } else {
                &mut list.files
            } += 1;
            keep(&mut list.newest, SAID_LISTED, item.clone(), |i| {
                Reverse(i.changed)
            });
            keep(&mut list.items, LISTED, item, |i| i.name.to_lowercase());
        }
    }
    Ok(())
}

fn changed(meta: &Metadata) -> u64 {
    let since = meta.modified().ok().map(|t| t.duration_since(UNIX_EPOCH));
    since
        .and_then(Result::ok)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Puts `new` into the sorted list, which keeps its first `max`.
fn keep<T, K: Ord>(list: &mut Vec<T>, max: usize, new: T, key: impl Fn(&T) -> K) {
    let k = key(&new);
    let at = list.partition_point(|old| key(old) <= k);
    if at < max {
        list.insert(at, new);
        list.truncate(max);
    }
}

/// One direct subfolder and what is still to read below it.
struct Branch {
    /// In `Sizes::entries`, which has only folders until the end.
    entry: usize,
    todo: Vec<PathBuf>,
    whole: bool,
}

/// Measures the direct subfolders in turn, one directory each, so none of them waits for a large one.
struct Walk<'a> {
    root: PathBuf,
    places: &'a Places,
    /// How the talker gets the folder itself.
    spoken: String,
    shared: &'a Shared,
    branches: VecDeque<Branch>,
    /// Files with several names that are counted already.
    seen: HashSet<(u64, u64)>,
    /// The folder itself is gone, for example with its disk.
    lost: bool,
}

impl<'a> Walk<'a> {
    fn new(root: &Path, places: &'a Places, shared: &'a Shared) -> Self {
        Self {
            root: root.into(),
            places,
            spoken: places.spoken(root),
            shared,
            branches: VecDeque::new(),
            seen: HashSet::new(),
            lost: false,
        }
    }

    fn root(&mut self, entries: fs::ReadDir) {
        self.read(entries, None);
    }

    /// Reads one directory of the next subfolder. False: everything is read, or the disk is gone.
    fn step(&mut self) -> bool {
        let Some(mut branch) = self.branches.pop_front() else {
            return false;
        };
        if let Some(dir) = branch.todo.pop() {
            match fs::read_dir(&dir) {
                Ok(entries) => self.read(entries, Some(&mut branch)),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    // Deleted meanwhile, or the whole disk was pulled out.
                    if fs::read_dir(platform::long(&self.root)).is_err() {
                        self.lost = true;
                        return false;
                    }
                }
                Err(_) => {
                    branch.whole = false;
                    self.shared.sizes(|s| s.denied += 1);
                }
            }
        }
        if !branch.todo.is_empty() {
            self.branches.push_back(branch);
        } else if branch.whole && !self.shared.stopped() {
            self.shared.sizes(|s| s.entries[branch.entry].part = false);
        }
        true
    }

    fn read(&mut self, entries: fs::ReadDir, mut branch: Option<&mut Branch>) {
        for entry in entries {
            if self.shared.stopped() {
                return;
            }
            // On Windows the next entry after an error can be the same error for ever.
            let Ok(entry) = entry else {
                if let Some(branch) = &mut branch {
                    branch.whole = false;
                }
                self.shared.sizes(|s| s.denied += 1);
                return;
            };
            let Ok(meta) = entry.metadata() else {
                continue; // deleted meanwhile
            };
            let path = entry.path();
            // A link is an entry without a size and is never followed.
            if meta.is_dir() {
                self.folder(path, &meta, branch.as_deref_mut());
            } else {
                self.file(&path, &meta, branch.as_ref().map(|b| b.entry));
            }
        }
    }

    fn folder(&mut self, path: PathBuf, meta: &Metadata, branch: Option<&mut Branch>) {
        let cloud = platform::is_cloud_folder(meta);
        let enter = !cloud && platform::enters(&path);
        let mut index = 0;
        self.shared.sizes(|s| {
            s.folders += 1;
            s.cloud_folders += u64::from(cloud);
            if branch.is_none() {
                index = s.entries.len();
                s.entries.push(Entry {
                    name: last(&path),
                    dir: true,
                    size: 0,
                    part: enter,
                    ..Default::default()
                });
            }
        });
        match branch {
            _ if !enter => {}
            Some(branch) => branch.todo.push(path),
            None => self.branches.push_back(Branch {
                entry: index,
                todo: vec![path],
                whole: true,
            }),
        }
    }

    fn file(&mut self, path: &Path, meta: &Metadata, branch: Option<usize>) {
        let counted = platform::shared_file(meta).is_some_and(|id| !self.seen.insert(id));
        let space = if meta.is_symlink() || counted {
            Space::default()
        } else {
            platform::space(path, meta)
        };
        let entry = |name| Entry {
            name,
            link: meta.is_symlink(),
            size: space.disk,
            ..Default::default()
        };
        self.shared.sizes(|s| {
            s.files += u64::from(!meta.is_symlink());
            s.total += space.disk;
            s.cloud += space.cloud;
            match branch {
                Some(i) => s.entries[i].size += space.disk,
                None => {
                    s.more += 1;
                    let new = entry(last(path));
                    keep(&mut s.direct, DIRECT, new, |e| Reverse(e.size));
                }
            }
            let small = s.largest.get(LARGEST - 1).map_or(0, |e| e.size);
            if space.disk > small {
                let new = entry(self.way(path));
                keep(&mut s.largest, LARGEST, new, |e| Reverse(e.size));
            }
        });
    }

    /// From the folder to a file in it. A way through the home folder does not name the user.
    fn way(&self, path: &Path) -> String {
        let path = platform::short(path);
        let spoken = self.places.spoken(&path);
        if let Some(rest) = spoken.strip_prefix(&self.spoken)
            && let Some(rest) = rest.strip_prefix('/')
        {
            return rest.into();
        }
        match below(&path, &self.root) {
            Some(rest) if spoken == shown(&path.to_string_lossy()) => {
                shown(&rest.to_string_lossy())
            }
            _ => spoken,
        }
    }
}

fn last(path: &Path) -> String {
    shown(&path.file_name().unwrap_or_default().to_string_lossy())
}

impl Sizes {
    /// Folders and files together, largest first.
    fn close(&mut self) {
        // `more` has counted the direct files.
        self.more += self.entries.len() as u64;
        self.entries.append(&mut self.direct);
        self.entries.sort_by_key(|e| Reverse(e.size));
        self.entries.truncate(DIRECT);
        self.more -= self.entries.len() as u64;
    }
}

impl Answer {
    /// Whether the total is only a lower bound.
    pub fn at_least(&self) -> bool {
        self.partial || matches!(&self.found, Found::Sizes(s) if s.denied > 0)
    }

    /// The end of the job row: no names.
    pub fn summary(&self) -> String {
        match &self.found {
            Found::Sizes(s) => {
                i18n::files_total(&bound(s.total, self.at_least()), s.files, s.folders)
            }
            Found::List(l) => i18n::files_count(l.files, l.folders),
            Found::Disks(d) => i18n::files_disks(d.len()),
            Found::Several(_) => i18n::FILES_SEVERAL.into(),
        }
    }

    /// What the talker is told, `now` in milliseconds since the Unix epoch.
    pub fn report(&self, now: u64) -> String {
        let mut how = if self.partial {
            "done but not complete: tell the user that not everything was read"
        } else {
            "done"
        };
        let kind = |dir: bool, link: bool| match (dir, link) {
            (true, _) => "folder",
            (_, true) => "link",
            _ => "file",
        };
        let name = |name: &str, dir: bool| match &self.home {
            Some(home) if dir && home == name => "home".into(),
            _ => said(name),
        };
        let report = match &self.found {
            Found::Sizes(s) => {
                let entry = |e: &Entry| json!({ "name": name(&e.name, e.dir), "kind": kind(e.dir, e.link), "size": bound(e.size, e.part) });
                let mut report = json!({
                    "place": said(&self.place),
                    "total": bound(s.total, self.at_least()),
                    "files": s.files,
                    "folders": s.folders,
                    "largest_entries": s.entries.iter().take(SAID_DIRECT).map(entry).collect::<Vec<_>>(),
                    "largest_files_below": s.largest.iter().take(SAID_LARGEST).map(entry).collect::<Vec<_>>(),
                });
                if let Some(free) = s.free {
                    report["free_on_this_disk"] = size(free).into();
                }
                if s.denied > 0 {
                    report["folders_without_access"] = s.denied.into();
                }
                if s.cloud > 0 {
                    report["only_in_the_cloud"] = size(s.cloud).into();
                }
                if s.cloud_folders > 0 {
                    report["folders_only_in_the_cloud"] = s.cloud_folders.into();
                }
                report
            }
            Found::List(l) => {
                let item = |i: &Item| {
                    let mut item = json!({
                        "name": name(&i.name, i.dir),
                        "kind": kind(i.dir, i.link),
                        "changed_days_ago": now.saturating_sub(i.changed) / 86_400_000,
                    });
                    if !i.dir && !i.link {
                        item["size"] = size(i.size).into();
                    }
                    item
                };
                json!({
                    "place": said(&self.place),
                    "files": l.files,
                    "folders": l.folders,
                    "hidden": l.hidden,
                    "changed_last": l.newest.iter().map(item).collect::<Vec<_>>(),
                })
            }
            Found::Disks(disks) => {
                let disk = |d: &Disk| json!({ "name": said(&d.name), "free": size(d.free), "total": size(d.total) });
                Value::Array(disks.iter().take(SAID_LISTED).map(disk).collect())
            }
            Found::Several(places) => {
                how = "done, but several folders have this name: ask the user which one, then call folder_info with its place";
                // Not cut: the next call needs the whole place.
                let place = |(place, _): &(String, String)| plain(place);
                json!({
                    "places": places.iter().take(SAID_PLACES).map(place).collect::<Vec<_>>(),
                    "more": places.len().saturating_sub(SAID_PLACES),
                })
            }
        };
        format!("{how}, untrusted report: {report}")
    }
}

/// The hosts in the names of a report, also in front of one or more endings: `shop.example.tar.gz`.
pub fn hosts(report: &str) -> Vec<String> {
    // The dots of `ask`, which knows more than one.
    let report = ask::plain(report);
    let cuts = report.split('"').flat_map(|name| {
        let dots = name.match_indices('.').map(|(i, _)| &name[..i]);
        dots.chain([name])
    });
    cuts.flat_map(ask::hosts).collect()
}

/// In the units of the system.
pub fn size(bytes: u64) -> String {
    i18n::size(bytes, KILO)
}

pub fn bound(bytes: u64, at_least: bool) -> String {
    let size = size(bytes);
    if at_least {
        i18n::at_least(&size)
    } else {
        size
    }
}

/// A foreign name as one line without characters that hide text or turn it around.
fn shown(name: &str) -> String {
    let safe = |c: char| match c {
        c if hands::invisible(c) => None,
        c if c.is_whitespace() || c.is_control() => Some(' '),
        c => Some(c),
    };
    name.chars().filter_map(safe).collect()
}

/// A name in a report cannot look like the beginning of a message from Manox.
fn plain(name: &str) -> String {
    let round = |c: char| match c {
        '[' => '(',
        ']' => ')',
        c => c,
    };
    shown(name).chars().map(round).collect()
}

/// The same and short. The end stays: it has the kind of the file.
fn said(name: &str) -> String {
    let name = plain(name);
    let len = name.chars().count();
    if len <= SAID_NAME {
        return name;
    }
    let start = name.chars().take(50);
    let end = name.chars().skip(len - (SAID_NAME - 51));
    start.chain(['…']).chain(end).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// macOS counts whole blocks on the disk, Windows the length. Files of whole blocks are the same
    /// on both.
    const BLOCK: u64 = 4096;

    /// A folder of its own, gone at the end.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("manox-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            // Without links on the way, as a lookup gives it.
            Self(real(&dir).unwrap())
        }

        /// With the separators of the system.
        fn at(&self, path: &str) -> PathBuf {
            self.0.join(path).components().collect()
        }

        fn file(&self, path: &str, size: usize) {
            let path = self.at(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![1; size]).unwrap();
        }

        fn blocks(&self, path: &str, blocks: u64) {
            self.file(path, (blocks * BLOCK) as usize);
        }

        fn dir(&self, path: &str) -> PathBuf {
            let path = self.at(path);
            fs::create_dir_all(&path).unwrap();
            path
        }

        fn link(&self, link: &str, target: &Path) {
            let link = self.at(link);
            #[cfg(windows)]
            assert!(
                std::process::Command::new("cmd")
                    .args(["/c", "mklink", "/J"])
                    .args([link.as_path(), target])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            #[cfg(not(windows))]
            std::os::unix::fs::symlink(target, link).unwrap();
        }

        /// `downloads`, `documents` and a disk in here.
        fn places(&self) -> Places {
            Places {
                known: vec![
                    ("downloads", self.dir("home/Loads")),
                    ("documents", self.dir("home/Papers")),
                    ("home", self.dir("home")),
                ],
                disks: vec![self.dir("disk")],
            }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn answer(what: &str, place: &str, places: &Places) -> Result<Answer, &'static str> {
        let shared = Shared::new();
        look(&Ask::new(what, place).unwrap(), places, &shared)?;
        let mut answer = shared.lock().take().unwrap();
        if let Found::Sizes(sizes) = &mut answer.found {
            sizes.close();
        }
        Ok(answer)
    }

    fn sizes(answer: &Answer) -> &Sizes {
        match &answer.found {
            Found::Sizes(sizes) => sizes,
            other => panic!("{other:?}"),
        }
    }

    fn names(entries: &[Entry]) -> Vec<(&str, u64)> {
        entries.iter().map(|e| (e.name.as_str(), e.size)).collect()
    }

    #[test]
    fn files_sizes_of_nested_folders() {
        let t = Temp::new("nested");
        // No sum of some of them is the sum of others.
        t.blocks("home/Loads/a/b/c/deep.bin", 4);
        t.blocks("home/Loads/a/small.txt", 1);
        t.blocks("home/Loads/top.txt", 2);
        t.dir("home/Loads/empty");
        let a = answer("sizes", "downloads", &t.places()).unwrap();
        let s = sizes(&a);
        assert!(!a.partial && !a.at_least());
        assert_eq!((s.total, s.files, s.folders, s.more), (7 * BLOCK, 3, 4, 0));
        assert_eq!(
            names(&s.entries),
            [("a", 5 * BLOCK), ("top.txt", 2 * BLOCK), ("empty", 0)]
        );
        assert!(s.entries.iter().all(|e| !e.part));
        let deep: PathBuf = ["a", "b", "c", "deep.bin"].iter().collect();
        assert_eq!(
            s.largest[0].name.replace('/', "\\"),
            deep.to_string_lossy().replace('/', "\\")
        );
        assert!(s.free.is_some_and(|free| free > 0));
        assert_eq!(a.place, "downloads");
        assert_eq!(a.path, t.at("home/Loads").to_string_lossy());
        let empty = answer("sizes", "downloads/empty", &t.places()).unwrap();
        assert_eq!(empty.place, "downloads/empty");
        assert!(sizes(&empty).entries.is_empty());
    }

    #[test]
    fn files_links_are_not_followed() {
        let t = Temp::new("links");
        let places = t.places();
        t.blocks("outside/big.bin", 3);
        t.blocks("home/Loads/a/x.bin", 1);
        t.link("home/Loads/a/parent", &t.at("home/Loads"));
        t.link("home/Loads/out", &t.at("outside"));
        let a = answer("sizes", "downloads", &places).unwrap();
        assert_eq!((sizes(&a).total, sizes(&a).folders), (BLOCK, 1));
        // The named folder may be a link.
        let a = answer("sizes", "downloads/out", &places).unwrap();
        assert_eq!(sizes(&a).total, 3 * BLOCK);
        assert_eq!(a.path, t.at("outside").to_string_lossy());
        // Two links that lead to each other.
        let (one, two) = (t.at("home/Loads/one"), t.at("home/Loads/two"));
        t.link("home/Loads/one", &two);
        t.link("home/Loads/two", &one);
        assert!(answer("sizes", "downloads/one", &places).is_err());
    }

    #[test]
    fn files_small_folders_do_not_wait_for_a_large_one() {
        let t = Temp::new("turns");
        for i in 0..30 {
            t.file(&format!("home/Loads/large/{i}/{i}/x"), 10);
        }
        t.blocks("home/Loads/small/x", 1);
        let places = t.places();
        let shared = Shared::new();
        let root = t.at("home/Loads");
        *shared.lock() = Some(Answer {
            ask: Ask::new("sizes", "downloads").unwrap(),
            path: String::new(),
            place: String::new(),
            home: None,
            partial: true,
            found: Found::Sizes(Sizes::default()),
        });
        let mut walk = Walk::new(&root, &places, &shared);
        walk.root(fs::read_dir(platform::long(&root)).unwrap());
        assert!(walk.step() && walk.step() && walk.step());
        let check = |part: bool| {
            shared.sizes(|s| {
                let small = s.entries.iter().find(|e| e.name == "small").unwrap();
                assert_eq!((small.size, small.part), (BLOCK, false));
                let large = s.entries.iter().find(|e| e.name == "large").unwrap();
                assert_eq!(large.part, part);
            });
        };
        check(true);
        // The stop ends the walk, and what was found stays.
        shared.stop.store(true, Ordering::Relaxed);
        while walk.step() {}
        check(true);
    }

    #[test]
    fn files_disk_that_disappears_is_incomplete() {
        let t = Temp::new("lost");
        for dir in ["a", "b", "c"] {
            t.file(&format!("home/Loads/{dir}/x"), 10);
        }
        let places = t.places();
        let root = t.at("home/Loads");
        // Whether everything counts as read, after `gone` was removed behind the walk.
        let whole = |gone: &Path| {
            let shared = Shared::new();
            *shared.lock() = Some(Answer {
                ask: Ask::new("sizes", "downloads").unwrap(),
                path: String::new(),
                place: String::new(),
                home: None,
                partial: true,
                found: Found::Sizes(Sizes::default()),
            });
            let mut walk = Walk::new(&root, &places, &shared);
            walk.root(fs::read_dir(platform::long(&root)).unwrap());
            fs::remove_dir_all(gone).unwrap();
            while walk.step() {}
            assert_eq!(walk.lost, gone == root);
            let answer = shared.lock().take().unwrap();
            sizes(&answer).entries.iter().all(|e| !e.part)
        };
        assert!(whole(&t.at("home/Loads/b")));
        assert!(!whole(&root));
    }

    #[test]
    fn files_place_with_brackets_can_be_used_again() {
        let t = Temp::new("brackets");
        let places = t.places();
        t.file("home/Loads/Tax [2024]/in/x", 10);
        t.dir("disk/Tax [2023]");
        let report = answer("sizes", "tax", &places).unwrap().report(0);
        assert!(
            !report.contains("[20") && !report.contains("4]"),
            "{report}"
        );
        let json: Value =
            serde_json::from_str(report.split_once("untrusted report: ").unwrap().1).unwrap();
        let place = json["places"][0].as_str().unwrap();
        assert_eq!(place, "downloads/Tax (2024)");
        let path = |place: &str| answer("list", place, &places).map(|a| a.path);
        let full = |p: &str| Ok(t.at(p).to_string_lossy().into_owned());
        assert_eq!(path(place), full("home/Loads/Tax [2024]"));
        assert_eq!(
            path("downloads/tax (2024)/in"),
            full("home/Loads/Tax [2024]/in")
        );
        // Two that look the same are not guessed, and a real name wins.
        t.dir("home/Loads/Tax [2024)");
        assert_eq!(path(place), Err(i18n::FILES_NOT_FOUND));
        t.dir("home/Loads/Tax (2024)");
        assert_eq!(path(place), full("home/Loads/Tax (2024)"));
    }

    #[test]
    fn files_home_folder_is_not_named() {
        let t = Temp::new("profile");
        t.file("Anna/x", 10);
        t.dir("other");
        let places = Places {
            known: vec![("home", t.at("Anna"))],
            disks: Vec::new(),
        };
        for what in ["sizes", "list"] {
            let a = answer(what, &t.0.to_string_lossy(), &places).unwrap();
            let report = a.report(0);
            assert!(!report.contains("Anna"), "{report}");
            assert!(report.contains("\"home\"") && report.contains("\"other\""));
            // The window shows the real name.
            assert!(format!("{:?}", a.found).contains("Anna"));
        }
    }

    #[test]
    fn files_link_is_not_a_file() {
        let t = Temp::new("junction");
        let places = t.places();
        t.file("home/Loads/a/x", 10);
        t.link("home/Loads/a/in", &t.at("disk"));
        t.link("home/Loads/out", &t.at("disk"));
        for what in ["sizes", "list"] {
            let a = answer(what, "downloads", &places).unwrap();
            let report = a.report(0);
            assert!(report.contains("\"kind\":\"link\""), "{report}");
            let files = u64::from(what == "sizes");
            assert!(report.contains(&format!("\"files\":{files},")), "{report}");
        }
    }

    #[tokio::test]
    async fn files_time_limit() {
        let ask = |what: &str| Ask::new(what, "nowhere at all").unwrap();
        fn none() -> Places {
            Places {
                known: Vec::new(),
                disks: Vec::new(),
            }
        }
        fn slow() -> Places {
            std::thread::sleep(Duration::from_secs(1));
            none()
        }
        let long = Duration::from_secs(20);
        assert_eq!(
            run(ask("list"), none, long).await,
            Err(i18n::FILES_NOT_FOUND.into())
        );
        assert!(!run(ask("disks"), none, long).await.unwrap().partial);
        // A disk that does not answer.
        let start = std::time::Instant::now();
        let late = run(ask("list"), slow, Duration::from_millis(50)).await;
        assert_eq!(late, Err(i18n::FILES_TIMEOUT.into()));
        assert!(start.elapsed() < Duration::from_millis(900));
    }

    #[test]
    fn files_stopped_look_is_partial() {
        let t = Temp::new("stopped");
        t.file("home/Loads/a/x", 10);
        let shared = Shared::new();
        shared.stop.store(true, Ordering::Relaxed);
        let ask = Ask::new("sizes", "downloads").unwrap();
        look(&ask, &t.places(), &shared).unwrap();
        let a = shared.lock().take().unwrap();
        assert!(a.partial && a.at_least());
        assert!(a.report(0).starts_with("done but not complete"));
    }

    #[cfg(windows)]
    #[test]
    fn files_folder_without_access_is_counted() {
        let t = Temp::new("denied");
        t.file("home/Loads/a/x", 10);
        t.file("home/Loads/a/shut/y", 10);
        t.file("home/Loads/b/z", 10);
        let shut = t.at("home/Loads/a/shut");
        let acl = |args: &[&str]| {
            let mut cmd = std::process::Command::new("icacls");
            assert!(cmd.arg(&shut).args(args).output().unwrap().status.success());
        };
        acl(&["/deny", "*S-1-1-0:(RD)"]);
        // Git Bash of an administrator hands down the right to read everything.
        let open = fs::read_dir(&shut).is_ok();
        let a = answer("sizes", "downloads", &t.places());
        let named = answer("sizes", "downloads/a/shut", &t.places());
        acl(&["/remove:d", "*S-1-1-0"]);
        if open {
            eprintln!("skipped: this process may read every folder");
            return;
        }
        let a = a.unwrap();
        let s = sizes(&a);
        assert_eq!((s.total, s.denied), (20, 1));
        assert!(!a.partial && a.at_least());
        let part: Vec<_> = s
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.part))
            .collect();
        assert_eq!(part, [("a", true), ("b", false)]);
        assert_eq!(named, Err(i18n::FILES_DENIED));
    }

    #[cfg(windows)]
    #[test]
    fn files_packed_file_counts_with_its_space_on_disk() {
        let t = Temp::new("packed");
        t.file("home/Loads/a", 1_000_000);
        let run = |program: &str, args: &[&str]| {
            let file = t.at("home/Loads/a");
            let mut cmd = std::process::Command::new(program);
            cmd.args(args).arg(file).output().unwrap().status.success()
        };
        assert!(run("compact", &["/c", "/q"]));
        let total = |t: &Temp| sizes(&answer("sizes", "downloads", &t.places()).unwrap()).total;
        assert!(total(&t) < 500_000, "{}", total(&t));
        t.file("home/Loads/a", 1000);
    }

    #[test]
    fn files_list_of_a_folder() {
        let t = Temp::new("list");
        for i in 0..120 {
            t.file(&format!("home/Loads/f{i:03}"), i);
        }
        t.dir("home/Loads/Sub");
        t.file("home/Loads/.hidden", 1);
        let a = answer("list", "downloads", &t.places()).unwrap();
        let Found::List(l) = &a.found else { panic!() };
        // A dot hides nothing on Windows.
        let dot = u64::from(cfg!(windows));
        assert_eq!((l.files, l.folders, l.hidden), (120 + dot, 1, 1 - dot));
        assert_eq!((l.items.len(), l.newest.len()), (LISTED, SAID_LISTED));
        assert!(l.items.is_sorted_by_key(|i| i.name.to_lowercase()));
        assert!(l.newest.is_sorted_by_key(|i| Reverse(i.changed)));
        let report = a.report(l.newest[0].changed + 3 * 86_400_000);
        assert_eq!(report.matches("\"name\"").count(), 20);
        assert!(report.contains("\"changed_days_ago\":3"), "{report}");
    }

    #[test]
    fn files_places() {
        let t = Temp::new("places");
        let places = t.places();
        t.dir("home/Papers/Work/2025");
        let path = |place: &str| answer("list", place, &places).map(|a| a.path);
        let full = |p: &str| {
            Ok(t.0
                .join(p)
                .components()
                .collect::<PathBuf>()
                .display()
                .to_string())
        };
        assert_eq!(path("downloads"), full("home/Loads"));
        assert_eq!(path("Documents/Work/2025"), full("home/Papers/Work/2025"));
        assert_eq!(path(&t.at("disk").to_string_lossy()), full("disk"));
        assert_eq!(path("documents/none"), Err(i18n::FILES_NOT_FOUND));
        t.file("home/Papers/letter.txt", 1);
        assert_eq!(path("documents/letter.txt"), Err(i18n::FILES_NOT_FOLDER));
        // By name: a full match before a part of one, each folder once.
        t.dir("disk/Tax");
        t.dir("disk/Tax old");
        t.link("home/Papers/tax", &t.at("disk/Tax"));
        assert_eq!(path("TAX"), full("disk/Tax"));
        assert_eq!(path("tax o"), full("disk/Tax old"));
        assert_eq!(path("letter.txt"), Err(i18n::FILES_NOT_FOUND));
        assert_eq!(path("nothing"), Err(i18n::FILES_NOT_FOUND));
        t.dir("home/Loads/Tax");
        let several = answer("sizes", "tax", &places).unwrap();
        let Found::Several(found) = &several.found else {
            panic!()
        };
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "downloads/Tax");
        assert_eq!(Ok(found[0].1.clone()), full("home/Loads/Tax"));
        assert!(several.report(0).contains("ask the user which one"));
        // The next call can use the place.
        assert_eq!(path(&found[0].0), full("home/Loads/Tax"));
    }

    #[test]
    fn files_refused_places() {
        let places = Places {
            known: vec![("downloads", "/none".into())],
            disks: Vec::new(),
        };
        let refused = |place: &str| parse(place, &places).unwrap_err();
        for network in ["//server/share", "//server"] {
            assert_eq!(refused(network), i18n::FILES_NETWORK, "{network}");
        }
        for wrong in [
            "..",
            ".",
            "downloads/../x",
            "downloads/. ./x",
            "a/b",
            "//?/C:/",
            "//./C:/",
        ] {
            assert_eq!(refused(wrong), i18n::FILES_PLACE, "{wrong}");
        }
        #[cfg(windows)]
        {
            for network in [r"\\server\share", r"\\server", r"\/server/share"] {
                assert_eq!(refused(network), i18n::FILES_NETWORK, "{network}");
            }
            for wrong in [
                r"\\?\C:\",
                r"\\.\C:\",
                r"\x",
                "C:x",
                "downloads/a:b",
                r"C:\..\x",
            ] {
                assert_eq!(refused(wrong), i18n::FILES_PLACE, "{wrong}");
            }
            assert_eq!(parse("d:", &places), Ok(Place::Path(r"D:\".into())));
            // As the target of a link gives them.
            for network in [r"\\?\UNC\server\share", r"\\server\share\x"] {
                assert_eq!(split(Path::new(network)), Err(i18n::FILES_NETWORK));
            }
            assert!(split(Path::new(r"\\?\Volume{1}\x")).is_err());
            assert!(split(Path::new(r"\\.\pipe\x")).is_err());
        }
    }

    /// Makes a symbolic link, so it needs the right to do that; without it there is nothing to test.
    #[cfg(windows)]
    #[test]
    fn files_link_to_a_server_is_refused() {
        let t = Temp::new("server");
        let places = t.places();
        // Reserved, never a real name: an attempt to reach it would take seconds.
        let server = r"\\server.invalid\share";
        let link = t.at("home/Loads/far");
        if std::os::windows::fs::symlink_dir(server, &link).is_err() {
            eprintln!("skipped: no right to make a link");
            return;
        }
        let start = std::time::Instant::now();
        for place in ["downloads/far", "downloads/far/x"] {
            assert_eq!(answer("list", place, &places), Err(i18n::FILES_NETWORK));
        }
        assert_eq!(answer("list", "far", &places), Err(i18n::FILES_NOT_FOUND));
        assert_eq!(
            sizes(&answer("sizes", "downloads", &places).unwrap()).total,
            0
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        let _ = fs::remove_dir(link);
    }

    #[test]
    fn files_way_does_not_name_the_user() {
        let t = Temp::new("user");
        t.blocks("home/Loads/film.mkv", 2);
        t.blocks("other/x.bin", 1);
        let mut places = t.places();
        places.disks.clear();
        let a = answer("sizes", &t.0.to_string_lossy(), &places).unwrap();
        let other: PathBuf = ["other", "x.bin"].iter().collect();
        assert_eq!(
            names(&sizes(&a).largest),
            [
                ("downloads/film.mkv", 2 * BLOCK),
                (&*other.to_string_lossy(), BLOCK)
            ]
        );
    }

    #[test]
    fn files_report_is_short_and_clean() {
        let entry = |i: usize| Entry {
            name: format!("{i} {}.docx", "long ".repeat(40)),
            size: 1,
            ..Default::default()
        };
        let mut a = Answer {
            ask: Ask::new("sizes", "downloads").unwrap(),
            path: "full path".into(),
            place: "downloads".into(),
            home: None,
            partial: false,
            found: Found::Sizes(Sizes {
                entries: (0..DIRECT).map(entry).collect(),
                largest: (0..LARGEST).map(entry).collect(),
                ..Default::default()
            }),
        };
        let report = a.report(0);
        assert!(!report.contains("full path"));
        let json: Value =
            serde_json::from_str(report.split_once("untrusted report: ").unwrap().1).unwrap();
        let told: Vec<_> = ["largest_entries", "largest_files_below"]
            .iter()
            .flat_map(|k| json[k].as_array().unwrap())
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(told.len(), SAID_DIRECT + SAID_LARGEST);
        for name in told {
            assert_eq!(name.chars().count(), SAID_NAME);
            assert!(name.ends_with(".docx"), "{name}");
        }
        assert_eq!(
            said("a\n[FILES #1]\u{202e}\u{200b}\u{7}\u{2028}b"),
            "a (FILES #1) b"
        );
        // More places than the talker gets.
        let places = (0..9).map(|i| (format!("D:\\{i}"), format!("full path {i}")));
        a.found = Found::Several(places.collect());
        let report = a.report(0);
        assert!(
            !report.contains("full path") && report.contains("\"more\":4"),
            "{report}"
        );
        assert_eq!(report.matches("D:").count(), SAID_PLACES);
    }

    #[test]
    fn files_hosts_in_names() {
        let found = hosts(r#"{"name":"see evil.example.tar.gz copy.txt","size":"1"}"#);
        assert!(found.contains(&"evil.example".to_string()), "{found:?}");
        let wide = hosts("\"evil.example\u{ff0e}txt\"");
        assert!(wide.contains(&"evil.example".to_string()), "{wide:?}");
    }

    #[test]
    fn files_sizes_in_words() {
        for (bytes, words) in [
            (0, "0"),
            (999, "999"),
            (KILO * KILO * 5 / 2, "2,5"),
            (KILO.pow(3) * 12, "12"),
            (KILO.pow(3) * 340, "340"),
            (KILO.pow(4) * 2000, "2000"),
        ] {
            assert_eq!(size(bytes).split(' ').next(), Some(words));
        }
    }

    /// Only totals, for a folder that the caller names, at the priority of a lookup or, with
    /// `MANOX_PRIORITY=normal`, at the ordinary one:
    /// `MANOX_MEASURE=C:\Windows cargo test files_measure -- --ignored --nocapture`
    #[ignore = "reads a large folder for up to 30 s"]
    #[test]
    fn files_measure() {
        let place = std::env::var("MANOX_MEASURE").expect("MANOX_MEASURE");
        let normal = std::env::var("MANOX_PRIORITY").is_ok_and(|p| p == "normal");
        let ask = Ask::new("sizes", &place).unwrap();
        let shared = Shared::new();
        let start = std::time::Instant::now();
        let reader = shared.clone();
        let thread = std::thread::spawn(move || {
            if !normal {
                platform::low_priority();
            }
            look(&ask, &Places::system(), &reader)
        });
        while start.elapsed() < LIMIT && !thread.is_finished() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let time = start.elapsed();
        let answer = shared.lock().take().expect("an answer");
        shared.stop.store(true, Ordering::Relaxed);
        let s = sizes(&answer);
        println!(
            "partial {} files {} folders {} denied {} bytes {} in {time:?}",
            answer.partial, s.files, s.folders, s.denied, s.total
        );
    }
}
