//! Copying with proof: stream and hash, flush, read the copy back from the disk, compare, and
//! only then move it into place, never replacing a file unless told to.
use anyhow::{bail, Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const BUF: usize = 1 << 20;

fn stream_hash(mut f: File) -> Result<blake3::Hash> {
    let mut h: blake3::Hasher = blake3::Hasher::new();
    let mut buf: Vec<u8> = vec![0u8; BUF];
    loop {
        let n: usize = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize())
}

pub fn hash_file(p: &Path) -> Result<blake3::Hash> {
    stream_hash(File::open(p).with_context(|| format!("read {}", p.display()))?)
}

/// Hash straight from the disk: the page cache would only repeat what we just wrote.
fn hash_uncached(p: &Path) -> Result<blake3::Hash> {
    let f: File = File::open(p).with_context(|| format!("read back {}", p.display()))?;
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        unsafe { libc::fcntl(f.as_raw_fd(), libc::F_NOCACHE, 1) };
    }
    stream_hash(f)
}

#[cfg(target_os = "macos")]
fn try_clone(from: &Path, to: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn clonefile(src: *const libc::c_char, dst: *const libc::c_char, flags: u32) -> libc::c_int;
    }
    let (Ok(a), Ok(b)) = (std::ffi::CString::new(from.as_os_str().as_bytes()), std::ffi::CString::new(to.as_os_str().as_bytes())) else { return false };
    unsafe { clonefile(a.as_ptr(), b.as_ptr(), 0) == 0 }
}

#[cfg(not(target_os = "macos"))]
fn try_clone(_from: &Path, _to: &Path) -> bool {
    false
}

/// Test hook: flip a byte of the copy of the file with this name before it is read back.
fn corrupt_for_test(from: &Path, partial: &Path) {
    if let Ok(name) = std::env::var("CULLINATOR_TEST_CORRUPT") {
        if from.file_name().map(|n| n.to_string_lossy() == name).unwrap_or(false) {
            if let Ok(mut b) = std::fs::read(partial) {
                if let Some(x) = b.first_mut() {
                    *x ^= 0xFF;
                }
                let _ = std::fs::write(partial, b);
            }
        }
    }
}

/// Copy `from` to `partial` (which must not exist) and prove the copy matches. On any failure the
/// partial is removed. Same-volume copies on APFS are clones: instant and no extra space.
pub fn copy_verified(from: &Path, partial: &Path, verify_source: bool) -> Result<blake3::Hash> {
    let result: Result<blake3::Hash> = (|| {
        let md: std::fs::Metadata = std::fs::metadata(from).with_context(|| format!("read {}", from.display()))?;
        let src_hash: blake3::Hash = if try_clone(from, partial) {
            hash_file(from)?
        } else {
            let mut src: File = File::open(from).with_context(|| format!("read {}", from.display()))?;
            let mut dst: File = OpenOptions::new().write(true).create_new(true).open(partial).with_context(|| format!("create {}", partial.display()))?;
            let mut h: blake3::Hasher = blake3::Hasher::new();
            let mut buf: Vec<u8> = vec![0u8; BUF];
            loop {
                let n: usize = src.read(&mut buf).with_context(|| format!("read {}", from.display()))?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                dst.write_all(&buf[..n]).with_context(|| format!("write {}", partial.display()))?;
            }
            if let Ok(m) = md.modified() {
                let _ = dst.set_modified(m);
            }
            dst.sync_all()?;
            h.finalize()
        };
        if let Ok(m) = md.modified() {
            if let Ok(f) = OpenOptions::new().write(true).open(partial) {
                let _ = f.set_modified(m);
            }
        }
        corrupt_for_test(from, partial);
        if hash_uncached(partial)? != src_hash {
            bail!("the copy of {} did not match the original", from.display());
        }
        if verify_source && hash_file(from)? != src_hash {
            bail!("{} read differently the second time; the card may be failing", from.display());
        }
        Ok(src_hash)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    result
}

/// Write `bytes` to `partial` and read them back.
pub fn write_verified(bytes: &[u8], partial: &Path, mtime: Option<std::time::SystemTime>) -> Result<blake3::Hash> {
    let result: Result<blake3::Hash> = (|| {
        let mut f: File = OpenOptions::new().write(true).create_new(true).open(partial).with_context(|| format!("create {}", partial.display()))?;
        f.write_all(bytes)?;
        if let Some(m) = mtime {
            let _ = f.set_modified(m);
        }
        f.sync_all()?;
        let want: blake3::Hash = blake3::hash(bytes);
        if hash_uncached(partial)? != want {
            bail!("the written file did not read back correctly");
        }
        Ok(want)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    result
}

/// Move a finished partial to its final name. With `replace` false an existing file is never
/// touched: the move fails instead.
pub fn place(partial: &Path, to: &Path, replace: bool) -> Result<()> {
    if replace {
        return std::fs::rename(partial, to).with_context(|| format!("replace {}", to.display()));
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        extern "C" {
            fn renamex_np(from: *const libc::c_char, to: *const libc::c_char, flags: libc::c_uint) -> libc::c_int;
        }
        const RENAME_EXCL: libc::c_uint = 0x4;
        if let (Ok(a), Ok(b)) = (std::ffi::CString::new(partial.as_os_str().as_bytes()), std::ffi::CString::new(to.as_os_str().as_bytes())) {
            if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_EXCL) } == 0 {
                return Ok(());
            }
            let e: std::io::Error = std::io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::EEXIST) => bail!("{} already exists", to.display()),
                // The volume cannot do an exclusive rename: check, then rename.
                Some(libc::ENOTSUP) | Some(libc::EINVAL) => {}
                _ => return Err(e).with_context(|| format!("move into {}", to.display())),
            }
        }
    }
    if std::fs::symlink_metadata(to).is_ok() {
        bail!("{} already exists", to.display());
    }
    std::fs::rename(partial, to).with_context(|| format!("move into {}", to.display()))
}

/// Move a file without ever replacing one (unless `replace`). On the same disk this is one
/// exclusive rename. Across disks the file is copied, read back and compared before the
/// original is removed. `CULLINATOR_TEST_CROSS=1` forces the copy path (tests only).
pub fn move_verified(from: &Path, to: &Path, replace: bool) -> Result<()> {
    if !replace && std::fs::symlink_metadata(to).is_ok() {
        bail!("{} already exists", to.display());
    }
    let force_copy: bool = std::env::var_os("CULLINATOR_TEST_CROSS").is_some();
    if !force_copy {
        match place(from, to, replace) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let cross: bool = e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|io| io.raw_os_error() == Some(libc::EXDEV));
                if !cross {
                    return Err(e);
                }
            }
        }
    }
    let dir: &Path = to.parent().unwrap_or(Path::new("."));
    let partial: PathBuf = dir.join(format!(".cullinator-partial-{}-{}", std::process::id(), to.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    let _ = std::fs::remove_file(&partial);
    copy_verified(from, &partial, false)?;
    if let Err(e) = place(&partial, to, replace) {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::remove_file(from).with_context(|| format!("remove {} after it was copied", from.display()))?;
    Ok(())
}
