use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, Context};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EverythingSearchResultItem {
    pub path: String,
    pub name: String,
    pub dir: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EverythingStatus {
    pub available: bool,
    pub es_path: Option<String>,
    pub everything_exe: Option<String>,
}

fn find_es_exe() -> Option<String> {
    let candidates = [
        r"C:\Program Files\Everything\es.exe",
        r"C:\Program Files (x86)\Everything\es.exe",
    ];
    for candidate in candidates {
        if Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }

    let mut cmd = Command::new("es.exe");
    cmd.arg("-get-everything-version");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    if cmd.output().map(|o| o.status.success()).unwrap_or(false) {
        return Some("es.exe".to_string());
    }

    None
}

fn find_everything_exe() -> Option<String> {
    let candidates = [
        r"C:\Program Files\Everything\Everything.exe",
        r"C:\Program Files (x86)\Everything\Everything.exe",
    ];
    for candidate in candidates {
        if Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }

    if let Some(es) = find_es_exe() {
        let sibling = PathBuf::from(es).with_file_name("Everything.exe");
        if sibling.exists() {
            return Some(sibling.to_string_lossy().to_string());
        }
    }

    None
}

pub fn get_status() -> EverythingStatus {
    let es_path = find_es_exe();
    let everything_exe = find_everything_exe();

    let available = if let Some(ref es) = es_path {
        let mut cmd = Command::new(es);
        cmd.arg("-n").arg("1").arg("ext:cbz");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    } else {
        false
    };

    EverythingStatus {
        available,
        es_path,
        everything_exe,
    }
}

fn split_query_tokens(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in query.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    tokens.push(trimmed.to_string());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        tokens.push(trimmed.to_string());
    }

    tokens
}

pub async fn search_files(
    query: String,
    archives_only: bool,
    limit: usize,
) -> anyhow::Result<Vec<EverythingSearchResultItem>> {
    tokio::task::spawn_blocking(move || {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let es_path =
            find_es_exe().ok_or_else(|| anyhow!("es.exe not found; please install Everything CLI"))?;

        let safe_limit = limit.clamp(1, 200);
        let mut args: Vec<String> = vec![
            "-n".to_string(),
            safe_limit.to_string(),
            "-full-path-and-name".to_string(),
            "!$RECYCLE.BIN".to_string(),
            "!.downloading-".to_string(),
            "!.packing-".to_string(),
        ];

        if archives_only {
            args.push("ext:cbz;zip;rar;7z;pdf".to_string());
        }

        args.extend(split_query_tokens(trimmed));

        let mut cmd = Command::new(&es_path);
        cmd.args(&args);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let output = cmd
            .output()
            .context(format!("Failed to execute `{es_path}`"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!(
                "es.exe exited with status {}: {}",
                output.status,
                stderr.trim()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut items = Vec::new();
        for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let path_obj = Path::new(line);
            let name = path_obj
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| line.to_string());
            let dir = path_obj
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let (is_dir, size, modified_at) = match std::fs::metadata(path_obj) {
                Ok(meta) => {
                    let modified_str = meta
                        .modified()
                        .ok()
                        .map(|t| {
                            let dt: DateTime<Local> = DateTime::from(t);
                            dt.format("%Y-%m-%d %H:%M").to_string()
                        })
                        .unwrap_or_default();
                    (meta.is_dir(), meta.len(), modified_str)
                }
                Err(_) => (false, 0, String::new()),
            };

            items.push(EverythingSearchResultItem {
                path: line.to_string(),
                name,
                dir,
                is_dir,
                size,
                modified_at,
            });
        }

        Ok(items)
    })
    .await
    .context("Everything search task failed")?
}

pub fn open_in_everything(query: &str) -> anyhow::Result<()> {
    let exe = find_everything_exe().ok_or_else(|| anyhow!("Everything.exe not found"))?;
    let trimmed = query.trim();
    Command::new(&exe)
        .arg("-search")
        .arg(trimmed)
        .spawn()
        .context(format!("Failed to launch Everything `{exe}`"))?;
    Ok(())
}

pub fn open_file_default(app: &AppHandle, path: &str) -> anyhow::Result<()> {
    app.opener()
        .open_path(path, None::<&str>)
        .context(format!("Failed to open `{path}`"))?;
    Ok(())
}

pub fn rename_file(path: &str, new_name: &str) -> anyhow::Result<String> {
    let trimmed_name = new_name.trim();
    if trimmed_name.is_empty()
        || trimmed_name.contains('/')
        || trimmed_name.contains('\\')
    {
        return Err(anyhow!("Invalid file name `{trimmed_name}`"));
    }

    let src = Path::new(path);
    if !src.exists() {
        return Err(anyhow!("Path does not exist: `{path}`"));
    }

    let parent = src
        .parent()
        .ok_or_else(|| anyhow!("Cannot determine parent directory of `{path}`"))?;
    let dst = parent.join(trimmed_name);
    if dst.exists() && dst != src {
        return Err(anyhow!("Target already exists: `{}`", dst.display()));
    }

    std::fs::rename(src, &dst).context(format!(
        "Failed to rename `{}` to `{}`",
        src.display(),
        dst.display()
    ))?;

    Ok(dst.to_string_lossy().to_string())
}

pub fn delete_file(path: &str, to_recycle_bin: bool) -> anyhow::Result<()> {
    let target = Path::new(path);
    if !target.exists() {
        return Err(anyhow!("Path does not exist: `{path}`"));
    }

    let is_dir = target.is_dir();

    if to_recycle_bin {
        #[cfg(target_os = "windows")]
        {
            let script = if is_dir {
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($env:TARGET_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')"
            } else {
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($env:TARGET_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')"
            };
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
                .env("TARGET_PATH", path)
                .creation_flags(CREATE_NO_WINDOW);
            let output = cmd
                .output()
                .context("Failed to run PowerShell to send file to Recycle Bin")?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!(
                    "Failed to send to Recycle Bin (NAS/network drives may require permanent delete): {}",
                    stderr.trim()
                ));
            }
            return Ok(());
        }
        #[cfg(not(target_os = "windows"))]
        {
            return Err(anyhow!("Recycle bin delete is only supported on Windows"));
        }
    }

    if is_dir {
        std::fs::remove_dir_all(target)
            .context(format!("Failed to permanently delete directory `{path}`"))?;
    } else {
        std::fs::remove_file(target)
            .context(format!("Failed to permanently delete file `{path}`"))?;
    }

    Ok(())
}
