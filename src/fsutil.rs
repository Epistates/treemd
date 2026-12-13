//! Writing a user's file in place.

use std::fs;
use std::hash::Hasher;
use std::io::{self, Read, Seek, Write};
use std::path::Path;

/// Replace the file at `path` with `contents`, all at once, keeping what the
/// file was.
///
/// The contents go to a temporary file beside it, which is synced and then
/// renamed over the original, so a crash or a full disk leaves either the old
/// file or the new one and never half of each. Around that:
///
/// - A symlink is written through to the file it names. Renaming over the
///   link itself would replace it with a regular file, which breaks a config
///   kept in a dotfiles repository.
/// - The original's permissions, group and extended attributes are kept.
///   The temporary file is created owner-only, so without this every save
///   turned a 0644 note into 0600 and dropped its Finder tags.
/// - The directory is synced after the rename, so the rename itself survives
///   a crash.
/// - A read-only file is refused. Renaming over it worked whenever the
///   directory was writable, so the protection did nothing.
///
/// Two cases are written in place instead, without the atomicity, because
/// a rename would do worse:
///
/// - A file with other hard links. A rename gives this name a new file and
///   leaves every other name holding the old contents.
/// - A file owned by someone else, or with an attribute a new file cannot
///   be given. Renamed over, it would change hands or lose the attribute.
/// - A file whose directory takes no new files, such as a read-only
///   directory or a file bind-mounted on its own into a container, where the
///   temporary file cannot be made or the rename fails across mounts.
pub(crate) fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    write_checked(path, contents, None, |_| Ok(()))
}

/// Replace only the state entry itself. Never follow a final symlink,
/// inherit a previous file's permissions or modify other hard links.
pub(crate) fn replace_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    replace(path, contents, None, &|_| Ok(()))
}

/// Publish a complete new document without replacing a concurrent creation.
///
/// The file gets the permissions a plain create would, 0666 less the umask,
/// rather than the temporary file's owner-only default: a note made by
/// following a link or by `:saveas` is an ordinary document.
pub(crate) fn create_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    temp.write_all(contents)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path).map_err(|e| e.error)?;
    sync_parent(path);
    Ok(())
}

fn sync_parent(path: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    ) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

const CHUNK: usize = 64 * 1024;

type Fingerprint = siphasher::sip::SipHasher13;

/// Use identical chunk boundaries for in-memory bytes and file reads.
/// Fingerprints are local change detectors, never authentication tokens.
///
/// SipHash-1-3 with zero keys, named rather than taken from `DefaultHasher`,
/// whose algorithm may change between Rust releases: reading state stores
/// these values on disk and must find them again after an upgrade.
pub(crate) fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash = Fingerprint::new();
    for chunk in bytes.chunks(CHUNK) {
        hash.write(chunk);
    }
    hash.finish()
}

fn validate_bytes(mut file: &fs::File, expected: u64) -> io::Result<()> {
    let size = file.metadata()?.len();
    crate::input::check_size(size).map_err(io::Error::other)?;
    file.rewind()?;
    let mut remaining = size;
    let mut hash = Fingerprint::new();
    let mut buffer = [0u8; CHUNK];
    let mut cr = false;
    while remaining > 0 {
        let count = remaining.min(CHUNK as u64) as usize;
        let bytes = &mut buffer[..count];
        file.read_exact(bytes)?;
        let end = count - usize::from(bytes.ends_with(b"\r"));
        if (cr && bytes[0] != b'\n') || crate::parser::has_lone_cr(&bytes[..end]) {
            return Err(io::Error::other(
                "Cannot save a file with bare CR line endings",
            ));
        }
        cr = end < count;
        hash.write(bytes);
        remaining -= count as u64;
    }
    if cr {
        return Err(io::Error::other(
            "Cannot save a file with bare CR line endings",
        ));
    }
    if hash.finish() != expected || file.metadata()?.len() != size {
        return Err(io::Error::other(
            "File changed on disk. Use :saveas PATH, then undo and :reload",
        ));
    }
    Ok(())
}

pub(crate) fn unchanged(path: &Path, expected: u64) -> bool {
    path.is_file()
        && fs::File::open(path)
            .and_then(|f| validate_bytes(&f, expected))
            .is_ok()
}

/// Serialize cooperating writers and check both identity and bytes after
/// staging. A process ignoring advisory locks can still race the rename.
pub(crate) fn save_document(path: &Path, contents: &[u8], expected: u64) -> io::Result<()> {
    crate::input::check_size(contents.len() as u64).map_err(io::Error::other)?;
    let file = fs::File::options().read(true).write(true).open(path)?;
    // A filesystem without advisory locks, such as an NFS mount on macOS,
    // still gets the identity and content checks below. Refusing there
    // would stop every save to a document 0.12 could save.
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {}
        Err(e) => return Err(io::Error::other(format!("Cannot lock file: {e}"))),
    }
    let identity = same_file::Handle::from_file(file.try_clone()?)?;
    write_checked(path, contents, Some(&file), |target| {
        validate_bytes(&file, expected)?;
        if path.is_symlink()
            || target.is_symlink()
            || same_file::Handle::from_path(target)? != identity
        {
            return Err(io::Error::other("Destination changed on disk"));
        }
        Ok(())
    })
}

/// Validate after staging, immediately before each destructive operation.
fn write_checked(
    path: &Path,
    contents: &[u8],
    locked: Option<&fs::File>,
    check: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let target = resolve_symlinks(path);
    let original = fs::metadata(&target).ok();
    if original
        .as_ref()
        .is_some_and(|meta| meta.permissions().readonly())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is read-only", target.display()),
        ));
    }
    if original.as_ref().is_some_and(must_stay_in_place) {
        check(&target)?;
        return write_in_place(&target, contents, locked);
    }

    match replace(&target, contents, original.as_ref(), &check) {
        Err(error)
            if original.is_some()
                && matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied
                        | io::ErrorKind::CrossesDevices
                        | io::ErrorKind::ResourceBusy
                        | io::ErrorKind::Unsupported
                ) =>
        {
            check(&target)?;
            write_in_place(&target, contents, locked)
        }
        result => result,
    }
}

/// Write `contents` to a temporary file beside `target` and rename it over.
fn replace(
    target: &Path,
    contents: &[u8],
    original: Option<&fs::Metadata>,
    check: &impl Fn(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let dir = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));

    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(contents)?;
    if let Some(original) = original {
        fs::set_permissions(temp.path(), original.permissions())?;
        #[cfg(unix)]
        carry_attributes(target, original, temp.as_file())?;
    }
    temp.as_file().sync_all()?;
    check(target)?;
    temp.persist(target).map_err(|error| error.error)?;

    sync_parent(target);
    Ok(())
}

/// Overwrite the file at `target` with `contents`, keeping the file itself.
fn write_in_place(target: &Path, contents: &[u8], locked: Option<&fs::File>) -> io::Result<()> {
    let opened;
    let mut file = match locked {
        Some(file) => file,
        None => {
            opened = fs::OpenOptions::new().write(true).open(target)?;
            &opened
        }
    };
    file.rewind()?;
    file.set_len(0)?;
    file.write_all(contents)?;
    file.sync_all()
}

/// The file `path` names, past any symlinks, even when the last one points
/// at nothing yet. A dangling link was renamed over and so replaced by a
/// regular file; writing creates the file it points to, as `>` does.
fn resolve_symlinks(path: &Path) -> std::path::PathBuf {
    if let Ok(target) = fs::canonicalize(path) {
        return target;
    }
    let mut target = path.to_path_buf();
    // The limit Linux puts on a chain of links, which also ends a loop.
    for _ in 0..40 {
        match fs::read_link(&target) {
            Ok(next) => {
                target = match target.parent() {
                    Some(dir) => dir.join(next),
                    None => next,
                }
            }
            Err(_) => break,
        }
    }
    target
}

/// Whether a rename would lose what the file is: another name for it (a
/// hard link), or an owner the new file cannot have, since only root can
/// give a file away.
#[cfg(unix)]
fn must_stay_in_place(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no preconditions and cannot fail.
    meta.nlink() > 1 || meta.uid() != unsafe { libc::geteuid() }
}

#[cfg(not(unix))]
fn must_stay_in_place(_meta: &fs::Metadata) -> bool {
    false
}

/// Give the new file the original's group and extended attributes: Finder
/// tags, a quarantine flag, a Linux ACL. Each save used to drop them.
///
/// An attribute the system already put on the new file, such as macOS's
/// `com.apple.provenance`, counts as kept. Anything else that cannot be
/// carried over is `Unsupported`, and the save writes the file in place.
#[cfg(unix)]
fn carry_attributes(target: &Path, original: &fs::Metadata, temp: &fs::File) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    use xattr::FileExt;

    let lost = || {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "a new file cannot keep the original's attributes",
        )
    };
    if temp.metadata()?.gid() != original.gid() {
        std::os::unix::fs::fchown(temp, None, Some(original.gid())).map_err(|_| lost())?;
    }
    let names = match xattr::list(target) {
        Ok(names) => names,
        // A filesystem without attributes has none to keep.
        Err(e) if e.kind() == io::ErrorKind::Unsupported => return Ok(()),
        Err(_) => return Err(lost()),
    };
    for name in names {
        let Some(value) = xattr::get(target, &name).map_err(|_| lost())? else {
            continue;
        };
        if temp.set_xattr(&name, &value).is_err() && temp.get_xattr(&name).ok().flatten().is_none()
        {
            return Err(lost());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn private_state_replaces_links_without_modifying_their_target() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original");
        fs::write(&original, b"untouched").unwrap();
        for name in ["symlink", "hardlink"] {
            let entry = dir.path().join(name);
            if name == "symlink" {
                symlink(&original, &entry).unwrap();
            } else {
                fs::hard_link(&original, &entry).unwrap();
            }
            replace_private(&entry, b"state").unwrap();
            assert_eq!(fs::read(&original).unwrap(), b"untouched");
            assert_eq!(fs::read(&entry).unwrap(), b"state");
            assert_eq!(
                fs::metadata(&entry).unwrap().permissions().mode() & 0o077,
                0
            );
        }
    }

    #[test]
    fn streaming_validation_preserves_crlf_across_chunk_boundaries() {
        let mut temp = tempfile::NamedTempFile::new().unwrap();
        let mut bytes = vec![b'a'; CHUNK - 1];
        bytes.extend_from_slice(b"\r\nhello");
        temp.write_all(&bytes).unwrap();
        validate_bytes(temp.as_file(), content_hash(&bytes)).unwrap();
        assert!(!unchanged(temp.path(), content_hash(b"other")));
    }

    /// A Finder tag or any other extended attribute was dropped by every
    /// save, which renamed a new file over the old. The new file now carries
    /// it, and the save is still a replacement.
    #[cfg(unix)]
    #[test]
    fn a_save_keeps_extended_attributes() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, b"old").unwrap();
        let name = if cfg!(target_os = "macos") {
            "com.example.treemd-test"
        } else {
            "user.treemd-test"
        };
        if xattr::set(&path, name, b"kept").is_err() {
            return; // This filesystem takes no attributes.
        }
        let before = fs::metadata(&path).unwrap().ino();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(
            xattr::get(&path, name).unwrap().as_deref(),
            Some(&b"kept"[..])
        );
        assert_ne!(fs::metadata(&path).unwrap().ino(), before, "still atomic");
    }

    /// A new document is created as `fs::write` would create it, not
    /// owner-only like the temporary file it starts as.
    #[cfg(unix)]
    #[test]
    fn a_created_document_gets_ordinary_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.md");
        fs::write(&plain, b"x").unwrap();
        let created = dir.path().join("created.md");
        create_new(&created, b"# created\n").unwrap();
        assert_eq!(fs::read(&created).unwrap(), b"# created\n");
        assert_eq!(
            fs::metadata(&created).unwrap().permissions().mode() & 0o777,
            fs::metadata(&plain).unwrap().permissions().mode() & 0o777
        );
        assert_eq!(
            create_new(&created, b"again").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
    }

    /// Fingerprints are stored in reading state, so they must not change
    /// with the toolchain. SipHash-1-3 with zero keys, chunked or not.
    #[test]
    fn fingerprints_are_stable() {
        assert_eq!(content_hash(b"# Alpha\n"), {
            let mut hash = siphasher::sip::SipHasher13::new_with_keys(0, 0);
            hash.write(b"# Alpha\n");
            hash.finish()
        });
        let long = vec![b'a'; CHUNK * 2 + 7];
        let mut whole = siphasher::sip::SipHasher13::new();
        whole.write(&long);
        assert_eq!(content_hash(&long), whole.finish());
    }

    #[test]
    fn replaces_the_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        // Nothing is left behind beside it.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn creates_a_file_that_does_not_exist_yet() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        write_atomic(&path, b"x = 1").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "x = 1");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_original_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        write_atomic(&path, b"new").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
    }

    #[cfg(unix)]
    #[test]
    fn writes_through_a_symlink_rather_than_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles-config.toml");
        let link = dir.path().join("config.toml");
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        write_atomic(&link, b"new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
    }

    /// A dangling symlink was renamed over, so it became a regular file.
    #[cfg(unix)]
    #[test]
    fn creates_the_file_a_dangling_symlink_names() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("config.toml");
        fs::create_dir(dir.path().join("dotfiles")).unwrap();
        std::os::unix::fs::symlink("dotfiles/config.toml", &link).unwrap();

        write_atomic(&link, b"new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("dotfiles/config.toml")).unwrap(),
            "new"
        );
    }

    /// A rename gave this name a new file, and the other name kept the old
    /// contents.
    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_stays_linked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        let other = dir.path().join("also.md");
        fs::write(&path, "old").unwrap();
        fs::hard_link(&path, &other).unwrap();

        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "new");
    }

    /// Renaming over a read-only file worked whenever the directory was
    /// writable.
    #[test]
    fn a_read_only_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();

        let error = write_atomic(&path, b"new").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");

        // Let the temporary directory be removed on Windows.
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
    }

    /// In a directory that takes no new files, the file can still be
    /// written. Making the temporary file beside it failed the save.
    #[cfg(unix)]
    #[test]
    fn a_file_in_a_read_only_directory_is_written_in_place() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();

        let result = write_atomic(&path, b"new");
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        // Root writes anywhere, so the rename succeeds there too.
        result.unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }
}
