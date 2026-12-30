use crate::supercall::{self, HelloKind};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

const MODDIR: &str = "/data/adb/modules/KPatch-Next";
const KPNDIR: &str = "/data/adb/kp-next";
const PACKAGES_LIST: &str = "/data/system/packages.list";

pub fn run_service(moddir_override: Option<&Path>) -> Result<(), String> {
    let moddir = moddir_override.unwrap_or_else(|| Path::new(MODDIR));
    let kpn = Path::new(KPNDIR);

    let Ok(kind) = supercall::hello_kind() else {
        let _ = fs::write(moddir.join("unresolved"), b"");
        return Ok(());
    };

    let _ = fs::remove_file(moddir.join("unresolved"));
    load_all_kpms(&kpn.join("kpm"), &kpn.join("kpm.log"));

    if kind == HelloKind::KPatchNext {
        apply_rehook(&kpn.join("rehook"));
    }

    wait_boot_completed();
    apply_package_exclusions(&kpn.join("package_config"));

    Ok(())
}

pub fn run_status(moddir_override: Option<&Path>) -> Result<(), String> {
    let moddir = moddir_override.unwrap_or_else(|| Path::new(MODDIR));
    if !moddir.is_dir() {
        return Ok(());
    }

    wait_boot_completed();

    let description = match supercall::hello_kind() {
        Ok(kind) => {
            let count = supercall::kpm_num()
                .ok()
                .filter(|&n| n >= 0)
                .or_else(|| {
                    supercall::kpm_list()
                        .ok()
                        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count() as i64)
                })
                .unwrap_or(0);

            match kind {
                HelloKind::KPatchNext => {
                    let rehook = match supercall::rehook_status() {
                        Ok(0) => "disabled",
                        Ok(1) => "enabled",
                        Ok(2) => "minimal",
                        _ => "unknown",
                    };
                    format!("Status: active | kpmodule: {} | rehook: {}", count, rehook)
                }
                HelloKind::KernelPatch => {
                    let ver = supercall::kp_version()
                        .map(|v| {
                            format!(
                                "{}.{}.{}",
                                (v >> 16) & 0xff,
                                (v >> 8) & 0xff,
                                v & 0xff
                            )
                        })
                        .unwrap_or_else(|_| "unknown".to_string());
                    format!("Status: active | kpver: {} | kpmodule: {}", ver, count)
                }
            }
        }
        Err(_) => "Status: inactive | info: kernel not patched yet".to_string(),
    };

    let prop = moddir.join("module.prop");
    let bak = moddir.join("module.prop.bak");
    restore_prop_if_needed(&prop, &bak);
    set_prop(&prop, "description", &description)
}

pub fn run_action() -> Result<(), String> {
    let webui_apps = [
        ("io.github.a13e300.ksuwebui", "io.github.a13e300.ksuwebui/.WebUIActivity"),
        ("com.dergoogler.mmrl.wx", "com.dergoogler.mmrl.wx/.ui.activity.webui.WebUIActivity"),
    ];

    for (pkg, activity) in webui_apps {
        let installed = Command::new("pm")
            .args(["path", pkg])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if installed {
            println!("- Launching WebUI in {}...", pkg);
            let status = Command::new("am")
                .args(["start", "-n", activity, "-e", "id", "KPatch-Next"])
                .status()
                .map_err(|e| format!("am start failed: {}", e))?;
            if status.success() {
                println!("- WebUI launched successfully.");
                return Ok(());
            }
        }
    }

    println!("! No WebUI app found");
    sleep(Duration::from_secs(2));
    let _ = Command::new("am")
        .args([
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            "https://github.com/KOWX712/KsuWebUIStandalone/releases",
        ])
        .status();
    Ok(())
}

fn append_log(log_path: &Path, line: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{}", line);
    }
}

fn load_all_kpms(kpm_dir: &Path, log_path: &Path) {
    let mut targets: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    if let Ok(entries) = fs::read_dir(kpm_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("kpm") {
                targets.push((p, None));
            } else if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let nested = p.join(format!("{}.kpm", name));
                    if nested.is_file() {
                        targets.push((nested, Some(p)));
                    }
                }
            }
        }
    }

    targets.sort_by(|a, b| a.0.cmp(&b.0));

    for (kpm_path, dir_opt) in targets {
        let Ok(meta) = fs::metadata(&kpm_path) else {
            continue;
        };
        if meta.len() == 0 {
            continue;
        }

        let stem = kpm_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();

        let disabled = match &dir_opt {
            Some(d) => {
                d.join("disable").exists() || kpm_dir.join(format!("{}.disable", stem)).exists()
            }
            None => kpm_dir.join(format!("{}.disable", stem)).exists(),
        };
        if disabled {
            continue;
        }

        let args = match &dir_opt {
            Some(d) => fs::read_to_string(d.join("args"))
                .or_else(|_| fs::read_to_string(kpm_dir.join(format!("{}.args", stem))))
                .ok(),
            None => fs::read_to_string(kpm_dir.join(format!("{}.args", stem))).ok(),
        };

        let path_str = kpm_path.to_string_lossy();
        if let Err(err) = supercall::kpm_load(&path_str, args.as_deref().map(str::trim)) {
            append_log(log_path, &format!("{}: {}", path_str, err));
        }
    }
}

fn apply_rehook(rehook_file: &Path) {
    let Ok(raw) = fs::read_to_string(rehook_file) else {
        return;
    };
    match raw.trim() {
        "enable" | "1" => {
            let _ = supercall::rehook_set(1);
        }
        "disable" | "0" => {
            let _ = supercall::rehook_set(0);
        }
        "minimal" | "2" => {
            let _ = supercall::rehook_set(2);
        }
        "" => {}
        _ => {
            let _ = fs::remove_file(rehook_file);
        }
    }
}

fn wait_boot_completed() {
    loop {
        if getprop("sys.boot_completed").as_deref() == Some("1") {
            break;
        }
        sleep(Duration::from_secs(1));
    }
}

pub fn getprop(name: &str) -> Option<String> {
    let out = Command::new("getprop").arg(name).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn apply_package_exclusions(config_path: &Path) {
    let Ok(cfg) = fs::read_to_string(config_path) else {
        return;
    };
    let Ok(pkgs) = fs::read_to_string(PACKAGES_LIST) else {
        return;
    };

    for line in cfg.lines().skip(1) {
        let mut parts = line.split(',');
        let pkg = parts.next().unwrap_or("").trim();
        let exclude = parts.next().unwrap_or("").trim();
        let _allow = parts.next();
        let cfg_uid = parts.next().unwrap_or("").trim();

        if exclude != "1" || pkg.is_empty() {
            continue;
        }

        if let Some(uid) = find_package_uid(&pkgs, pkg, cfg_uid) {
            let _ = supercall::exclude_set(uid, 1);
        }
    }
}

fn find_package_uid(packages_list: &str, pkg: &str, preferred_uid: &str) -> Option<i64> {
    let mut fallback = None;
    for line in packages_list.lines() {
        let mut cols = line.split_whitespace();
        let name = cols.next()?;
        if name != pkg {
            continue;
        }
        let uid_str = cols.next()?;
        if !preferred_uid.is_empty() && uid_str == preferred_uid {
            return uid_str.parse().ok();
        }
        if fallback.is_none() {
            fallback = uid_str.parse().ok();
        }
    }
    fallback
}

fn restore_prop_if_needed(prop: &Path, bak: &Path) {
    let valid = fs::read_to_string(prop)
        .map(|s| s.lines().any(|l| l.starts_with("id=")))
        .unwrap_or(false);
    if !valid && bak.is_file() {
        let _ = fs::copy(bak, prop);
    }
}

fn set_prop(file: &Path, key: &str, value: &str) -> Result<(), String> {
    let content = fs::read_to_string(file).unwrap_or_default();
    let prefix = format!("{}=", key);
    let mut found = false;
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| {
            if l.starts_with(&prefix) {
                found = true;
                format!("{}={}", key, value)
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(format!("{}={}", key, value));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    fs::write(file, out).map_err(|e| format!("failed to write {}: {}", file.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_uid_prefers_matching_uid() {
        let list = "com.a 10123 0 /data/user/0/com.a\ncom.b 10200 0 /data/user/0/com.b\n";
        assert_eq!(find_package_uid(list, "com.a", "10123"), Some(10123));
        assert_eq!(find_package_uid(list, "com.b", "99999"), Some(10200));
        assert_eq!(find_package_uid(list, "com.c", ""), None);
    }
}
