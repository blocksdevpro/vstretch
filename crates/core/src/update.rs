//! Checks stable GitHub releases and verifies downloads before replacing the app.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::https;

const RELEASE_API: &str = "https://api.github.com/repos/blocksdevpro/vstretch/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/blocksdevpro/vstretch/releases/download/";
const MAX_BINARY_SIZE: u64 = 64 * 1024 * 1024;
/// Far more than GitHub says about one release.
const MAX_ANSWER_SIZE: u64 = 4 * 1024 * 1024;

/// A newer stable release whose download URL, size, and digest passed validation.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    download_url: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

pub fn check() -> Result<Option<Release>> {
    let answer = https::get(
        RELEASE_API,
        "application/vnd.github+json",
        MAX_ANSWER_SIZE,
        Duration::from_secs(10),
    )?;
    let release = serde_json::from_slice(&answer).context("invalid GitHub release response")?;
    select_release(release, &Version::parse(env!("CARGO_PKG_VERSION"))?)
}

fn select_release(release: GithubRelease, current: &Version) -> Result<Option<Release>> {
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .context("invalid release version")?;
    if release.draft || release.prerelease || !version.pre.is_empty() || version <= *current {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == "vstretch.exe")
        .context("release has no Windows executable")?;
    let expected_url = format!("{DOWNLOAD_PREFIX}{}/vstretch.exe", release.tag_name);
    ensure!(
        asset.browser_download_url == expected_url,
        "unexpected release download URL"
    );
    ensure!(
        asset.size > 0 && asset.size <= MAX_BINARY_SIZE,
        "invalid release binary size"
    );
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .context("release has no SHA-256 digest")?;
    ensure!(
        sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid release SHA-256 digest"
    );
    Ok(Some(Release {
        version,
        download_url: asset.browser_download_url,
        size: asset.size,
        sha256: sha256.to_ascii_lowercase(),
    }))
}

pub fn install(release: &Release) -> Result<()> {
    let bytes = https::get(
        &release.download_url,
        "application/octet-stream",
        release.size,
        Duration::from_secs(120),
    )?;
    install_download(&bytes, release, refresh_integration)
}

/// `refresh_integration` repairs shortcuts and startup, which tests must not.
fn install_download(
    bytes: &[u8],
    release: &Release,
    refresh_integration: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    verify_binary(bytes, release)?;
    let executable =
        strip_verbatim_prefix(&std::env::current_exe().context("locate vstretch.exe")?);
    let directory = executable.parent().context("executable has no directory")?;
    // The installer uses the same exclusive file handle, including during repairs.
    let _lock = installation_lock(directory)?;
    // Stage on the same volume as vstretch.exe and close the write handle before
    // self_replace reads/moves it so Windows sharing policies never block replacement.
    let mut staged = tempfile::Builder::new()
        .prefix("vstretch-update-")
        .suffix(".exe")
        .tempfile_in(directory)
        .context("stage update")?;
    staged.write_all(bytes).context("write update")?;
    staged.as_file().sync_all().context("flush update")?;
    let staged_path = staged.into_temp_path();
    replace_executable(&staged_path)?;
    drop(staged_path);
    cleanup_old_backups(directory);
    refresh_integration(&executable).context(
        "executable updated, but Windows integration repair failed; rerun the installer",
    )?;
    // Release our lock before syncing any other linked vstretch.exe copies
    // (such as Desktop/Start Menu shortcut or Run targets in another folder).
    drop(_lock);
    if is_vstretch_exe_name(&executable) {
        sync_linked_installations(&executable, bytes, &release.sha256);
    }
    Ok(())
}

/// The path as other programs know it, without `\\?\`.
pub(crate) fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(plain) = text.strip_prefix(r"\\?\") {
        PathBuf::from(plain)
    } else {
        path.to_path_buf()
    }
}

fn is_vstretch_exe_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("vstretch.exe"))
}

fn normalized_key(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim_prefix(&resolved)
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn cleanup_old_backups(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with(".vstretch-old-") && name.ends_with(".exe") {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Atomically replaces another `vstretch.exe` binary on disk (even if currently
/// running, since Windows allows renaming a running image) under that folder's
/// `.install.lock`, rolling back if the final move fails.
fn replace_other_executable(target: &Path, bytes: &[u8], expected_sha256: &str) -> Result<bool> {
    let directory = target
        .parent()
        .context("target executable has no directory")?;
    let _lock = installation_lock(directory)?;
    if let Ok(existing) = fs::read(target)
        && format!("{:x}", Sha256::digest(&existing)) == expected_sha256
    {
        cleanup_old_backups(directory);
        return Ok(false);
    }
    let mut staged = tempfile::Builder::new()
        .prefix(".vstretch-sync-")
        .suffix(".exe")
        .tempfile_in(directory)
        .context("stage linked update")?;
    staged.write_all(bytes).context("write linked update")?;
    staged.as_file().sync_all().context("flush linked update")?;
    let staged_path = staged.into_temp_path();

    let backup = directory.join(format!(
        ".vstretch-old-{}-{}.exe",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::rename(target, &backup).context("move previous linked vstretch.exe aside")?;
    if let Err(error) = fs::rename(&staged_path, target) {
        let _ = fs::rename(&backup, target);
        return Err(error).context("install linked vstretch.exe; original kept");
    }
    // Keep staged_path from trying to remove the moved file.
    let _ = staged_path.keep();
    let _ = fs::remove_file(&backup);
    cleanup_old_backups(directory);
    Ok(true)
}

/// Reads the target paths of existing Desktop and Start Menu `vstretch.lnk` shortcuts.
fn shortcut_targets() -> Vec<PathBuf> {
    let Ok(system_root) = std::env::var("SystemRoot") else {
        return Vec::new();
    };
    let powershell =
        PathBuf::from(system_root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // Otherwise PowerShell writes in the code page of old consoles, and a user
    // name with other letters arrives broken.
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$shell = New-Object -ComObject WScript.Shell
try {
    foreach ($f in @([Environment]::GetFolderPath('DesktopDirectory'), [Environment]::GetFolderPath('Programs'))) {
        if (-not $f) { continue }
        $lnk = Join-Path $f 'vstretch.lnk'
        if (Test-Path -LiteralPath $lnk) {
            $s = $shell.CreateShortcut($lnk)
            try { if ($s.TargetPath) { [Console]::Out.WriteLine($s.TargetPath) } }
            finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($s) }
        }
    }
} finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell) }
"#;
    let Ok(output) = Command::new(powershell)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Best-effort sync of any other `vstretch.exe` copy pointed to by Desktop/Start
/// Menu shortcuts, Windows Startup (`Run\Vstretch`), or the standard install dir.
///
/// Prevents a common edge case where a user updates one copy (e.g. from PATH or
/// a downloaded folder) while their Desktop shortcut or Start with Windows still
/// launches an older copy in another folder.
fn sync_linked_installations(current: &Path, bytes: &[u8], expected_sha256: &str) {
    let mut candidates = shortcut_targets();
    if let Ok(Some(run_target)) = crate::startup::registered_executable() {
        candidates.push(run_target);
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let standard = PathBuf::from(local_app_data)
            .join("vstretch")
            .join("bin")
            .join("vstretch.exe");
        if standard.exists() {
            candidates.push(standard);
        }
    }

    let current_key = normalized_key(current);
    let mut seen = std::collections::HashSet::new();
    seen.insert(current_key);

    for candidate in candidates {
        let clean = strip_verbatim_prefix(&candidate);
        if !is_vstretch_exe_name(&clean) || !clean.is_file() {
            continue;
        }
        let key = normalized_key(&clean);
        if !seen.insert(key) {
            continue;
        }
        if let Ok(updated) = replace_other_executable(&clean, bytes, expected_sha256)
            && updated
        {
            let _ = refresh_integration(&clean);
        }
    }
}

fn installation_lock(directory: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(directory.join(".install.lock"))
        .context("installation is busy or not writable; close other installers and retry")
}

fn refresh_integration(executable: &Path) -> Result<()> {
    let mut script = tempfile::Builder::new().suffix(".ps1").tempfile()?;
    script.write_all(include_bytes!("../../../install.ps1"))?;
    script.flush()?;
    // PowerShell opens scripts with sharing that excludes a live writer.
    let script = script.into_temp_path();
    let powershell = PathBuf::from(std::env::var_os("SystemRoot").context("locate Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let output = Command::new(powershell)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .arg("-RepairExecutable")
        .arg(executable)
        .arg("-RefreshExistingOnly")
        .output()
        .context("run Windows integration repair")?;
    ensure!(
        output.status.success(),
        "Windows integration repair: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

/// Remembers the original launch path, even when Windows renames the running image.
pub struct ExecutableWatch {
    path: PathBuf,
    modified: std::time::SystemTime,
    length: u64,
    digest: Vec<u8>,
}

/// What [`ExecutableWatch::check`] found at the launch path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Executable {
    Same,
    /// Someone is still replacing it. Look again shortly.
    Busy,
    Replaced,
}

fn digest_file(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut hash = Sha256::new();
    // In pieces, so the whole executable never sits in memory.
    let mut file = File::open(path)?;
    let mut piece = [0; 64 * 1024];
    loop {
        let length = file.read(&mut piece)?;
        if length == 0 {
            return Ok(hash.finalize().to_vec());
        }
        hash.update(&piece[..length]);
    }
}

impl ExecutableWatch {
    pub fn new(path: PathBuf) -> Result<Self> {
        let metadata = fs::metadata(&path)?;
        Ok(Self {
            digest: digest_file(&path)?,
            modified: metadata.modified()?,
            length: metadata.len(),
            path,
        })
    }

    /// Call when something changed in the executable's folder. A missing file
    /// counts as the same: putting it back is another change in that folder.
    pub fn check(&mut self) -> Executable {
        let (Some(directory), Ok(metadata)) = (self.path.parent(), fs::metadata(&self.path)) else {
            return Executable::Same;
        };
        let Ok(modified) = metadata.modified() else {
            return Executable::Same;
        };
        if metadata.len() == self.length && modified == self.modified {
            return Executable::Same;
        }
        // Don't restart until replacement and shell repairs have both finished.
        let Ok(_lock) = installation_lock(directory) else {
            return Executable::Busy;
        };
        match digest_file(&self.path) {
            Ok(digest) if digest == self.digest => {
                // The same version was installed again. Don't read it all next time.
                self.modified = modified;
                self.length = metadata.len();
                Executable::Same
            }
            Ok(_) => Executable::Replaced,
            Err(_) => Executable::Busy,
        }
    }
}

fn replace_executable(replacement: &Path) -> Result<()> {
    let executable = std::env::current_exe()
        .context("locate vstretch.exe")?
        .canonicalize()
        .context("resolve vstretch.exe path")?;
    let directory = executable.parent().context("executable has no directory")?;
    let backup = tempfile::Builder::new()
        .prefix("vstretch-backup-")
        .suffix(".exe")
        .tempfile_in(directory)
        .context("back up vstretch.exe; move it to a writable folder if access is denied")?;
    fs::copy(&executable, backup.path()).context("back up vstretch.exe")?;

    // self-replace can move the original away before copying the replacement fails.
    if let Err(error) = self_replace::self_replace(replacement) {
        if executable.exists() {
            return Err(error).context("replace vstretch.exe; existing executable was kept");
        }
        if let Err(restore) = backup.persist_noclobber(&executable) {
            let mut backup = restore.file;
            backup.disable_cleanup(true);
            anyhow::bail!(
                "update failed: {error}; restore failed: {}; original executable is saved at {}",
                restore.error,
                backup.path().display()
            );
        }
        return Err(error).context("update failed; original executable was restored");
    }
    Ok(())
}

fn verify_binary(bytes: &[u8], release: &Release) -> Result<()> {
    ensure!(
        bytes.len() as u64 == release.size,
        "update download size does not match the release"
    );
    ensure!(
        format!("{:x}", Sha256::digest(bytes)) == release.sha256,
        "update checksum mismatch; existing executable was kept"
    );
    ensure!(
        bytes.starts_with(b"MZ"),
        "update is not a Windows executable"
    );
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn release(tag: &str) -> GithubRelease {
        GithubRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![GithubAsset {
                name: "vstretch.exe".into(),
                browser_download_url: format!("{DOWNLOAD_PREFIX}{tag}/vstretch.exe"),
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"MZ!"))),
            }],
        }
    }

    pub fn available_release() -> Release {
        select_release(release("v9.0.0"), &Version::parse("1.2.0").unwrap())
            .unwrap()
            .unwrap()
    }

    #[test]
    fn replaces_a_running_executable_on_windows() {
        use std::{fs, process::Command};
        const CHILD_REPLACEMENT: &str = "VSTRETCH_SELF_REPLACE_TEST";
        if let Some(replacement) = std::env::var_os(CHILD_REPLACEMENT) {
            let bytes = fs::read(replacement).unwrap();
            let mut release = available_release();
            release.size = bytes.len() as u64;
            release.sha256 = format!("{:x}", Sha256::digest(&bytes));
            // Exercise verified staging, replacement and the shared install lock
            // in the running child. The repair script would look for the real
            // shortcuts and startup entry, so tests/install.Tests.ps1 covers it.
            let mut repaired = None;
            install_download(&bytes, &release, |executable| {
                repaired = Some(executable.to_path_buf());
                Ok(())
            })
            .unwrap();
            let executable = strip_verbatim_prefix(&std::env::current_exe().unwrap());
            assert_eq!(repaired, Some(executable));
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("vstretch-test.exe");
        let replacement = directory.path().join("replacement.exe");
        let mut updated = fs::read(std::env::current_exe().unwrap()).unwrap();
        fs::write(&original, &updated).unwrap();
        // A PE overlay keeps the test executable runnable and gives it a different hash.
        updated.extend_from_slice(b"vstretch replacement test");
        fs::write(&replacement, &updated).unwrap();
        let child = Command::new(&original)
            .args([
                "--exact",
                "update::tests::replaces_a_running_executable_on_windows",
            ])
            .env(CHILD_REPLACEMENT, &replacement)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(fs::read(&original).unwrap(), updated);
        assert!(
            Command::new(&original)
                .arg("--list")
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    #[test]
    #[ignore = "asks GitHub for the latest release and downloads it"]
    fn github_answers_through_windows_networking() {
        let answer = https::get(
            RELEASE_API,
            "application/vnd.github+json",
            MAX_ANSWER_SIZE,
            Duration::from_secs(10),
        )
        .unwrap();
        let latest = serde_json::from_slice(&answer).unwrap();
        let release = select_release(latest, &Version::new(0, 0, 1))
            .unwrap()
            .unwrap();
        let wait = Duration::from_secs(30);
        // GitHub sends downloads on to another server.
        let bytes = https::get(&release.download_url, "*/*", release.size, wait).unwrap();
        verify_binary(&bytes, &release).unwrap();
        assert!(https::get(&release.download_url, "*/*", 10, wait).is_err());
        let missing = format!("{DOWNLOAD_PREFIX}v0.0.0/vstretch.exe");
        let error = https::get(&missing, "*/*", 10, wait).unwrap_err();
        assert!(format!("{error:#}").contains("404"), "{error:#}");
    }

    #[test]
    fn failed_replacement_keeps_a_runnable_executable() {
        use std::{fs, process::Command};
        const CHILD_FAILURE: &str = "VSTRETCH_FAILED_REPLACE_TEST";
        if std::env::var_os(CHILD_FAILURE).is_some() {
            let executable = std::env::current_exe().unwrap();
            let missing = executable.with_file_name("missing-replacement.exe");
            assert!(replace_executable(&missing).is_err());
            assert!(executable.exists(), "failed update removed the executable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("vstretch-test.exe");
        let original = fs::read(std::env::current_exe().unwrap()).unwrap();
        fs::write(&executable, &original).unwrap();
        let child = Command::new(&executable)
            .args([
                "--exact",
                "update::tests::failed_replacement_keeps_a_runnable_executable",
            ])
            .env(CHILD_FAILURE, "1")
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        assert_eq!(fs::read(&executable).unwrap(), original);
        assert!(
            Command::new(&executable)
                .arg("--list")
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    #[test]
    fn compares_versions_numerically_and_never_downgrades() {
        let current = Version::parse("1.2.0").unwrap();
        assert!(
            select_release(release("v1.10.0"), &current)
                .unwrap()
                .is_some()
        );
        assert!(
            select_release(release("v1.2.0"), &current)
                .unwrap()
                .is_none()
        );
        assert!(
            select_release(release("v1.1.1"), &current)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn ignores_drafts_and_prereleases() {
        let current = Version::parse("1.2.0").unwrap();
        let mut draft = release("v2.0.0");
        draft.draft = true;
        assert!(select_release(draft, &current).unwrap().is_none());
        let mut preview = release("v2.0.0");
        preview.prerelease = true;
        assert!(select_release(preview, &current).unwrap().is_none());
        assert!(
            select_release(release("v2.0.0-beta.1"), &current)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn rejects_missing_asset_digest_and_external_url() {
        let current = Version::parse("1.2.0").unwrap();
        let mut missing = release("v2.0.0");
        missing.assets.clear();
        assert!(select_release(missing, &current).is_err());
        let mut unsigned = release("v2.0.0");
        unsigned.assets[0].digest = None;
        assert!(select_release(unsigned, &current).is_err());
        let mut external = release("v2.0.0");
        external.assets[0].browser_download_url = "https://example.com/vstretch.exe".into();
        assert!(select_release(external, &current).is_err());
    }

    #[test]
    fn verifies_download_before_replacement() {
        let selected = select_release(release("v2.0.0"), &Version::parse("1.2.0").unwrap())
            .unwrap()
            .unwrap();
        assert!(verify_binary(b"MZ!", &selected).is_ok());
        assert!(verify_binary(b"MZ", &selected).is_err());
        assert!(verify_binary(b"MZ?", &selected).is_err());
        let mut invalid = selected;
        invalid.sha256 = format!("{:x}", Sha256::digest(b"bad"));
        assert!(verify_binary(b"bad", &invalid).is_err());
    }

    #[test]
    fn waits_for_installation_then_detects_the_replaced_image() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("vstretch.exe");
        fs::write(&executable, b"old image").unwrap();
        let mut watch = ExecutableWatch::new(executable.clone()).unwrap();
        assert_eq!(watch.check(), Executable::Same);
        let lock = installation_lock(directory.path()).unwrap();
        assert!(installation_lock(directory.path()).is_err());
        fs::remove_file(&executable).unwrap();
        assert_eq!(watch.check(), Executable::Same);
        fs::write(&executable, b"updated image").unwrap();
        assert_eq!(
            watch.check(),
            Executable::Busy,
            "restarted before shell repair completed"
        );
        drop(lock);
        assert_eq!(watch.check(), Executable::Replaced);
    }

    #[test]
    fn unchanged_or_temporarily_missing_image_does_not_restart() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("vstretch.exe");
        fs::write(&executable, b"old image").unwrap();
        let mut watch = ExecutableWatch::new(executable.clone()).unwrap();
        let backup = directory.path().join("backup.exe");
        fs::rename(&executable, &backup).unwrap();
        assert_eq!(watch.check(), Executable::Same);
        fs::write(&executable, b"old image").unwrap();
        assert_eq!(
            watch.check(),
            Executable::Same,
            "identical content should not restart"
        );
    }

    #[test]
    fn strip_verbatim_and_vstretch_name_helpers_handle_edge_cases() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\C:\Users\Player\vstretch.exe")),
            PathBuf::from(r"C:\Users\Player\vstretch.exe")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\vstretch.exe")),
            PathBuf::from(r"\\server\share\vstretch.exe")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"C:\Tools\vstretch.exe")),
            PathBuf::from(r"C:\Tools\vstretch.exe")
        );
        assert!(is_vstretch_exe_name(Path::new(r"C:\Tools\VSTRETCH.EXE")));
        assert!(!is_vstretch_exe_name(Path::new(r"C:\Tools\portable.exe")));
        assert!(!is_vstretch_exe_name(Path::new(
            r"C:\Tools\vstretch-test.exe"
        )));
    }

    #[test]
    fn replace_other_executable_syncs_older_copy_skips_current_and_respects_lock() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("vstretch.exe");
        fs::write(&target, b"MZold").unwrap();

        let new_bytes = b"MZnew-v1.4.1";
        let new_hash = format!("{:x}", Sha256::digest(new_bytes));

        // First replacement updates the older copy and removes backup files.
        assert!(replace_other_executable(&target, new_bytes, &new_hash).unwrap());
        assert_eq!(fs::read(&target).unwrap(), new_bytes);
        let leftover_backups = fs::read_dir(directory.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".vstretch-old-")
            })
            .count();
        assert_eq!(leftover_backups, 0);

        // Second call sees matching SHA-256 and skips replacement.
        assert!(!replace_other_executable(&target, new_bytes, &new_hash).unwrap());

        // Holding the directory's installation lock rejects concurrent replacement.
        let _lock = installation_lock(directory.path()).unwrap();
        let newer = b"MZnewer";
        let newer_hash = format!("{:x}", Sha256::digest(newer));
        assert!(replace_other_executable(&target, newer, &newer_hash).is_err());
        assert_eq!(fs::read(&target).unwrap(), new_bytes);
    }
}
