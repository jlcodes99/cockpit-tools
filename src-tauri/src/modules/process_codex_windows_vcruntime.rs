use fs2::FileExt;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const VCRUNTIME: &str = "vcruntime140.dll";
const VCRUNTIME_EXTENDED: &str = "vcruntime140_1.dll";
const CACHE_PREFIX: &str = "helper-";

pub(super) struct PackageHelper {
    pub(super) path: PathBuf,
    // Keep the cached files in place until package activation has returned.
    _cache_lock: Option<File>,
}

#[cfg(target_os = "windows")]
pub(super) fn prepare_package_helper() -> Result<PackageHelper, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    // The package launcher reuses this binary. A static build has no VC
    // runtime DLLs to stage, even if WebView2 loaded some into this process.
    if cfg!(target_feature = "crt-static") {
        return Ok(PackageHelper {
            path: exe,
            _cache_lock: None,
        });
    }
    let system_dir = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32"))
        .filter(|dir| dir.is_absolute());
    let required: &[_] =
        if cfg!(target_arch = "x86_64") || runtime_module(VCRUNTIME_EXTENDED).is_some() {
            &[VCRUNTIME, VCRUNTIME_EXTENDED]
        } else {
            &[VCRUNTIME]
        };
    prepare_helper(
        &exe,
        system_dir.as_deref(),
        required,
        || {
            dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("cockpit-tools")
                .join("codex-package-helper")
        },
        |name| {
            let path = std::env::var_os("PATH");
            find_runtime(
                name,
                loaded_runtime_path(name),
                path.iter().flat_map(std::env::split_paths),
                &exe,
            )
        },
    )
    .map_err(|error| format!("无法准备商店版 Codex 启动助手：{error}"))
}

#[cfg(target_os = "windows")]
fn runtime_module(name: &str) -> Option<windows::Win32::Foundation::HMODULE> {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { GetModuleHandleW(PCWSTR(name.as_ptr())).ok() }
}

#[cfg(target_os = "windows")]
fn loaded_runtime_path(name: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

    let module = runtime_module(name)?;
    let mut path = vec![0; 260];
    loop {
        let len = unsafe { GetModuleFileNameW(module, &mut path) } as usize;
        if len == 0 {
            return None;
        }
        if len < path.len() {
            return Some(PathBuf::from(OsString::from_wide(&path[..len])));
        }
        if path.len() >= 32768 {
            return None;
        }
        path.resize((path.len() * 2).min(32768), 0);
    }
}

fn file_len(path: &Path) -> Option<u64> {
    let metadata = fs::metadata(path).ok()?;
    metadata.is_file().then_some(metadata.len())
}

fn has_runtime(dir: Option<&Path>, name: &str) -> bool {
    dir.and_then(|dir| file_len(&dir.join(name)))
        .is_some_and(|len| len > 0)
}

fn find_runtime(
    name: &str,
    loaded: Option<PathBuf>,
    search_dirs: impl IntoIterator<Item = PathBuf>,
    exe: &Path,
) -> Option<PathBuf> {
    if let Some(loaded) =
        loaded.filter(|path| path.is_absolute() && file_len(path).is_some_and(|len| len > 0))
    {
        return Some(loaded);
    }

    // PATH can contain DLLs for several architectures. The loaded module has
    // already passed the loader's checks; only PATH candidates need inspection.
    let (machine, _) = pe_image_type(exe).ok()?;
    search_dirs
        .into_iter()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| pe_image_type(path).ok() == Some((machine, true)))
}

fn pe_image_type(path: &Path) -> io::Result<(u16, bool)> {
    let mut file = File::open(path)?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
    file.seek(SeekFrom::Start(u64::from(offset)))?;
    let mut pe = [0; 24];
    file.read_exact(&mut pe)?;
    if &dos[..2] != b"MZ" || &pe[..4] != b"PE\0\0" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid PE header",
        ));
    }
    let machine = u16::from_le_bytes([pe[4], pe[5]]);
    let is_dll = u16::from_le_bytes([pe[22], pe[23]]) & 0x2000 != 0;
    Ok((machine, is_dll))
}

#[derive(Hash)]
struct HelperFile {
    source: PathBuf,
    len: u64,
    modified: SystemTime,
}

impl HelperFile {
    fn new(source: PathBuf) -> io::Result<Self> {
        let metadata = source.metadata()?;
        Ok(Self {
            source,
            len: metadata.len(),
            modified: metadata.modified()?,
        })
    }

    fn destination(&self, dir: &Path) -> PathBuf {
        dir.join(
            self.source
                .file_name()
                .expect("helper source has a file name"),
        )
    }
}

fn prepare_helper(
    exe: &Path,
    system_dir: Option<&Path>,
    required: &[&str],
    cache_root: impl FnOnce() -> PathBuf,
    mut resolve_runtime: impl FnMut(&str) -> Option<PathBuf>,
) -> io::Result<PackageHelper> {
    let exe_dir = exe
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "启动助手路径无效"))?;
    if [system_dir, Some(exe_dir)]
        .into_iter()
        .any(|dir| required.iter().all(|name| has_runtime(dir, name)))
    {
        return Ok(PackageHelper {
            path: exe.to_owned(),
            _cache_lock: None,
        });
    }

    let mut siblings = Vec::new();
    for entry in fs::read_dir(exe_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
            && path.is_file()
        {
            let file = HelperFile::new(path)?;
            if file.len > 0
                || !required
                    .iter()
                    .any(|name| entry.file_name().eq_ignore_ascii_case(name))
            {
                siblings.push(file);
            }
        }
    }
    siblings.sort_unstable_by(|left, right| left.source.cmp(&right.source));
    let exe = HelperFile::new(exe.to_owned())?;
    let mut fingerprint = DefaultHasher::new();
    exe.hash(&mut fingerprint);
    siblings.hash(&mut fingerprint);

    let cache_root = cache_root();
    fs::create_dir_all(&cache_root)?;
    let cache_dir = cache_root.join(format!("{CACHE_PREFIX}{:016x}", fingerprint.finish()));
    let helper = exe.destination(&cache_dir);
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache_root.join("cache.lock"))?;
    let cache_is_ready = |dir: &Path| {
        file_len(&exe.destination(dir)) == Some(exe.len)
            && siblings
                .iter()
                .all(|file| file_len(&file.destination(dir)) == Some(file.len))
            && required
                .iter()
                .all(|name| has_runtime(Some(dir), name) || has_runtime(system_dir, name))
    };
    FileExt::lock_shared(&lock)?;
    if !cache_is_ready(&cache_dir) {
        FileExt::unlock(&lock)?;
        FileExt::lock_exclusive(&lock)?;
        // Another process may have populated the cache while this caller waited.
        if !cache_is_ready(&cache_dir) {
            let pending = tempfile::tempdir_in(&cache_root)?;
            for name in required {
                if has_runtime(Some(exe_dir), name) || has_runtime(system_dir, name) {
                    continue;
                }
                let source = resolve_runtime(name).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("缺少 {name}。请安装与 Cockpit Tools 架构匹配的 Microsoft Visual C++ 2015–2022 Redistributable，然后重试。"),
                    )
                })?;
                copy_helper_file(&HelperFile::new(source)?, &pending.path().join(name))?;
            }
            for file in std::iter::once(&exe).chain(&siblings) {
                copy_helper_file(file, &file.destination(pending.path()))?;
            }
            if !cache_is_ready(pending.path()) {
                return Err(io::Error::other(
                    "暂存期间启动助手的运行时文件发生变化，请重试。",
                ));
            }
            publish_helper(pending.path(), &cache_dir)?;
            remove_old_caches(&cache_root, &cache_dir);
        }
    }
    Ok(PackageHelper {
        path: helper,
        _cache_lock: Some(lock),
    })
}

fn publish_helper(pending: &Path, cache_dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(cache_dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::rename(pending, cache_dir)
}

fn copy_helper_file(file: &HelperFile, destination: &Path) -> io::Result<()> {
    if fs::copy(&file.source, destination)? != file.len
        || file.source.metadata()?.modified()? != file.modified
    {
        return Err(io::Error::other(format!(
            "复制期间启动助手文件发生变化：{}",
            file.source.display()
        )));
    }
    Ok(())
}

fn remove_old_caches(root: &Path, current: &Path) {
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path != current
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
                && entry.file_name().to_str().is_some_and(|name| {
                    name.strip_prefix(CACHE_PREFIX).is_some_and(|suffix| {
                        suffix.len() == 16 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
                    })
                })
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const X64_RUNTIME: &[&str] = &[VCRUNTIME, VCRUNTIME_EXTENDED];

    #[cfg(all(windows, target_feature = "crt-static"))]
    #[test]
    fn static_package_helper_uses_the_running_executable_without_staging() {
        let helper = prepare_package_helper().unwrap();
        assert_eq!(helper.path, std::env::current_exe().unwrap());
        assert!(helper._cache_lock.is_none());
    }

    struct Fixture {
        root: tempfile::TempDir,
        install: PathBuf,
        exe: PathBuf,
        system: PathBuf,
        cache: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let install = root.path().join("installed");
            let exe = install.join("cockpit-tools.exe");
            let system = root.path().join("System32");
            let cache = root.path().join("cache");
            fs::create_dir(&install).unwrap();
            fs::create_dir(&system).unwrap();
            fs::write(&exe, b"executable").unwrap();
            Self {
                root,
                install,
                exe,
                system,
                cache,
            }
        }

        fn prepare(
            &self,
            resolve: impl FnMut(&str) -> Option<PathBuf>,
        ) -> io::Result<PackageHelper> {
            prepare_helper(
                &self.exe,
                Some(&self.system),
                X64_RUNTIME,
                || self.cache.clone(),
                resolve,
            )
        }
    }

    #[test]
    fn uses_original_helper_when_either_directory_has_all_required_dlls() {
        for use_system in [true, false] {
            let fixture = Fixture::new();
            let dir = if use_system {
                &fixture.system
            } else {
                &fixture.install
            };
            for name in X64_RUNTIME {
                fs::write(dir.join(name), b"runtime").unwrap();
            }
            let helper = prepare_helper(
                &fixture.exe,
                Some(&fixture.system),
                X64_RUNTIME,
                || panic!("native fast path must not resolve a cache"),
                |_| panic!("native fast path must not search PATH"),
            )
            .unwrap();
            assert_eq!(helper.path, fixture.exe);
        }
    }

    #[test]
    fn stages_loaded_and_path_runtime_with_siblings_and_reuses_the_cache() {
        let fixture = Fixture::new();
        let root = fixture.root.path();
        let wrong_arch = root.join("x86");
        let right_arch = root.join("x64");
        fs::create_dir(&wrong_arch).unwrap();
        fs::create_dir(&right_arch).unwrap();
        write_pe(&fixture.exe, 0x8664, false);
        write_pe(&wrong_arch.join(VCRUNTIME_EXTENDED), 0x014c, true);
        write_pe(&right_arch.join(VCRUNTIME_EXTENDED), 0x8664, true);
        fs::write(right_arch.join(VCRUNTIME), b"runtime from PATH").unwrap();
        let loaded = root.join("VCRUNTIME140.DLL");
        fs::write(&loaded, b"loaded runtime").unwrap();
        fs::write(fixture.install.join("WebView2Loader.DLL"), b"webview").unwrap();
        fs::write(fixture.install.join("ignored.txt"), b"other").unwrap();

        let helper = fixture
            .prepare(|name| {
                find_runtime(
                    name,
                    (name == VCRUNTIME).then(|| loaded.clone()),
                    [wrong_arch.clone(), right_arch.clone()],
                    &fixture.exe,
                )
            })
            .unwrap();
        let dir = helper.path.parent().unwrap();
        assert!(dir.starts_with(&fixture.cache));
        assert_eq!(
            fs::read(&helper.path).unwrap(),
            fs::read(&fixture.exe).unwrap()
        );
        assert_eq!(fs::read(dir.join(VCRUNTIME)).unwrap(), b"loaded runtime");
        assert_eq!(
            fs::read(dir.join(VCRUNTIME_EXTENDED)).unwrap(),
            fs::read(right_arch.join(VCRUNTIME_EXTENDED)).unwrap()
        );
        assert_eq!(
            fs::read(dir.join("WebView2Loader.DLL")).unwrap(),
            b"webview"
        );
        assert!(!dir.join("ignored.txt").exists());
        assert!(!fixture.install.join(VCRUNTIME).exists());

        let cached_path = helper.path.clone();
        drop(helper);
        let cached = fixture
            .prepare(|_| panic!("cache hit must not search PATH"))
            .unwrap();
        assert_eq!(cached.path, cached_path);
    }

    #[test]
    fn reports_missing_runtime_before_publishing_a_partial_helper() {
        let fixture = Fixture::new();
        let primary = fixture.root.path().join(VCRUNTIME);
        fs::write(&primary, b"runtime").unwrap();
        let error = fixture
            .prepare(|name| (name == VCRUNTIME).then(|| primary.clone()))
            .err()
            .expect("the x64 helper also needs vcruntime140_1.dll");
        assert!(error.to_string().contains(VCRUNTIME_EXTENDED));
        assert!(error
            .to_string()
            .contains("Microsoft Visual C++ 2015–2022 Redistributable"));
        assert_eq!(
            fs::read_dir(&fixture.cache).unwrap().count(),
            1,
            "only the lock file remains"
        );
    }

    #[test]
    fn repairs_an_incomplete_cache_and_cleans_up_an_old_fingerprint() {
        let fixture = Fixture::new();
        fs::write(fixture.system.join(VCRUNTIME), b"system runtime").unwrap();
        fs::write(fixture.install.join(VCRUNTIME_EXTENDED), b"bundled runtime").unwrap();
        let resolve =
            |_: &str| panic!("System32 and the executable directory together supply both DLLs");
        let helper = fixture.prepare(resolve).unwrap();
        let old_path = helper.path.clone();
        let old_dir = old_path.parent().unwrap();
        assert!(old_dir.starts_with(&fixture.cache));
        assert!(!old_dir.join(VCRUNTIME).exists());
        drop(helper);

        fs::remove_file(old_dir.join(VCRUNTIME_EXTENDED)).unwrap();
        let repaired = fixture.prepare(resolve).unwrap();
        assert_eq!(repaired.path, old_path);
        assert_eq!(
            fs::read(old_dir.join(VCRUNTIME_EXTENDED)).unwrap(),
            b"bundled runtime"
        );
        drop(repaired);

        let unrelated = fixture.cache.join("unrelated");
        fs::create_dir(&unrelated).unwrap();
        File::options()
            .write(true)
            .open(&fixture.exe)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
            .unwrap();
        let updated = fixture.prepare(resolve).unwrap();
        assert_ne!(updated.path, old_path);
        assert!(!old_dir.exists());
        assert!(unrelated.is_dir());
    }

    #[test]
    fn cached_helper_holds_a_shared_lock_during_activation() {
        let fixture = Fixture::new();
        fs::write(fixture.system.join(VCRUNTIME), b"system runtime").unwrap();
        fs::write(fixture.install.join(VCRUNTIME_EXTENDED), b"bundled runtime").unwrap();
        let resolve = |_: &str| panic!("both runtime DLLs are available");
        drop(fixture.prepare(resolve).unwrap());

        let first = fixture.prepare(resolve).unwrap();
        let second = fixture.prepare(resolve).unwrap();
        let cleanup = File::options()
            .read(true)
            .write(true)
            .open(fixture.cache.join("cache.lock"))
            .unwrap();
        assert!(FileExt::try_lock_exclusive(&cleanup).is_err());
        drop(first);
        assert!(FileExt::try_lock_exclusive(&cleanup).is_err());
        drop(second);
        FileExt::try_lock_exclusive(&cleanup).unwrap();
    }

    fn write_pe(path: &Path, machine: u16, is_dll: bool) {
        let mut pe = [0; 88];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 64;
        pe[64..68].copy_from_slice(b"PE\0\0");
        pe[68..70].copy_from_slice(&machine.to_le_bytes());
        if is_dll {
            pe[87] = 0x20;
        }
        fs::write(path, pe).unwrap();
    }
}
