//! Reading and writing `~/.config/knobu/config.toml`.
//!
//! Each top-level table maps to one module (e.g. `[touchpad]`). Missing keys fall
//! back to the module's defaults, so the file only needs user-changed values.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value as JsonValue;
use toml::{Table, Value as TomlValue};

pub type ConfigData = Table;

pub fn config_path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    base.join(crate::profile_name()).join("config.toml")
}

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn data_dir() -> PathBuf {
    let base = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share"));
    base.join(crate::profile_name())
}

pub fn load(path: Option<&Path>) -> ConfigData {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = config_path();
            &owned
        }
    };
    let Ok(text) = fs::read_to_string(p) else {
        return Table::new();
    };
    toml::from_str::<Table>(&text).unwrap_or_default()
}

pub fn save(data: &ConfigData, path: Option<&Path>) -> io::Result<()> {
    let owned;
    let p = match path {
        Some(p) => p,
        None => {
            owned = config_path();
            &owned
        }
    };
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, dumps(data))?;
    // Atomic rename so the daemon never reads a half-written file.
    fs::rename(&tmp, p)
}

pub fn dumps(data: &ConfigData) -> String {
    let body = toml::to_string_pretty(data).unwrap_or_default();
    if body.is_empty() {
        "# Knobu settings. Edit here or in the Knobu app.\n".to_string()
    } else {
        format!("# Knobu settings. Edit here or in the Knobu app.\n\n{body}")
    }
}

pub fn module_settings(data: &ConfigData, module_id: &str, defaults: &Table) -> Table {
    let mut merged = defaults.clone();
    if let Some(TomlValue::Table(tbl)) = data.get(module_id) {
        for (k, v) in tbl {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged
}

pub fn get_bool(tbl: &Table, key: &str, default: bool) -> bool {
    tbl.get(key).and_then(TomlValue::as_bool).unwrap_or(default)
}

pub fn get_str<'a>(tbl: &'a Table, key: &str, default: &'a str) -> &'a str {
    tbl.get(key).and_then(TomlValue::as_str).unwrap_or(default)
}

pub fn get_i64(tbl: &Table, key: &str, default: i64) -> i64 {
    tbl.get(key).and_then(TomlValue::as_integer).unwrap_or(default)
}

pub fn get_f64(tbl: &Table, key: &str, default: f64) -> f64 {
    tbl.get(key)
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .unwrap_or(default)
}

pub fn ensure_table<'a>(data: &'a mut ConfigData, key: &str) -> &'a mut Table {
    if !matches!(data.get(key), Some(TomlValue::Table(_))) {
        data.insert(key.to_string(), TomlValue::Table(Table::new()));
    }
    match data.get_mut(key) {
        Some(TomlValue::Table(t)) => t,
        _ => unreachable!(),
    }
}

pub fn export_json(dest_path: Option<&Path>, cfg_path: Option<&Path>) -> io::Result<PathBuf> {
    let dest = match dest_path {
        Some(p) => p.to_path_buf(),
        None => config_path().parent().unwrap_or(Path::new(".")).join("knobu-backup.json"),
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let data = load(cfg_path);
    let json = serde_json::to_string_pretty(&data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    fs::write(&dest, format!("{json}\n"))?;
    Ok(dest)
}

pub fn import_json(source_path: &Path, cfg_path: Option<&Path>) -> io::Result<ConfigData> {
    let text = fs::read_to_string(source_path)?;
    let val: JsonValue = serde_json::from_str(&text)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if !val.is_object() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid backup format: root must be a JSON object",
        ));
    }
    let toml_val = json_to_toml(val)?;
    let tbl = match toml_val {
        TomlValue::Table(t) => t,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid backup format: root must be a JSON object",
            ));
        }
    };
    save(&tbl, cfg_path)?;
    Ok(tbl)
}

fn json_to_toml(v: JsonValue) -> io::Result<TomlValue> {
    Ok(match v {
        JsonValue::Null => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "TOML does not support null values",
            ));
        }
        JsonValue::Bool(b) => TomlValue::Boolean(b),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                TomlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                TomlValue::Float(f)
            } else {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "number out of range"));
            }
        }
        JsonValue::String(s) => TomlValue::String(s),
        JsonValue::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(json_to_toml(item)?);
            }
            TomlValue::Array(out)
        }
        JsonValue::Object(map) => {
            let mut tbl = Table::new();
            for (k, val) in map {
                if val.is_null() {
                    continue;
                }
                tbl.insert(k, json_to_toml(val)?);
            }
            TomlValue::Table(tbl)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = env::temp_dir().join(format!("knobu-test-{name}-{nanos}"));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trip() {
        let d = tmp_dir("roundtrip");
        let path = d.join("knobu").join("config.toml");
        let mut data = ConfigData::new();
        let tp = ensure_table(&mut data, "touchpad");
        tp.insert("enabled".into(), TomlValue::Boolean(false));
        tp.insert("fingers".into(), TomlValue::Integer(4));
        tp.insert("percent_per_cm".into(), TomlValue::Float(12.5));
        tp.insert("device".into(), TomlValue::String("path \"quoted\"".into()));

        save(&data, Some(&path)).unwrap();
        assert_eq!(load(Some(&path)), data);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn missing_file_is_empty() {
        assert!(load(Some(Path::new("/nonexistent/knobu-missing.toml"))).is_empty());
    }

    #[test]
    fn defaults_fill_missing_keys() {
        let mut data = ConfigData::new();
        ensure_table(&mut data, "touchpad").insert("fingers".into(), TomlValue::Integer(4));
        let mut defaults = Table::new();
        defaults.insert("fingers".into(), TomlValue::Integer(3));
        defaults.insert("enabled".into(), TomlValue::Boolean(true));
        let merged = module_settings(&data, "touchpad", &defaults);
        assert_eq!(get_i64(&merged, "fingers", 0), 4);
        assert!(get_bool(&merged, "enabled", false));
    }

    #[test]
    fn json_backup_and_restore() {
        let d = tmp_dir("backup");
        let cfg = d.join("config.toml");
        let bak = d.join("backup.json");
        let mut sample = ConfigData::new();
        let tp = ensure_table(&mut sample, "touchpad");
        tp.insert("enabled".into(), TomlValue::Boolean(true));
        tp.insert("swipe3_up".into(), TomlValue::String("volume_up".into()));
        let aw = ensure_table(&mut sample, "awake");
        aw.insert("enabled".into(), TomlValue::Boolean(true));
        aw.insert("mode".into(), TomlValue::String("indefinite".into()));
        ensure_table(&mut sample, "general").insert("bypass".into(), TomlValue::Boolean(false));

        save(&sample, Some(&cfg)).unwrap();
        let out = export_json(Some(&bak), Some(&cfg)).unwrap();
        assert_eq!(out, bak);
        assert!(bak.exists());

        save(&ConfigData::new(), Some(&cfg)).unwrap();
        assert!(load(Some(&cfg)).is_empty());

        let restored = import_json(&bak, Some(&cfg)).unwrap();
        assert_eq!(restored, sample);
        assert_eq!(load(Some(&cfg)), sample);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn non_bmp_unicode_round_trip() {
        let d = tmp_dir("unicode");
        let path = d.join("config.toml");
        let mut data = ConfigData::new();
        ensure_table(&mut data, "snippets").insert(
            "items".into(),
            TomlValue::Array(vec![
                TomlValue::String(",rh -> Reached home 🏡".into()),
                TomlValue::String(",np -> No problem 👍🏻".into()),
            ]),
        );
        save(&data, Some(&path)).unwrap();
        assert_eq!(load(Some(&path)), data);
        let _ = fs::remove_dir_all(d);
    }
}
