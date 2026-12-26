use crate::*;
use sha2::{Digest, Sha256};
use std::{io::Read, process::Command};
fn version(v: &str) -> Result<[u32; 3]> {
    let nums = v
        .trim_start_matches('v')
        .split('.')
        .map(str::parse)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    nums.try_into()
        .map_err(|_| anyhow::anyhow!("Неверная версия"))
}
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut res = reqwest::blocking::Client::builder()
        .user_agent(format!("LumaCue/{VERSION}"))
        .https_only(true)
        .timeout(Duration::from_secs(60))
        .build()?
        .get(url)
        .send()?
        .error_for_status()?
        .take(limit + 1);
    let mut bytes = Vec::new();
    res.read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "Размер превышен");
    Ok(bytes)
}
pub fn latest() -> Result<Value> {
    let v: Value = serde_json::from_slice(&fetch(
        "https://api.github.com/repos/redmifire/LumaCue/releases/latest",
        2_000_000,
    )?)?;
    let tag = text(&v["tag_name"]);
    if version(tag)? <= version(VERSION)? {
        return Ok(Value::Null);
    }
    ensure!(
        tag.starts_with('v') && v["draft"] == false && v["prerelease"] == false,
        "Неверный выпуск"
    );
    let asset = v["assets"]
        .as_array()
        .context("Нет файлов")?
        .iter()
        .find(|a| a["name"] == "LumaCue.exe")
        .context("Нет EXE")?;
    let url = format!("{HOME}/releases/download/{tag}/LumaCue.exe");
    ensure!(
        asset["browser_download_url"] == url
            && matches!(asset["size"].as_u64(), Some(1..=209715200)),
        "Неверный файл"
    );
    let hash = text(&asset["digest"])
        .strip_prefix("sha256:")
        .context("Нет SHA-256")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "Неверный SHA-256"
    );
    Ok(json!({"url":url,"sha":hash,"tag":tag,"size":asset["size"],"body":v["body"]}))
}
pub fn download(v: &Value) -> Result<()> {
    let n = v["size"].as_u64().context("Проверь обновления")?;
    let bytes = fetch(text(&v["url"]), n)?;
    ensure!(
        bytes.len() as u64 == n && format!("{:x}", Sha256::digest(&bytes)) == v["sha"],
        "Ошибка SHA-256"
    );
    fs::write(data().join("download.tmp"), bytes)?;
    Ok(())
}
pub fn cleanup() {
    for file in ["download.tmp", "Upgrade.exe", "settings.tmp"] {
        let _ = fs::remove_file(data().join(file));
    }
    if let Ok(files) = fs::read_dir(data().parent().unwrap()) {
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if let Some(id) = name
                .strip_prefix(".lumacue-")
                .and_then(|s| s.strip_suffix(".tmp"))
                && id.len() == 8
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                && f.metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86400))
            {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}
pub fn install(v: &Value) -> Result<()> {
    let exe = std::env::current_exe()?;
    let helper = data().join("Upgrade.exe");
    fs::copy(&exe, &helper)?;
    Command::new(helper)
        .arg("--install")
        .arg(exe.file_name().unwrap())
        .arg(text(&v["sha"]))
        .arg(std::process::id().to_string())
        .spawn()?;
    Ok(())
}
pub fn replace() -> Result<()> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    use windows::core::HSTRING;
    let exe = std::env::current_exe()?;
    let dir = exe.parent().unwrap();
    let mut args = std::env::args_os().skip(2);
    let name = PathBuf::from(args.next().context("EXE")?);
    ensure!(
        dir.ends_with("LumaCue.data")
            && name.file_name() == Some(name.as_os_str())
            && name
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe")),
        "Путь обновления"
    );
    let sha = args.next().context("SHA")?;
    let pid = args.next().context("PID")?.to_string_lossy().parse()?;
    let target = dir.parent().unwrap().join(&name);
    let backup = dir.join(name.with_extension("exe.bak"));
    let file = dir.join("download.tmp");
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let done = WaitForSingleObject(process, 45000);
            CloseHandle(process)?;
            ensure!(done == WAIT_OBJECT_0, "Закрой LumaCue");
        }
        ensure!(
            format!("{:x}", Sha256::digest(fs::read(&file)?)) == sha.to_string_lossy(),
            "Ошибка проверки"
        );
        let target_path = HSTRING::from(target.as_os_str());
        let old = HSTRING::from(backup.as_os_str());
        ReplaceFileW(
            &target_path,
            &HSTRING::from(file.as_os_str()),
            &old,
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )?;
        let started = Command::new(&target).spawn().and_then(|mut p| {
            thread::sleep(Duration::from_secs(3));
            p.try_wait()
        });
        if !started.is_ok_and(|s| s.is_none_or(|status| status.success())) {
            ReplaceFileW(&target_path, &old, None, REPLACE_FILE_FLAGS(0), None, None)?;
            bail!("Возвращена предыдущая версия");
        }
    }
    Ok(())
}
