use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipArchive;

const BACKUP_VERSION: u32 = 1;

pub fn create_backup(data_dir: &Path, db: &rusqlite::Connection, to_path: &Path) -> Result<(), String> {
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .map_err(|e| format!("数据库检查点失败: {}", e))?;

    let file = std::fs::File::create(to_path)
        .map_err(|e| format!("创建备份文件失败: {}", e))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let manifest = serde_json::json!({
        "version": BACKUP_VERSION,
        "app": "clipnote",
        "timestamp": chrono::Utc::now().to_rfc3339(),
    });
    zip.start_file("manifest.json", options)
        .map_err(|e| format!("写入清单失败: {}", e))?;
    zip.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes())
        .map_err(|e| format!("写入清单失败: {}", e))?;

    let db_path = data_dir.join("clipnote.db");
    if db_path.exists() {
        add_file_to_zip(&mut zip, "clipnote.db", &db_path, options)?;
    }

    let attachments_dir = data_dir.join("attachments");
    if attachments_dir.exists() {
        add_dir_to_zip(&mut zip, &attachments_dir, "attachments", options)?;
    }

    zip.finish().map_err(|e| format!("完成备份失败: {}", e))?;
    Ok(())
}

pub fn restore_backup(data_dir: &Path, from_path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(from_path)
        .map_err(|e| format!("打开备份文件失败: {}", e))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("无效的备份文件: {}", e))?;

    let manifest_str = {
        let mut f = archive.by_name("manifest.json")
            .map_err(|_| "备份文件缺少清单".to_string())?;
        let mut s = String::new();
        f.read_to_string(&mut s)
            .map_err(|e| format!("读取清单失败: {}", e))?;
        s
    };
    let manifest: serde_json::Value = serde_json::from_str(&manifest_str)
        .map_err(|e| format!("清单格式错误: {}", e))?;
    let version = manifest["version"].as_u64().unwrap_or(0) as u32;
    if version > BACKUP_VERSION {
        return Err("备份版本不兼容，请更新应用".to_string());
    }

    let attachments_dir = data_dir.join("attachments");
    if attachments_dir.exists() {
        let _ = std::fs::remove_dir_all(&attachments_dir);
    }

    let canonical_base = data_dir.canonicalize()
        .map_err(|e| format!("无法解析数据目录: {}", e))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)
            .map_err(|e| format!("读取备份条目失败: {}", e))?;
        let name = entry.name().to_string();
        if name == "manifest.json" {
            continue;
        }

        // Reject obvious path traversal patterns
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err(format!("备份文件包含非法路径: {}", name));
        }
        #[cfg(windows)]
        if name.len() > 1 && name.as_bytes()[1] == b':' {
            return Err(format!("备份文件包含非法路径: {}", name));
        }

        let out_path = data_dir.join(&name);
        if name.ends_with('/') {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("创建目录失败: {}", e))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败: {}", e))?;
            }
            // Defense in depth: verify parent stays within data_dir
            let canonical_parent = out_path.parent()
                .and_then(|p| p.canonicalize().ok())
                .unwrap_or_else(|| data_dir.to_path_buf());
            if !canonical_parent.starts_with(&canonical_base) {
                return Err("备份文件包含非法路径".to_string());
            }

            let mut out_file = std::fs::File::create(&out_path)
                .map_err(|e| format!("写入文件失败: {}", e))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("解压失败: {}", e))?;
        }
    }

    Ok(())
}

fn add_file_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    name: &str,
    path: &Path,
    options: SimpleFileOptions,
) -> Result<(), String> {
    zip.start_file(name, options)
        .map_err(|e| format!("添加文件失败: {}", e))?;
    let mut f = std::fs::File::open(path)
        .map_err(|e| format!("打开文件失败: {}", e))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| format!("读取文件失败: {}", e))?;
    zip.write_all(&buf)
        .map_err(|e| format!("写入文件失败: {}", e))?;
    Ok(())
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = format!("{}/{}", prefix, entry.file_name().to_string_lossy());
        if path.is_dir() {
            add_dir_to_zip(zip, &path, &name, options)?;
        } else {
            add_file_to_zip(zip, &name, &path, options)?;
        }
    }
    Ok(())
}
