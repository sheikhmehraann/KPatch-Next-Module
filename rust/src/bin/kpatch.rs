use kpatch_next::supercall;
use std::env;
use std::process;

fn print_usage() {
    eprintln!(
        "Usage: kpatch <COMMAND> [ARGS]...\n\
         Commands:\n\
         \thello\n\
         \tkpver\n\
         \tkver\n\
         \tklog <msg>\n\
         \tbootlog\n\
         \tkpm <load|unload|ctl0|num|list|info> ...\n\
         \trehook <enable|disable|minimal|0|1|2>\n\
         \trehook_status\n\
         \texclude_set <UID> <0|1>\n\
         \texclude_get <UID>\n\
         \t-v, --version"
    );
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        print_usage();
        return Err("missing command".to_string());
    };

    match cmd {
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        "-v" | "--version" => {
            println!("kpatch-next {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "hello" => {
            let msg = supercall::hello()?;
            println!("{}", msg);
            Ok(())
        }
        "kpver" => {
            let v = supercall::kp_version()?;
            println!("0x{:x}", v);
            Ok(())
        }
        "kver" => {
            let v = supercall::kernel_version()?;
            println!("0x{:x}", v);
            Ok(())
        }
        "klog" => {
            let msg = args.get(2).ok_or("Usage: kpatch klog <msg>")?;
            supercall::klog(msg)
        }
        "bootlog" => supercall::bootlog(),
        "kpm" => handle_kpm(&args[2..]),
        "rehook" => {
            let mode_str = args
                .get(2)
                .ok_or("Usage: kpatch rehook <enable|disable|minimal|0|1|2>")?;
            let mode = match mode_str.as_str() {
                "disable" | "0" => 0,
                "enable" | "1" => 1,
                "minimal" | "2" => 2,
                _ => return Err(format!("invalid rehook mode: {}", mode_str)),
            };
            supercall::rehook_set(mode)?;
            println!("Rehook syscall: {}", mode_str);
            Ok(())
        }
        "rehook_status" => {
            let mode = supercall::rehook_status()?;
            let label = match mode {
                0 => "disabled",
                1 => "enabled",
                2 => "minimal",
                _ => "unknown",
            };
            println!("Rehook syscall: {}", label);
            Ok(())
        }
        "exclude_set" => {
            let uid: i64 = args
                .get(2)
                .ok_or("Usage: kpatch exclude_set <UID> <0|1>")?
                .parse()
                .map_err(|_| "invalid UID".to_string())?;
            let flag: i32 = args
                .get(3)
                .ok_or("Usage: kpatch exclude_set <UID> <0|1>")?
                .parse()
                .map_err(|_| "exclude must be 0 or 1".to_string())?;
            if flag != 0 && flag != 1 {
                return Err("exclude must be 0 or 1".to_string());
            }
            supercall::exclude_set(uid, flag)?;
            println!("UID {} exclude={}", uid, flag);
            Ok(())
        }
        "exclude_get" => {
            let uid: i64 = args
                .get(2)
                .ok_or("Usage: kpatch exclude_get <UID>")?
                .parse()
                .map_err(|_| "invalid UID".to_string())?;
            let val = supercall::exclude_get(uid)?;
            let state = if val != 0 { "in" } else { "not in" };
            println!("UID {} {} exclude list", uid, state);
            Ok(())
        }
        other => Err(format!("unknown command: {}", other)),
    }
}

fn handle_kpm(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(String::as_str).ok_or("missing kpm subcommand")?;
    match sub {
        "load" => {
            let path = args.get(1).ok_or("Usage: kpatch kpm load <path> [args]")?;
            let kpm_args = if args.len() > 2 {
                Some(args[2..].join(" "))
            } else {
                None
            };
            supercall::kpm_load(path, kpm_args.as_deref())
        }
        "unload" => {
            let name = args.get(1).ok_or("Usage: kpatch kpm unload <name>")?;
            supercall::kpm_unload(name)
        }
        "ctl0" => {
            let name = args.get(1).ok_or("Usage: kpatch kpm ctl0 <name> <args>")?;
            if args.len() < 3 {
                return Err("Usage: kpatch kpm ctl0 <name> <args>".to_string());
            }
            let ctl_args = args[2..].join(" ");
            let out = supercall::kpm_control(name, &ctl_args)?;
            if !out.is_empty() {
                print!("{}", out);
                if !out.ends_with('\n') {
                    println!();
                }
            }
            Ok(())
        }
        "num" => {
            let n = supercall::kpm_num()?;
            println!("{}", n);
            Ok(())
        }
        "list" => {
            let out = supercall::kpm_list()?;
            if !out.is_empty() {
                print!("{}", out);
                if !out.ends_with('\n') {
                    println!();
                }
            }
            Ok(())
        }
        "info" => {
            let name = args.get(1).ok_or("Usage: kpatch kpm info <name>")?;
            let out = supercall::kpm_info(name)?;
            if !out.is_empty() {
                print!("{}", out);
                if !out.ends_with('\n') {
                    println!();
                }
            }
            Ok(())
        }
        other => Err(format!("unknown kpm subcommand: {}", other)),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{}", e);
        process::exit(1);
    }
}
