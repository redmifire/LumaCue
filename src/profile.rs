use crate::*;
use std::path::Path;
pub fn defaults() -> Value {
    serde_json::from_str(include_str!("defaults.json")).unwrap()
}
pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub fn token() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}
pub fn data() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name("LumaCue.data")
}
pub fn load() -> Result<Value> {
    let dir = data();
    fs::create_dir_all(&dir)?;
    use windows::{Win32::Storage::FileSystem::*, core::HSTRING};
    unsafe {
        let _ = SetFileAttributesW(&HSTRING::from(dir.as_os_str()), FILE_ATTRIBUTE_HIDDEN);
    }
    let file = dir.join("settings.ini");
    let old = dir.with_file_name("settings.ini");
    if !file.exists() && old.is_file() {
        let ini = fs::read_to_string(&old)?;
        if ini.contains("[WIDGET]") || ini.contains("[SERVER]") {
            let fonts = old.with_file_name("fonts");
            if fonts.is_dir() && !dir.join("fonts").exists() {
                fs::rename(fonts, dir.join("fonts"))?;
            }
            fs::rename(old, &file)?;
        }
    }
    let mut cfg = defaults();
    let mut section = "";
    let mut scale = 1.;
    let mut title = false;
    if file.exists() {
        let contents = fs::read_to_string(&file)?;
        for line in contents
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
        {
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name;
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let s = value.trim();
            if key == "text_scale" {
                scale = s.parse::<f64>().unwrap_or(1.);
            }
            if key == "title_scale" {
                title = true;
            }
            let Some(target) = cfg.get_mut(section).and_then(|o| o.get_mut(key)) else {
                continue;
            };
            *target = match target {
                Value::Bool(_) => json!(matches!(
                    s.to_ascii_lowercase().as_str(),
                    "true" | "yes" | "on" | "1"
                )),
                Value::Array(_) => {
                    json!(serde_json::from_str::<Vec<String>>(s).unwrap_or_default())
                }
                Value::Number(n) if n.is_i64() => match s.parse::<i64>() {
                    Ok(x) => json!(x),
                    _ => continue,
                },
                Value::Number(_) => match s.parse::<f64>() {
                    Ok(x) if x.is_finite() => json!(x),
                    _ => continue,
                },
                _ => json!(s),
            };
        }
        let w = &mut cfg["WIDGET"];
        if !title {
            w["title_scale"] = w["font_scale"].clone();
            if w["lyrics_scale"].as_f64() == Some(1.) {
                w["lyrics_scale"] = w["font_scale"].clone();
            }
        }
        for key in ["title_scale", "font_scale", "lyrics_scale"] {
            w[key] = json!((scale * w[key].as_f64().unwrap_or(1.)).clamp(0.5, 3.));
        }
    }
    cfg["WIDGET"]["lyrics_lines"] = json!(
        cfg["WIDGET"]["lyrics_lines"]
            .as_i64()
            .unwrap_or(5)
            .clamp(3, 7)
    );
    migrate_players(&mut cfg["REQUESTS"]);
    if text(&cfg["REQUESTS"]["token"]).is_empty() {
        cfg["REQUESTS"]["token"] = json!(token());
        save(&cfg)?;
    }
    Ok(cfg)
}
pub fn migrate_players(bot: &mut Value) {
    let legacy = text(&bot["player"]).to_owned();
    if bot["players"].as_array().is_none_or(Vec::is_empty) && !legacy.is_empty() {
        bot["players"] = json!([legacy]);
    }
}
pub fn allowed_players(bot: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    let legacy = bot["players"].as_array().is_none_or(Vec::is_empty);
    for id in bot["players"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .chain(legacy.then(|| text(&bot["player"])))
    {
        if !id.is_empty() && id != text(&bot["request_player"]) && !ids.iter().any(|s| s == id) {
            ids.push(id.to_owned());
        }
    }
    ids
}
pub fn port(cfg: &Value) -> u16 {
    cfg["SERVER"]["port"].as_f64().unwrap_or_default() as u16
}
pub fn save(cfg: &Value) -> Result<()> {
    let mut ini = String::new();
    for (name, fields) in defaults().as_object().unwrap() {
        ini.push_str(&format!("[{name}]\n"));
        for (key, default) in fields.as_object().unwrap() {
            let val = &cfg[name][key];
            ensure!(
                std::mem::discriminant(val) == std::mem::discriminant(default),
                "Проверь поле {key}"
            );
            let s = match val {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.as_f64().unwrap().to_string(),
                _ => val.to_string(),
            };
            ensure!(!s.contains(['\r', '\n', '\0']), "Проверь поле {key}");
            ini.push_str(&format!("{key} = {s}\n"));
        }
    }
    ensure!(
        cfg["SERVER"]["port"]
            .as_u64()
            .is_some_and(|p| (1..=65535).contains(&p))
            && !text(&cfg["SERVER"]["host"]).is_empty(),
        "Проверь адрес и порт"
    );
    ensure!(
        cfg["WIDGET"]["lyrics_lines"]
            .as_i64()
            .is_some_and(|n| (3..=7).contains(&n)),
        "Выбери от 3 до 7 строк"
    );
    let bot = &cfg["REQUESTS"];
    if bot["enabled"] == true {
        ensure!(!text(&bot["token"]).trim().is_empty(), "Укажи ключ бота");
        ensure!(
            bot["players"].as_array().is_some_and(|ids| ids
                .iter()
                .all(|id| !text(id).is_empty() && *id != bot["request_player"])),
            "Убери плеер заказов из списка автопаузы"
        );
    }
    let tmp = data().join("settings.tmp");
    fs::write(&tmp, ini)?;
    fs::rename(tmp, data().join("settings.ini"))?;
    Ok(())
}
pub fn font_path(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.file_name()?.to_str()? != name
        || name.contains(':')
        || !matches!(
            path.extension()?.to_str()?.to_lowercase().as_str(),
            "otf" | "ttf" | "woff" | "woff2"
        )
    {
        return None;
    }
    let path = data().join("fonts").join(name);
    (!path.is_symlink()).then_some(path)
}
pub fn import_font(path: &Path) -> Result<String> {
    ensure!(
        (1..=33554432).contains(&path.metadata()?.len()),
        "Размер шрифта до 32 МБ"
    );
    let bytes = fs::read(path)?;
    ensure!(
        bytes.len() > 44
            && matches!(
                &bytes[..4],
                b"wOFF" | b"wOF2" | b"OTTO" | b"\0\x01\0\0" | b"true"
            ),
        "Неверный формат шрифта"
    );
    fs::create_dir_all(data().join("fonts"))?;
    let name = path.file_name().unwrap().to_string_lossy();
    for i in 1..1000 {
        let file = if i == 1 {
            name.to_string()
        } else {
            format!(
                "{} ({i}).{}",
                path.file_stem().unwrap().to_string_lossy(),
                path.extension().unwrap().to_string_lossy()
            )
        };
        let dest = font_path(&file).context("Неверное имя")?;
        if !dest.exists() {
            fs::write(dest, &bytes)?;
            return Ok(file);
        }
        if fs::read(dest)? == bytes {
            return Ok(file);
        }
    }
    bail!("Слишком много копий")
}
pub fn visual(cfg: &Value) -> Value {
    let mut out = json!({});
    for (key, val) in cfg["WIDGET"].as_object().unwrap() {
        let mut words = key.split('_');
        let mut name = words.next().unwrap().to_owned();
        for word in words {
            name.push_str(&word[..1].to_uppercase());
            name.push_str(&word[1..]);
        }
        out[name] = val.clone();
    }
    out["fontUrl"] = json!(
        font_path(text(&out["font"]))
            .filter(|p| p.is_file())
            .map(|_| format!("/font?v={}", chrono::Utc::now().timestamp_millis()))
    );
    out
}
