//! Guarded `std::fs` wrappers: every call runs with nn::fs auto-abort off.

use crate::guard::with;
use std::{
    fs::{self, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

/// A `std::fs::File` whose every operation, including drop (which closes the
/// handle), runs inside the guard.
pub struct File(Option<fs::File>);

impl File {
    fn inner(&self) -> &fs::File {
        self.0.as_ref().expect("file present until drop")
    }

    fn inner_mut(&mut self) -> &mut fs::File {
        self.0.as_mut().expect("file present until drop")
    }

    pub fn create(path: impl AsRef<Path>) -> io::Result<Self> {
        with(|| fs::File::create(path)).map(|file| Self(Some(file)))
    }

    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        with(|| fs::File::open(path)).map(|file| Self(Some(file)))
    }

    pub fn with_options(options: &OpenOptions, path: impl AsRef<Path>) -> io::Result<Self> {
        with(|| options.open(path)).map(|file| Self(Some(file)))
    }

    /// Open for append, creating the file when missing.
    pub fn append(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::with_options(OpenOptions::new().create(true).append(true), path)
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        with(|| self.inner().metadata())
    }

    pub fn sync_all(&self) -> io::Result<()> {
        with(|| self.inner().sync_all())
    }

    pub fn sync_data(&self) -> io::Result<()> {
        with(|| self.inner().sync_data())
    }

    pub fn set_len(&self, size: u64) -> io::Result<()> {
        with(|| self.inner().set_len(size))
    }
}

impl Read for File {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        with(|| self.inner_mut().read(data))
    }
}

impl Write for File {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        with(|| self.inner_mut().write(data))
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        with(|| self.inner_mut().write_all(data))
    }

    fn flush(&mut self) -> io::Result<()> {
        with(|| self.inner_mut().flush())
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        with(|| self.inner_mut().seek(pos))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        with(|| drop(self.0.take()));
    }
}

pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    with(|| fs::create_dir_all(path))
}

pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    with(|| fs::remove_file(path))
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    with(|| fs::rename(from, to))
}

pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    with(|| fs::write(path, contents))
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    with(|| fs::read(path))
}

pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    with(|| fs::read_to_string(path))
}

/// Directory iterator whose `next()` and drop (the handle close) run inside the guard.
pub struct ReadDir(Option<fs::ReadDir>);

impl Iterator for ReadDir {
    type Item = io::Result<fs::DirEntry>;

    fn next(&mut self) -> Option<Self::Item> {
        with(|| self.0.as_mut().and_then(Iterator::next))
    }
}

impl Drop for ReadDir {
    fn drop(&mut self) {
        with(|| drop(self.0.take()));
    }
}

pub fn read_dir(path: impl AsRef<Path>) -> io::Result<ReadDir> {
    with(|| fs::read_dir(path)).map(|dir| ReadDir(Some(dir)))
}

pub fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    with(|| fs::metadata(path))
}

pub fn exists(path: impl AsRef<Path>) -> bool {
    with(|| path.as_ref().exists())
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    with(|| path.as_ref().is_file())
}

pub fn is_dir(path: impl AsRef<Path>) -> bool {
    with(|| path.as_ref().is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ssbu-fs-guard-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn roundtrip_and_helpers() {
        let d = dir("roundtrip");
        create_dir_all(&d).unwrap();
        let p = d.join("a.log");
        assert!(!exists(&p));
        write(&p, b"one\n").unwrap();
        let mut f = File::append(&p).unwrap();
        f.write_all(b"two\n").unwrap();
        f.flush().unwrap();
        f.sync_all().unwrap();
        assert_eq!(f.metadata().unwrap().len(), 8);
        drop(f);
        assert_eq!(read_to_string(&p).unwrap(), "one\ntwo\n");
        assert!(is_file(&p) && is_dir(&d));
        let q = d.join("b.log");
        rename(&p, &q).unwrap();
        assert!(!exists(&p) && exists(&q));
        assert_eq!(read(&q).unwrap().len(), 8);
        assert_eq!(read_dir(&d).unwrap().count(), 1);
        let names: Vec<_> = read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("b.log")]);
        assert!(read_dir(d.join("missing")).is_err());
        remove_file(&q).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn errors_are_returned_not_panicked() {
        let d = dir("errors");
        let missing = d.join("nope").join("x");
        assert!(File::create(&missing).is_err());
        assert!(File::open(&missing).is_err());
        assert!(read_to_string(&missing).is_err());
        assert!(remove_file(&missing).is_err());
        assert!(!exists(&missing));
    }

    #[test]
    fn seek_and_truncate() {
        let d = dir("seek");
        create_dir_all(&d).unwrap();
        let p = d.join("s.bin");
        let mut f = File::create(&p).unwrap();
        f.write_all(b"abcdef").unwrap();
        f.seek(SeekFrom::Start(2)).unwrap();
        f.set_len(3).unwrap();
        drop(f);
        assert_eq!(read(&p).unwrap(), b"abc");
        fs::remove_dir_all(&d).unwrap();
    }
}
