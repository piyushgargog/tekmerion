//! A backup is made, kept for a week, and put back.

use std::path::{Path, PathBuf};

use server::{Store, Who, restore};
use tekmerion_core::Kind;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("tekmerion-backup-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join(folder))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn titles(file: &Path) -> Vec<String> {
    let store = Store::open(file).unwrap();
    store.list().unwrap().into_iter().map(|r| r.title).collect()
}

#[test]
fn a_backup_can_be_put_back() {
    let folder = Folder::new("restore");
    let (file, backups) = (folder.0.join("live.db"), folder.0.join("backups"));
    let store = Store::open(&file).unwrap();
    store.create(Kind::Draft, "Before", Who::User).unwrap();
    let backup = store.back_up(&backups).unwrap().expect("a new backup");
    assert_eq!(store.back_up(&backups).unwrap(), None, "one a day");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&backup).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "others can read everyone's drafts");
    }

    store.create(Kind::Draft, "After", Who::User).unwrap();
    // As if the program was killed: its last changes are only in the second file.
    std::mem::forget(store);
    let kept = restore(&backup, &file).unwrap().expect("the old file");
    assert_eq!(titles(&file), ["Before"]);
    assert_eq!(titles(&kept), ["After", "Before"]);

    // A damaged database is the reason to restore, so it must not stop it.
    std::fs::write(&file, "broken").unwrap();
    restore(&backup, &file).unwrap().expect("the old file");
    assert_eq!(titles(&file), ["Before"]);

    // The backup itself is untouched, and a second restore keeps both old files.
    let again = restore(&backup, &file).unwrap().expect("the old file");
    assert_ne!(kept, again);
    // It also works when the database is gone.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(restore(&backup, &file).unwrap(), None);
    assert_eq!(titles(&file), ["Before"]);
}

#[test]
fn a_damaged_or_wrong_file_is_refused_and_changes_nothing() {
    let folder = Folder::new("damaged");
    let file = folder.0.join("live.db");
    let store = Store::open(&file).unwrap();
    for n in 0..200 {
        let title = format!("Report {n}");
        store.create(Kind::Draft, &title, Who::User).unwrap();
    }
    let backup = store.back_up(&folder.0.join("backups")).unwrap().unwrap();
    drop(store);
    let whole = std::fs::read(&backup).unwrap();
    let mut holed = whole.clone();
    let middle = whole.len() / 2;
    holed[middle..middle + 8192].fill(7);
    for bad in [&whole[..middle], &holed, b"not a database", b""] {
        std::fs::write(&backup, bad).unwrap();
        assert!(restore(&backup, &file).is_err());
        assert_eq!(titles(&file).len(), 200);
    }
    assert!(restore(&folder.0.join("missing.db"), &file).is_err());
    assert_eq!(titles(&file).len(), 200);
}

#[test]
fn only_a_week_is_kept_and_other_files_are_left_alone() {
    let folder = Folder::new("week");
    let backups = folder.0.join("backups");
    std::fs::create_dir(&backups).unwrap();
    for day in 1..=9 {
        std::fs::write(backups.join(format!("tekmerion-2020-01-0{day}.db")), "").unwrap();
    }
    for other in ["notes.txt", "tekmerion-keep-me.db", "unfinished"] {
        std::fs::write(backups.join(other), "").unwrap();
    }
    let store = Store::open(folder.0.join("live.db")).unwrap();
    store.back_up(&backups).unwrap().unwrap();
    let names = folder.names("backups");
    assert_eq!(names[0], "notes.txt");
    assert_eq!(names[1], "tekmerion-2020-01-04.db");
    assert_eq!(names.last().unwrap(), "tekmerion-keep-me.db");
    assert_eq!(names.len(), 9);
}
