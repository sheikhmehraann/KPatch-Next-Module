use crate::module::getprop;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn boot_patch(
    bootimage: &Path,
    flash_to_device: bool,
    kptools_args: &[String],
    kpimg_override: Option<&Path>,
    both_slots: bool,
) -> Result<(), String> {
    if !bootimage.exists() {
        return Err(format!("{} does not exist", bootimage.display()));
    }

    let kpimg = locate_kpimg(kpimg_override)?;
    let workdir = ensure_workdir()?;
    println!("- Target partition / image: {}", bootimage.display());
    println!("- Co-kernel runtime: {}", kpimg.display());

    let target_boot = workdir.join("boot.img");
    let kernel_path = workdir.join("kernel");
    let kernel_ori = workdir.join("kernel.ori");
    let new_boot = workdir.join("new-boot.img");

    if is_device_node(bootimage) {
        println!("- Dumping partition {} to {}", bootimage.display(), target_boot.display());
        copy_stream(bootimage, &target_boot)?;
    } else if bootimage != target_boot {
        fs::copy(bootimage, &target_boot)
            .map_err(|e| format!("failed to copy boot image: {}", e))?;
    }

    if !kernel_path.exists() {
        println!("- Unpacking boot image via magiskboot...");
        run_checked_in(&workdir, "magiskboot", &["unpack", "boot.img"])?;
        if !kernel_path.exists() {
            return Err("failed to unpack kernel from boot image".to_string());
        }
        println!("- Unpacked boot image successfully");
    }

    let cfg_out = Command::new("kptools")
        .current_dir(&workdir)
        .args(["-i", "kernel", "-f"])
        .output()
        .map_err(|e| format!("failed to run kptools: {}", e))?;
    if String::from_utf8_lossy(&cfg_out.stdout).contains("CONFIG_KPM=y") {
        return Err("detected built-in CONFIG_KPM=y; KPatch cannot stack on built-in KPM".to_string());
    }

    println!("- Kernel pre-checks complete");

    let info_out = Command::new("kptools")
        .current_dir(&workdir)
        .args(["-i", "kernel", "-l"])
        .output()
        .map_err(|e| format!("failed to inspect kernel: {}", e))?;
    if String::from_utf8_lossy(&info_out.stdout).contains("patched=false") {
        println!("- Backing up original boot.img");
        let _ = fs::copy(&target_boot, workdir.join("ori.img"));
    }

    fs::rename(&kernel_path, &kernel_ori)
        .map_err(|e| format!("failed to stage kernel.ori: {}", e))?;

    println!("- Injecting co-kernel into kernel image...");
    let mut cmd = Command::new("kptools");
    cmd.current_dir(&workdir)
        .args(["-p", "-i", "kernel.ori", "-k"])
        .arg(&kpimg)
        .args(["-o", "kernel"])
        .args(kptools_args);

    let status = cmd.status().map_err(|e| format!("failed to invoke kptools: {}", e))?;
    if !status.success() {
        let _ = fs::rename(&kernel_ori, &kernel_path);
        return Err(format!("kptools patch failed with status {}", status));
    }

    if !kernel_path.exists() {
        return Err("patched kernel binary not found".to_string());
    }

    println!("- Repacking boot image via magiskboot...");
    run_checked_in(&workdir, "magiskboot", &["repack", "boot.img"])?;
    if !new_boot.exists() {
        return Err("new-boot.img not produced".to_string());
    }
    println!("- Repacked boot image successfully");

    save_backup_to_downloads(&new_boot);

    if flash_to_device && is_device_node(bootimage) {
        println!("- Preparing to flash {}", bootimage.display());
        let _ = Command::new("blockdev")
            .arg("--setrw")
            .arg(bootimage)
            .status();

        flash_partition(&new_boot, bootimage)?;
        println!("- Successfully flashed to {}", bootimage.display());

        if both_slots {
            if let Some(other) = find_counterpart_slot(bootimage) {
                if other != bootimage && is_device_node(&other) {
                    println!("- Syncing patched image to counterpart slot: {}", other.display());
                    let _ = Command::new("blockdev").arg("--setrw").arg(&other).status();
                    let _ = flash_partition(&new_boot, &other);
                }
            }
        }
        let _ = Command::new("sync").status();
        println!("- Flash complete. Patched kernel is ready to boot.");
    } else {
        println!("- Successfully patched. Image saved to /sdcard/Download/boot_patched.img");
    }

    Ok(())
}

pub fn boot_unpatch(bootimage: &Path, kptools_args: &[String]) -> Result<(), String> {
    if !bootimage.exists() {
        return Err(format!("{} does not exist", bootimage.display()));
    }

    let workdir = ensure_workdir()?;
    println!("- Target image: {}", bootimage.display());

    let target_boot = workdir.join("boot.img");
    let kernel_path = workdir.join("kernel");
    let kernel_ori = workdir.join("kernel.ori");
    let new_boot = workdir.join("new-boot.img");

    if is_device_node(bootimage) {
        copy_stream(bootimage, &target_boot)?;
    } else if bootimage != target_boot {
        fs::copy(bootimage, &target_boot)
            .map_err(|e| format!("failed to copy boot image: {}", e))?;
    }

    if !kernel_path.exists() {
        println!("- Unpacking boot image via magiskboot...");
        run_checked_in(&workdir, "magiskboot", &["unpack", "boot.img"])?;
        if !kernel_path.exists() {
            return Err("failed to unpack kernel from boot image".to_string());
        }
    }

    let info_out = Command::new("kptools")
        .current_dir(&workdir)
        .args(["-i", "kernel", "-l"])
        .output()
        .map_err(|e| format!("failed to inspect kernel: {}", e))?;
    if String::from_utf8_lossy(&info_out.stdout).contains("patched=false") {
        println!("- Kernel is already unpatched");
        return Ok(());
    }

    fs::rename(&kernel_path, &kernel_ori)
        .map_err(|e| format!("failed to stage kernel.ori: {}", e))?;
    println!("- Unpatching kernel...");
    let mut cmd = Command::new("kptools");
    cmd.current_dir(&workdir)
        .args(["-u", "--image", "kernel.ori", "--out", "kernel"])
        .args(kptools_args);
    let status = cmd.status().map_err(|e| format!("kptools unpatch failed: {}", e))?;
    if !status.success() {
        let _ = fs::rename(&kernel_ori, &kernel_path);
        return Err(format!("unpatch failed with {}", status));
    }

    println!("- Repacking boot image via magiskboot...");
    run_checked_in(&workdir, "magiskboot", &["repack", "boot.img"])?;
    if !new_boot.exists() {
        return Err("new-boot.img not produced".to_string());
    }

    if is_device_node(bootimage) {
        println!("- Flashing restored boot image...");
        let _ = Command::new("blockdev")
            .arg("--setrw")
            .arg(bootimage)
            .status();
        flash_partition(&new_boot, bootimage)?;
        let _ = Command::new("sync").status();
    } else {
        save_backup_to_downloads(&new_boot);
    }

    println!("- Successfully unpatched.");
    Ok(())
}

pub fn boot_extract(next_slot: bool) -> Result<(), String> {
    let slot = if next_slot {
        match get_current_slot().as_deref() {
            Some("_a") => Some("_b".to_string()),
            Some("_b") => Some("_a".to_string()),
            _ => None,
        }
    } else {
        get_current_slot()
    };

    let name = match &slot {
        Some(s) => {
            println!("SLOT={}", s);
            format!("boot{}", s)
        }
        None => "boot".to_string(),
    };

    find_block(&name)
        .map(|p| {
            println!("BOOTIMAGE={}", p.display());
        })
        .ok_or_else(|| "can't find boot.img".to_string())
}

fn ensure_workdir() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    if cwd.join("kernel").exists() || cwd.join("boot.img").exists() {
        return Ok(cwd);
    }
    for dir in [
        "/data/adb/modules/KPatch-Next/tmp",
        "/data/local/tmp/kp-next-work",
    ] {
        let p = PathBuf::from(dir);
        if fs::create_dir_all(&p).is_ok() {
            return Ok(p);
        }
    }
    let tmp = std::env::temp_dir().join("kp-next-work");
    fs::create_dir_all(&tmp).map_err(|e| format!("failed to create workdir: {}", e))?;
    Ok(tmp)
}

fn locate_kpimg(override_path: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = override_path {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
    }
    let candidates = [
        PathBuf::from("/data/adb/modules/KPatch-Next/bin/kpimg"),
        PathBuf::from("./kpimg"),
    ];
    for c in candidates {
        if c.is_file() {
            return Ok(c);
        }
    }
    Err("kpimg not found".to_string())
}

fn is_device_node(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| {
            let ft = m.file_type();
            ft.is_block_device() || ft.is_char_device()
        })
        .unwrap_or(false)
}

fn copy_stream(src: &Path, dst: &Path) -> Result<(), String> {
    let mut r = fs::File::open(src).map_err(|e| format!("open {} failed: {}", src.display(), e))?;
    let mut w = fs::File::create(dst).map_err(|e| format!("create {} failed: {}", dst.display(), e))?;
    std::io::copy(&mut r, &mut w).map_err(|e| format!("copy failed: {}", e))?;
    w.sync_all().map_err(|e| format!("sync failed: {}", e))
}

fn flash_partition(image: &Path, block: &Path) -> Result<(), String> {
    let mut r = fs::File::open(image).map_err(|e| format!("open {} failed: {}", image.display(), e))?;
    let mut w = OpenOptions::new()
        .write(true)
        .open(block)
        .map_err(|e| format!("open {} for write failed: {}", block.display(), e))?;

    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf).map_err(|e| format!("read failed: {}", e))?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n]).map_err(|e| format!("write failed: {}", e))?;
    }
    w.sync_all().map_err(|e| format!("fsync failed: {}", e))
}

fn save_backup_to_downloads(img: &Path) {
    let dirs = [
        "/sdcard/Download",
        "/storage/emulated/0/Download",
        "/data/media/0/Download",
    ];
    for d in dirs {
        let dir = Path::new(d);
        if dir.is_dir() {
            let dst = dir.join("boot_patched.img");
            if fs::copy(img, &dst).is_ok() {
                println!("- Saved backup to {}", dst.display());
            }
            break;
        }
    }
}

fn get_current_slot() -> Option<String> {
    if let Some(s) = getprop("ro.boot.slot_suffix") {
        return Some(s);
    }
    if let Ok(cmdline) = fs::read_to_string("/proc/cmdline") {
        for tok in cmdline.split_whitespace() {
            if let Some(v) = tok.strip_prefix("androidboot.slot_suffix=") {
                return Some(v.to_string());
            }
        }
    }
    if let Ok(out) = Command::new("bootctl").arg("get-current-slot").output() {
        if out.status.success() {
            match String::from_utf8_lossy(&out.stdout).trim() {
                "0" => return Some("_a".to_string()),
                "1" => return Some("_b".to_string()),
                _ => {}
            }
        }
    }
    None
}

fn find_counterpart_slot(bootimage: &Path) -> Option<PathBuf> {
    match get_current_slot().as_deref() {
        Some("_a") => return find_block("boot_b"),
        Some("_b") => return find_block("boot_a"),
        _ => {}
    }
    let s = bootimage.to_string_lossy();
    if let Some(base) = s.strip_suffix("_a") {
        return Some(PathBuf::from(format!("{}_b", base)));
    }
    if let Some(base) = s.strip_suffix("_b") {
        return Some(PathBuf::from(format!("{}_a", base)));
    }
    None
}

fn find_block(name: &str) -> Option<PathBuf> {
    for root in [
        "/dev/block/by-name",
        "/dev/block/bootdevice/by-name",
        "/dev/block/mapper",
    ] {
        let candidate = Path::new(root).join(name);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    find_block_recursive(Path::new("/dev/block/platform"), name, 5)
}

fn find_block_recursive(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !dir.is_dir() {
        return None;
    }
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_block_recursive(&p, name, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn run_checked_in(workdir: &Path, bin: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(bin)
        .current_dir(workdir)
        .args(args)
        .status()
        .map_err(|e| format!("{} exec failed: {}", bin, e))?;
    if !status.success() {
        return Err(format!("{} exited with {}", bin, status));
    }
    Ok(())
}
