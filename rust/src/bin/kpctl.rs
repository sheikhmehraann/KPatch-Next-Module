use kpatch_next::{module, patch};
use std::env;
use std::path::Path;
use std::process;

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        return Err("Usage: kpctl <service|status|action|boot-patch|boot-unpatch|boot-extract>".to_string());
    };

    match cmd {
        "service" => {
            let dir = args.get(2).map(Path::new);
            module::run_service(dir)
        }
        "status" => {
            let dir = args.get(2).map(Path::new);
            module::run_status(dir)
        }
        "action" => module::run_action(),
        "boot-patch" => {
            let bootimage = args
                .get(2)
                .ok_or("Usage: kpctl boot-patch <bootimage> <flash> [--both-slots] [kptools_args...]")?;
            let flash = args.get(3).map(|s| s == "true").unwrap_or(false);
            let mut both_slots = false;
            let mut extra = Vec::new();
            for arg in args.iter().skip(4) {
                if arg == "--both-slots" {
                    both_slots = true;
                } else {
                    extra.push(arg.clone());
                }
            }
            patch::boot_patch(Path::new(bootimage), flash, &extra, None, both_slots)
        }
        "boot-unpatch" => {
            let bootimage = args
                .get(2)
                .ok_or("Usage: kpctl boot-unpatch <bootimage> [kptools_args...]")?;
            let extra = if args.len() > 3 { &args[3..] } else { &[] };
            patch::boot_unpatch(Path::new(bootimage), extra)
        }
        "boot-extract" => {
            let next_slot = args.get(2).map(|s| s == "true").unwrap_or(false);
            patch::boot_extract(next_slot)
        }
        other => Err(format!("unknown kpctl command: {}", other)),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("! {}", e);
        process::exit(1);
    }
}
