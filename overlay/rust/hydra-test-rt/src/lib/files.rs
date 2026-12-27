//! Confine the shared suite's absolute fixture paths to a private test tree.
use super::system::timestamp;
use hydra_kernel::hydra::core::{error::file::FileError, file::*};
use hydra_rt::{Effect, Either, Fun, List, Value};
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
thread_local! { static ROOT:std::cell::RefCell<tempfile::TempDir>=std::cell::RefCell::new(tempfile::tempdir().expect("fixture directory")); }
pub fn prepare() {
    ROOT.with(|r| *r.borrow_mut() = tempfile::tempdir().unwrap());
}
const PREFIX: &str = "/tmp/hydra-testing";
fn local(p: &FilePath) -> PathBuf {
    let suffix = Path::new(p.0.as_str())
        .strip_prefix(PREFIX)
        .expect("outside suite fixtures");
    assert!(suffix
        .components()
        .all(|c| matches!(c, Component::Normal(_))));
    ROOT.with(|r| r.borrow().path().join(suffix))
}
type Action<T> = Effect<Either<FileError, T>>;
fn action<T: Value>(p: FilePath, f: impl Fn(&Path) -> io::Result<T> + 'static) -> Action<T> {
    Fun::new(move |()| {
        f(&local(&p))
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => FileError::NotFound(p.clone()),
                io::ErrorKind::AlreadyExists => FileError::AlreadyExists(p.clone()),
                io::ErrorKind::PermissionDenied => FileError::PermissionDenied(p.clone()),
                io::ErrorKind::InvalidInput => FileError::InvalidPath(p.0.clone()),
                _ => FileError::Other(e.to_string().into()),
            })
            .into()
    })
}
pub fn append_file(p: FilePath, b: List<u8>) -> Action<()> {
    action(p, move |path| {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?
            .write_all(&b.iter().copied().collect::<Vec<_>>())
    })
}
pub fn write_file(p: FilePath, b: List<u8>) -> Action<()> {
    action(p, move |path| {
        fs::write(path, b.iter().copied().collect::<Vec<_>>())
    })
}
pub fn read_file(p: FilePath) -> Action<List<u8>> {
    action(p, |path| fs::read(path).map(hydra_rt::list))
}
pub fn exists(p: FilePath) -> Action<bool> {
    action(p, |path| path.try_exists())
}
pub fn create_directory(rec: bool, p: FilePath) -> Action<()> {
    action(p, move |path| {
        if rec {
            fs::create_dir_all(path)
        } else {
            fs::create_dir(path)
        }
    })
}
pub fn remove_directory(rec: bool, p: FilePath) -> Action<()> {
    action(p, move |path| {
        if rec {
            fs::remove_dir_all(path)
        } else {
            fs::remove_dir(path)
        }
    })
}
pub fn remove_file(p: FilePath) -> Action<()> {
    action(p, |path| fs::remove_file(path))
}
pub fn rename(p: FilePath, d: FilePath) -> Action<()> {
    action(p, move |path| fs::rename(path, local(&d)))
}
pub fn list_directory(p: FilePath) -> Action<List<FilePath>> {
    action(p, |path| {
        let mut names = fs::read_dir(path)?
            .map(|e| Ok(FilePath(e?.file_name().to_string_lossy().as_ref().into())))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(hydra_rt::list(names))
    })
}
pub fn create_symlink(target: FilePath, p: FilePath) -> Action<()> {
    action(p, move |path| {
        let t = Path::new(target.0.as_str());
        if t.is_relative()
            && t.components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            std::os::unix::fs::symlink(t, path)
        } else {
            std::os::unix::fs::symlink(local(&target), path)
        }
    })
}
pub fn read_symlink(p: FilePath) -> Action<FilePath> {
    action(p, |path| {
        let link = fs::read_link(path)?;
        if link.is_relative() {
            return Ok(FilePath(link.to_string_lossy().as_ref().into()));
        }
        ROOT.with(|r| {
            Ok(FilePath(
                Path::new(PREFIX)
                    .join(link.strip_prefix(r.borrow().path()).unwrap())
                    .to_string_lossy()
                    .as_ref()
                    .into(),
            ))
        })
    })
}
fn copy_tree(rec: bool, src: &Path, dst: &Path) -> io::Result<()> {
    if src.is_dir() && rec {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_tree(true, &e.path(), &dst.join(e.file_name()))?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}
pub fn copy(rec: bool, p: FilePath, d: FilePath) -> Action<()> {
    action(p, move |path| copy_tree(rec, path, &local(&d)))
}
pub fn status(follow: bool, p: FilePath) -> Action<FileStatus> {
    action(p, move |path| {
        let m = if follow {
            fs::metadata(path)
        } else {
            fs::symlink_metadata(path)
        }?;
        Ok(FileStatus {
            file_type: if m.is_symlink() {
                FileType::Link
            } else if m.is_dir() {
                FileType::Directory
            } else {
                FileType::Regular
            },
            size: m.len() as i64,
            modification_time: timestamp(m.modified()?),
            access_time: m.accessed().ok().map(timestamp),
            status_change_time: None,
        })
    })
}
