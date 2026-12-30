// SPDX-License-Identifier: GPL-3.0-or-later
use super::{backup, webdav};
use crate::{infrastructure::encryption, AppState};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{Emitter, Manager};
use webdav::WebDavInfo;

pub static JOB: Mutex<()> = Mutex::new(());

/// Take the backup/restore job slot without waiting. `None` means a backup,
/// restore or data-path migration is running right now.
pub fn try_job() -> Option<std::sync::MutexGuard<'static, ()>> {
    JOB.try_lock().ok()
}

/// Reserve the job slot for a destructive cleanup that must not interleave
/// with a backup or restore: a restore swaps both connections while
/// `snapshot_before_cleanup` skips its snapshot, and a backup archives the
/// files a cleanup would delete.
pub fn lock_cleanup_job() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    if crate::global_state::is_restore_in_progress() {
        return Err("正在恢复备份，请稍后再试".into());
    }
    JOB.try_lock()
        .map_err(|_| "备份或恢复正在运行，请稍后重试".to_string())
}
const DAY: i64 = 86_400_000;
const POLICY: &str = "backup-policy.json";
const REMOTE: &str = "ClipNoteBackups";

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Policy {
    local: bool,
    cloud: bool,
    account: String,
    secret: String,
    device: String,
    enabled_at: i64,
    last_upload: i64,
    retry_after: i64,
    error: String,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            local: true,
            cloud: false,
            account: String::new(),
            secret: String::new(),
            device: uuid::Uuid::new_v4().simple().to_string(),
            enabled_at: 0,
            last_upload: 0,
            retry_after: 0,
            error: String::new(),
        }
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
fn policy(dir: &Path) -> Result<Policy, String> {
    match fs::read(dir.join(POLICY)) {
        Ok(b) => serde_json::from_slice(&b).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Policy::default()),
        Err(e) => Err(err(e)),
    }
}
fn save(dir: &Path, p: &Policy) -> Result<(), String> {
    crate::infrastructure::atomic_file::replace(
        &dir.join(POLICY),
        serde_json::to_vec(p).map_err(err)?.as_slice(),
    )
    .map_err(err)
}
pub fn root(state: &AppState) -> Result<PathBuf, String> {
    Ok(state.data_dir.lock().map_err(err)?.clone())
}

// Two startup instances can share the data directory. Serialize local
// rotation, settings writes and uploads across processes as well as threads.
pub fn lock_dir(dir: &Path) -> Result<fs::File, String> {
    let folder = dir.join("backups");
    fs::create_dir_all(&folder).map_err(err)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join(".backup.lock"))
        .map_err(err)?;
    file.try_lock()
        .map_err(|_| "另一个剪记实例正在备份或恢复，请稍后重试")?;
    Ok(file)
}
fn info(state: &AppState) -> Result<WebDavInfo, String> {
    let s = state.settings_repo.get_settings()?;
    let url = s.webdav_url.trim().trim_end_matches('/');
    let parsed = url::Url::parse(url).map_err(|_| "请先填写坚果云 WebDAV 地址")?;
    if parsed.scheme() != "https"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("云备份需要不含凭据和查询参数的 HTTPS 地址".into());
    }
    if s.webdav_username.trim().is_empty() || s.webdav_password.is_empty() {
        return Err("请先填写账号和应用密码".into());
    }
    Ok(WebDavInfo {
        url: url.into(),
        username: s.webdav_username,
        password: s.webdav_password,
    })
}
fn account(i: &WebDavInfo) -> String {
    format!("{}\n{}", i.url, i.username)
}

#[derive(Serialize)]
pub struct Point {
    pub name: String,
    pub kind: String,
    pub time: i64,
    pub size: u64,
}
fn parse(name: &str, remote: bool) -> Option<Point> {
    let mut parts = name.strip_suffix(".zip")?.split('-');
    let kind = parts.next()?;
    if remote {
        if !matches!(kind, "cloud" | "daily") {
            return None;
        }
        let id = parts.next()?;
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
    } else if !matches!(kind, "auto" | "upgrade" | "restore" | "manual") {
        return None;
    }
    let stamp = parts.next()?;
    if stamp.len() != 13 || !stamp.bytes().all(|b| b.is_ascii_digit()) || parts.next().is_some() {
        return None;
    }
    Some(Point {
        name: name.into(),
        kind: kind.into(),
        time: stamp.parse().ok()?,
        size: 0,
    })
}
fn local_points(dir: &Path) -> Result<Vec<Point>, String> {
    let path = dir.join("backups");
    if !path.try_exists().map_err(err)? {
        return Ok(vec![]);
    }
    let mut points = vec![];
    for entry in fs::read_dir(path).map_err(err)? {
        // Rotation (including from another instance holding the lock) can delete
        // an archive between read_dir and stat; a vanished entry is skipped so
        // the listing and the storage stats do not fail on a transient file.
        let Ok(e) = entry else { continue };
        let Ok(file_type) = e.file_type() else { continue };
        if !file_type.is_file() {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if let Some(mut p) = parse(&e.file_name().to_string_lossy(), false) {
            p.size = meta.len();
            points.push(p);
        }
    }
    points.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.name.cmp(&b.name)));
    Ok(points)
}

const WEEK_MS: i64 = 7 * DAY;

/// What the managed backups folder holds, and how much each cleanup preset
/// would remove. Manual archives are the user's own exports: never removable.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct BackupUsage {
    pub files: u64,
    pub bytes: u64,
    pub oldest_ms: i64,
    pub keep3_files: u64,
    pub keep3_bytes: u64,
    pub days7_files: u64,
    pub days7_bytes: u64,
}

/// The two cleanup presets the storage panel offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupCleanup {
    /// Keep only the newest three managed archives.
    Keep3,
    /// Remove managed archives older than seven days.
    Days7,
}

impl BackupCleanup {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "keep3" => Ok(BackupCleanup::Keep3),
            "days7" => Ok(BackupCleanup::Days7),
            _ => Err("未知的备份清理方式".into()),
        }
    }
}

/// The archives `mode` selects out of `points` (already newest first).
///
/// `Keep3` deletes everything after the third managed archive — tighter than
/// the automatic rotation (5 auto / 3 upgrade), which is the point of a manual
/// cleanup. `Days7` deletes managed archives past the seven-day mark.
fn prune_targets<'a>(points: &'a [Point], mode: BackupCleanup, now_ms: i64) -> Vec<&'a Point> {
    let managed = points.iter().filter(|p| p.kind != "manual");
    match mode {
        BackupCleanup::Keep3 => managed.skip(3).collect(),
        BackupCleanup::Days7 => managed.filter(|p| now_ms - p.time > WEEK_MS).collect(),
    }
}

pub fn local_usage(dir: &Path) -> Result<BackupUsage, String> {
    let points = local_points(dir)?;
    let now_ms = now();
    let keep3 = prune_targets(&points, BackupCleanup::Keep3, now_ms);
    let days7 = prune_targets(&points, BackupCleanup::Days7, now_ms);
    Ok(BackupUsage {
        files: points.len() as u64,
        bytes: points.iter().map(|p| p.size).sum(),
        oldest_ms: points.iter().map(|p| p.time).min().unwrap_or(0),
        keep3_files: keep3.len() as u64,
        keep3_bytes: keep3.iter().map(|p| p.size).sum(),
        days7_files: days7.len() as u64,
        days7_bytes: days7.iter().map(|p| p.size).sum(),
    })
}

/// Delete the archives `mode` selects. Returns (removed files, freed bytes).
/// The caller holds `lock_dir` so rotation cannot race this.
pub fn prune_local(dir: &Path, mode: BackupCleanup) -> Result<(u64, u64), String> {
    let folder = dir.join("backups");
    let points = local_points(dir)?;
    let targets = prune_targets(&points, mode, now());
    let mut removed = 0u64;
    let mut freed = 0u64;
    for p in targets {
        match fs::remove_file(folder.join(&p.name)) {
            Ok(()) => {
                removed += 1;
                freed += p.size;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
    }
    Ok((removed, freed))
}

pub fn copy_to(old: &Path, new: &Path) -> Result<(), String> {
    let _lock = lock_dir(new)?;
    let folder = new.join("backups");
    for point in local_points(old)? {
        let target = folder.join(&point.name);
        if !target.try_exists().map_err(err)? {
            let file = fs::File::open(old.join("backups").join(&point.name)).map_err(err)?;
            crate::infrastructure::atomic_file::replace(&target, file).map_err(err)?;
        }
    }
    // Never inherit an unattended upload authorization from the destination.
    save(new, &policy(old)?)
}

pub fn checkpoint(dir: &Path, db: &Connection, kind: &str) -> Result<PathBuf, String> {
    let folder = dir.join("backups");
    fs::create_dir_all(&folder).map_err(err)?;
    let target = folder.join(format!("{kind}-{}.zip", now()));
    if target.try_exists().map_err(err)? {
        return Err("备份文件名冲突，请重试".into());
    }
    backup::create_backup(dir, db, &target)?;
    if let Err(e) = backup::verify_archive(&target) {
        let _ = fs::remove_file(&target);
        return Err(e);
    }
    // Manual archives are never pruned. Rotation follows a verified write.
    if kind != "manual" {
        if let Ok(points) = local_points(dir) {
            for old in points
                .iter()
                .filter(|p| p.kind == kind)
                .skip(if kind == "auto" { 5 } else { 3 })
            {
                if folder.join(&old.name) != target {
                    let _ = fs::remove_file(folder.join(&old.name));
                }
            }
        }
    }
    Ok(target)
}
pub fn before_migration(dir: &Path, db: &Connection) -> Result<(), String> {
    let known:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='clipboard_history')",[],|r|r.get(0)).map_err(err)?;
    if !known {
        return Ok(());
    }
    let version: i32 = db
        .query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let latest = crate::infrastructure::repository::migrations::LATEST_SCHEMA_VERSION;
    if version > latest {
        return Err("数据库来自更新版本，请使用新版剪记打开".into());
    }
    if version < latest {
        // The protection backup is best-effort. A busy checkpoint, a second
        // instance holding the backup lock or a locked attachment must not turn
        // a routine upgrade into an app that refuses to start at all.
        match lock_dir(dir).and_then(|_lock| checkpoint(dir, db, "upgrade")) {
            Ok(_) => log::info!("Pre-upgrade backup written before migrating schema"),
            Err(e) => log::warn!("Pre-upgrade backup skipped, migrating without it: {}", e),
        }
    }
    Ok(())
}
pub fn status(dir: &Path) -> Result<serde_json::Value, String> {
    let p = policy(dir)?;
    Ok(
        serde_json::json!({"local":p.local,"cloud":p.cloud,"lastUpload":p.last_upload,"error":p.error,"points":local_points(dir)?}),
    )
}
pub fn configure(
    state: &AppState,
    local: bool,
    cloud: bool,
    password: Option<String>,
) -> Result<(), String> {
    let dir = root(state)?;
    let mut p = policy(&dir)?;
    if cloud {
        let i = info(state)?;
        let pass = password.unwrap_or_default();
        if !pass.is_empty() {
            check_password(&pass, &i)?;
            webdav::test_connection(&i)?;
            let sealed = encryption::protect(&pass)?;
            if !sealed.starts_with(encryption::ENCRYPT_PREFIX) {
                return Err("当前系统无法安全保存备份密码".into());
            }
            p.secret = sealed;
            p.account = account(&i);
            p.enabled_at = now();
            p.last_upload = 0;
        } else if !p.cloud || p.account != account(&i) {
            return Err("请设置独立的备份密码".into());
        }
    } else {
        p.secret.clear();
        p.account.clear();
    }
    p.local = local || cloud;
    p.cloud = cloud;
    p.error.clear();
    p.retry_after = 0;
    save(&dir, &p)
}
fn check_password(pass: &str, i: &WebDavInfo) -> Result<(), String> {
    if pass.trim().chars().count() < 12 || pass == i.password {
        return Err("请使用至少 12 位且与应用密码不同的备份密码".into());
    }
    Ok(())
}

fn seal(input: &Path, output: &Path, pass: &str) -> Result<(), String> {
    let mut zip = zip::ZipWriter::new(fs::File::create(output).map_err(err)?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .with_aes_encryption(zip::AesMode::Aes256, pass);
    zip.start_file("clipnote_backup.zip", options)
        .map_err(err)?;
    std::io::copy(&mut fs::File::open(input).map_err(err)?, &mut zip).map_err(err)?;
    zip.finish().map_err(err)?.sync_all().map_err(err)
}
fn unseal(input: &Path, output: &Path, pass: &str) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(input).map_err(err)?).map_err(err)?;
    if zip.len() != 1 {
        return Err("云备份格式不正确".into());
    }
    let mut file = zip
        .by_index_decrypt(0, pass.as_bytes())
        .map_err(|_| "密码不正确或备份文件损坏")?;
    if !file.encrypted()
        || file.name() != "clipnote_backup.zip"
        || file.compression() != zip::CompressionMethod::Stored
    {
        return Err("云备份格式不正确".into());
    }
    let mut out = fs::File::create(output).map_err(err)?;
    std::io::copy(&mut file, &mut out).map_err(|_| "密码不正确或备份校验失败")?;
    out.sync_all().map_err(err)
}
fn remote_list(i: &WebDavInfo) -> Result<Vec<Point>, String> {
    let mut list = vec![];
    for item in webdav::propfind_list(&format!("{}/{REMOTE}/", i.url), i)? {
        if item.is_collection {
            continue;
        }
        if let Some(p) = parse(item.href.rsplit('/').next().unwrap_or(""), true) {
            list.push(p)
        }
    }
    list.sort_by_key(|p| std::cmp::Reverse(p.time));
    Ok(list)
}
pub fn cloud_points(state: &AppState) -> Result<Vec<Point>, String> {
    let i = info(state)?;
    let mut list = remote_list(&i)?;
    if let Ok(Some(legacy)) = webdav::get_remote_info(&i) {
        list.push(Point {
            name: "clipnote_backup.zip".into(),
            kind: "legacy".into(),
            time: 0,
            size: legacy.size.unwrap_or(0),
        });
    }
    Ok(list)
}
fn upload(
    i: &WebDavInfo,
    p: &Policy,
    archive: &Path,
    pass: &str,
    auto: bool,
) -> Result<(), String> {
    check_password(pass, i)?;
    let tmp = tempfile::tempdir().map_err(err)?;
    let sealed = tmp.path().join("encrypted.zip");
    seal(archive, &sealed, pass)?;
    if url::Url::parse(&i.url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .as_deref()
        == Some("dav.jianguoyun.com")
        && fs::metadata(&sealed).map_err(err)?.len() > 500 * 1024 * 1024
    {
        return Err("备份超过坚果云默认的 500 MB 单文件上限，请改用本地备份".into());
    }
    let kind = if auto { "daily" } else { "cloud" };
    let name = format!("{kind}-{}-{}.zip", p.device, now());
    parse(&name, true).ok_or("备份设备标识无效")?;
    let base = format!("{}/{REMOTE}", i.url);
    webdav::mkcol(&base, i)?;
    webdav::upload_archive(i, &format!("{base}/{name}"), &sealed)?;
    if auto {
        let prefix = format!("daily-{}-", p.device);
        let list = remote_list(i)?;
        if list.iter().any(|x| x.name == name) {
            for old in list.iter().filter(|x| x.name.starts_with(&prefix)).skip(7) {
                if old.name != name {
                    webdav::delete_remote(&format!("{base}/{}", old.name), i)?
                }
            }
        }
    }
    Ok(())
}
pub fn fetch(state: &AppState, dir: &Path, name: &str, password: &str) -> Result<PathBuf, String> {
    let i = info(state)?;
    let output = dir.join("backup.zip");
    if name == "clipnote_backup.zip" {
        webdav::download_archive(&i, &format!("{}/clipnote_backup.zip", i.url), &output)?;
    } else {
        parse(name, true).ok_or("云备份名称无效")?;
        let input = dir.join("encrypted.zip");
        webdav::download_archive(&i, &format!("{}/{REMOTE}/{name}", i.url), &input)?;
        unseal(&input, &output, password)?;
    }
    Ok(output)
}
pub fn local_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let p = local_points(dir)?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or("本地备份不存在")?;
    Ok(dir.join("backups").join(p.name))
}
fn create(state: &AppState, dir: &Path, kind: &str) -> Result<PathBuf, String> {
    let db = state.db.lock().map_err(err)?;
    checkpoint(dir, &db, kind)
}
pub fn manual(state: &AppState, kind: &str, password: String) -> Result<(), String> {
    let dir = root(state)?;
    match kind {
        "upgrade" | "manual" => {
            create(state, &dir, kind)?;
        }
        "cloud" => {
            let i = info(state)?;
            check_password(&password, &i)?;
            let p = policy(&dir)?;
            let tmp = tempfile::tempdir().map_err(err)?;
            let archive = tmp.path().join("backup.zip");
            {
                let db = state.db.lock().map_err(err)?;
                backup::create_backup(&dir, &db, &archive)?;
            }
            backup::verify_archive(&archive)?;
            upload(&i, &p, &archive, &password, false)?;
        }
        _ => return Err("未知备份方式".into()),
    }
    Ok(())
}
fn tick(state: &AppState) -> Result<bool, String> {
    let dir = root(state)?;
    let _lock = lock_dir(&dir)?;
    let mut p = policy(&dir)?;
    let time = now();
    if (!p.local && !p.cloud) || time < p.retry_after {
        return Ok(false);
    }
    let recent = local_points(&dir)?
        .into_iter()
        .find(|x| x.kind == "auto" && x.time <= time && time - x.time < DAY);
    let cloud_due = p.cloud && (p.last_upload > time || time - p.last_upload >= DAY);
    if (!p.local || recent.is_some()) && !cloud_due {
        return Ok(false);
    }
    let result = (|| -> Result<(), String> {
        let archive = if let Some(x) =
            recent.filter(|x| !cloud_due || (x.time >= p.enabled_at && x.time > p.last_upload))
        {
            dir.join("backups").join(x.name)
        } else {
            create(state, &dir, "auto")?
        };
        if cloud_due {
            let i = info(state)?;
            if p.account != account(&i) {
                return Err("云端账号已更改，请重新设置自动备份".into());
            }
            let pass =
                encryption::decrypt_value(&p.secret).ok_or("无法读取备份密码，请重新设置")?;
            backup::verify_archive(&archive)?;
            upload(&i, &p, &archive, &pass, true)?;
            p.last_upload = now();
        }
        Ok(())
    })();
    p.retry_after = if result.is_err() { time + 3_600_000 } else { 0 };
    p.error = result.as_ref().err().cloned().unwrap_or_default();
    save(&dir, &p)?;
    result.map(|_| true)
}
pub fn start(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        loop {
            if let Ok(_guard) = JOB.try_lock() {
                let result = tick(&app.state::<AppState>());
                if let Err(e) = &result {
                    log::warn!("自动备份失败: {e}")
                }
                if !matches!(result, Ok(false)) {
                    let _ = app.emit("backup-center-changed", ());
                }
            }
            std::thread::sleep(Duration::from_secs(900));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::{
        clipboard_repo::ClipboardRepo, migrations, settings_repo::SettingsRepo, tag_repo::TagRepo,
    };
    use std::sync::Arc;

    fn fixture(path: &Path) -> AppState {
        let db = Connection::open(path.join("clipnote.db")).unwrap();
        migrations::run_migrations(&db).unwrap();
        migrations::seed_default_settings(&db).unwrap();
        let db = Arc::new(Mutex::new(db));
        let tags = TagRepo::new(db.clone(), db.clone());
        AppState {
            db: db.clone(),
            read_db: db.clone(),
            data_dir: Arc::new(Mutex::new(path.to_owned())),
            clipboard_repo: ClipboardRepo::new(db.clone(), db.clone(), tags.clone()),
            settings_repo: SettingsRepo::new(db.clone(), db.clone()),
            tag_repo: tags,
        }
    }

    #[test]
    fn daily_is_local_by_default_and_does_not_repeat_on_restart() {
        let dir = tempfile::tempdir().unwrap();
        let state = fixture(dir.path());
        assert!(tick(&state).unwrap());
        assert!(!tick(&state).unwrap());
        assert_eq!(local_points(dir.path()).unwrap().len(), 1);
        let p = policy(dir.path()).unwrap();
        assert!(p.local && !p.cloud && p.secret.is_empty());
        configure(&state, false, false, None).unwrap();
        assert!(!policy(dir.path()).unwrap().local);
    }

    #[test]
    fn rotation_is_scoped_and_migration_captures_the_original_db() {
        let dir = tempfile::tempdir().unwrap();
        let state = fixture(dir.path());
        let db = state.db.lock().unwrap();
        let folder = dir.path().join("backups");
        fs::create_dir(&folder).unwrap();
        for n in 0..7 {
            fs::write(folder.join(format!("auto-170000000000{n}.zip")), b"old").unwrap();
        }
        let manual = checkpoint(dir.path(), &db, "manual").unwrap();
        let latest = checkpoint(dir.path(), &db, "auto").unwrap();
        assert_eq!(local_points(dir.path()).unwrap().len(), 6);
        assert!(manual.is_file());
        backup::verify_archive(&latest).unwrap();
        before_migration(dir.path(), &db).unwrap();
        assert_eq!(local_points(dir.path()).unwrap().len(), 6);
        db.execute(
            "DELETE FROM schema_migrations WHERE version=?",
            [migrations::LATEST_SCHEMA_VERSION],
        )
        .unwrap();
        before_migration(dir.path(), &db).unwrap();
        let points = local_points(dir.path()).unwrap();
        assert_eq!(points.iter().filter(|p| p.kind == "upgrade").count(), 1);
        assert!(local_path(dir.path(), "../clipnote.db").is_err());
        assert!(parse("daily-../../other-1700000000000.zip", true).is_none());
    }

    #[test]
    fn a_busy_backup_lock_does_not_block_the_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let state = fixture(dir.path());
        let db = state.db.lock().unwrap();
        db.execute(
            "DELETE FROM schema_migrations WHERE version=?",
            [migrations::LATEST_SCHEMA_VERSION],
        )
        .unwrap();
        // Another instance (or a concurrent backup) holds the lock.
        let _held = lock_dir(dir.path()).unwrap();
        before_migration(dir.path(), &db).unwrap();
        assert!(local_points(dir.path()).unwrap().iter().all(|p| p.kind != "upgrade"));
    }

    #[test]
    fn encrypted_backup_round_trip_rejects_wrong_password_and_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("source");
        let sealed = dir.path().join("encrypted");
        let out = dir.path().join("output");
        let pass = "test-only-password";
        let original = vec![0x5a; 8192];
        fs::write(&from, &original).unwrap();
        seal(&from, &sealed, pass).unwrap();
        assert!(unseal(&sealed, &out, "different-password").is_err());
        unseal(&sealed, &out, pass).unwrap();
        assert_eq!(fs::read(&out).unwrap(), original);
        let mut data = fs::read(&sealed).unwrap();
        data[1024] ^= 1;
        fs::write(&sealed, data).unwrap();
        assert!(unseal(&sealed, &out, pass).is_err());
    }
}

#[cfg(test)]
mod network_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn upload_list_download_and_restore_with_dav_multistatus() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let info = WebDavInfo {
            url: format!("http://{}/dav", listener.local_addr().unwrap()),
            username: "fixture".into(),
            password: "app-password".into(),
        };
        let peer = std::thread::spawn(move || {
            let mut bytes = vec![];
            let mut path = String::new();
            for method in ["MKCOL", "PUT", "HEAD", "PROPFIND", "GET"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(8)))
                    .unwrap();
                let mut reader = BufReader::new(&socket);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut words = first.split_whitespace();
                assert_eq!(words.next(), Some(method));
                let target = words.next().unwrap();
                let mut size = 0;
                let mut auth = false;
                loop {
                    let mut line = String::new();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line.trim().is_empty() {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    auth |= lower.starts_with("authorization: basic ");
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        size = v.trim().parse().unwrap()
                    }
                }
                assert!(auth);
                let mut code = "200 OK";
                let mut body = vec![];
                match method {
                    "MKCOL" => code = "405 Method Not Allowed",
                    "PUT" => {
                        path = target.to_owned();
                        assert!(path.starts_with("/dav/ClipNoteBackups/cloud-"));
                        bytes.resize(size, 0);
                        reader.read_exact(&mut bytes).unwrap();
                        code = "201 Created";
                    }
                    "HEAD" => assert_eq!(target, path),
                    "PROPFIND" => {
                        code = "207 Multi-Status";
                        body=format!(r#"<D:multistatus xmlns:D="DAV:"><D:response><D:href>{path}</D:href></D:response></D:multistatus>"#).into_bytes();
                    }
                    "GET" => {
                        assert_eq!(target, path);
                        body = bytes.clone();
                    }
                    _ => unreachable!(),
                }
                let n = if method == "HEAD" {
                    bytes.len()
                } else {
                    body.len()
                };
                write!(
                    socket,
                    "HTTP/1.1 {code}\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
                socket.write_all(&body).unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let db = Connection::open(dir.path().join("clipnote.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE clipboard_history(id INTEGER);INSERT INTO clipboard_history VALUES(101);",
        )
        .unwrap();
        let source = checkpoint(dir.path(), &db, "manual").unwrap();
        let pass = "test-only-secret";
        upload(&info, &Policy::default(), &source, pass, false).unwrap();
        let list = remote_list(&info).unwrap();
        assert_eq!(list.len(), 1);
        let enc = dir.path().join("cloud.zip");
        webdav::download_archive(
            &info,
            &format!("{}/{REMOTE}/{}", info.url, list[0].name),
            &enc,
        )
        .unwrap();
        peer.join().unwrap();
        let archive = dir.path().join("plain.zip");
        unseal(&enc, &archive, pass).unwrap();
        backup::verify_archive(&archive).unwrap();
        let fresh = tempfile::tempdir().unwrap();
        // Even a new installation has an openable library before the restore
        // command replaces it and retains its rollback copy.
        let initial = Connection::open(fresh.path().join("clipnote.db")).unwrap();
        initial
            .execute_batch("CREATE TABLE clipboard_history(id INTEGER);")
            .unwrap();
        checkpoint(fresh.path(), &initial, "restore").unwrap();
        drop(initial);
        backup::restore_backup(fresh.path(), &archive).unwrap();
        let restored = Connection::open(fresh.path().join("clipnote.db")).unwrap();
        backup::finish_restore(fresh.path()).unwrap();
        assert_eq!(local_points(fresh.path()).unwrap()[0].kind, "restore");
        assert_eq!(
            restored
                .query_row("SELECT id FROM clipboard_history", [], |r| r
                    .get::<_, i32>(0))
                .unwrap(),
            101
        );
    }

    #[test]
    fn second_instance_cannot_rotate_during_backup() {
        let dir = tempfile::tempdir().unwrap();
        let held = lock_dir(dir.path()).unwrap();
        assert!(lock_dir(dir.path()).is_err());
        drop(held);
        assert!(lock_dir(dir.path()).is_ok());
    }
    fn write_point(dir: &Path, name: &str, bytes: usize) {
        let folder = dir.join("backups");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn cleanup_presets_never_select_manual_exports() {
        let dir = tempfile::tempdir().unwrap();
        let t = now();
        write_point(dir.path(), &format!("auto-{}.zip", t), 10);
        write_point(dir.path(), &format!("auto-{}.zip", t - DAY), 20);
        write_point(dir.path(), &format!("auto-{}.zip", t - 2 * DAY), 30);
        write_point(dir.path(), &format!("auto-{}.zip", t - 3 * DAY), 40);
        write_point(dir.path(), &format!("upgrade-{}.zip", t - 8 * DAY), 50);
        write_point(dir.path(), &format!("manual-{}.zip", t - 10 * DAY), 60);

        let usage = local_usage(dir.path()).unwrap();
        assert_eq!(usage.files, 6);
        assert_eq!(usage.bytes, 210);
        assert_eq!(usage.oldest_ms, t - 10 * DAY);
        // Managed archives newest first: auto t, t-1d, t-2d, t-3d, upgrade t-8d.
        assert_eq!((usage.keep3_files, usage.keep3_bytes), (2, 90));
        assert_eq!((usage.days7_files, usage.days7_bytes), (1, 50));

        assert_eq!(prune_local(dir.path(), BackupCleanup::Keep3).unwrap(), (2, 90));
        let left: Vec<String> = local_points(dir.path())
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(left.len(), 4);
        assert!(left.iter().any(|n| n.starts_with("manual-")), "manual export kept");
        assert!(!left.iter().any(|n| n.starts_with("upgrade-")));
        assert_eq!(prune_local(dir.path(), BackupCleanup::Days7).unwrap(), (0, 0));
    }

    #[test]
    fn days7_prunes_only_managed_archives_past_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let t = now();
        write_point(dir.path(), &format!("auto-{}.zip", t - 8 * DAY), 5);
        write_point(dir.path(), &format!("restore-{}.zip", t - 40 * DAY), 7);
        write_point(dir.path(), &format!("manual-{}.zip", t - 400 * DAY), 9);
        write_point(dir.path(), &format!("auto-{}.zip", t - 6 * DAY), 11);
        let usage = local_usage(dir.path()).unwrap();
        assert_eq!((usage.days7_files, usage.days7_bytes), (2, 12));
        assert_eq!(prune_local(dir.path(), BackupCleanup::Days7).unwrap(), (2, 12));
        assert_eq!(local_points(dir.path()).unwrap().len(), 2);
    }

    #[test]
    fn cleanup_mode_parser_rejects_unknown_values() {
        assert!(BackupCleanup::parse("nope").is_err());
        assert_eq!(BackupCleanup::parse("keep3").unwrap(), BackupCleanup::Keep3);
        assert_eq!(BackupCleanup::parse("days7").unwrap(), BackupCleanup::Days7);
    }
}
