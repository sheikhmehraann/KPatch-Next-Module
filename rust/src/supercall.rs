use std::ffi::{CStr, CString};
use std::io;

const SYS_TRUNCATE: libc::c_long = 45;

const SUPERCALL_HELLO_MAGIC_LEGACY: i64 = 0x11581158;
const SUPERCALL_HELLO_MAGIC_NEXT: i64 = 0x20262026;
const SUPERCALL_MAJOR: u64 = 0;
const SUPERCALL_MINOR: u64 = 13;
const SUPERCALL_PATCH: u64 = 5;
const SUPERCALL_VER_CODE: u64 = (SUPERCALL_MAJOR << 16) | (SUPERCALL_MINOR << 8) | SUPERCALL_PATCH;
const SUPERCALL_MAGIC: u64 = 0x2026;

const CMD_HELLO: u64 = 0x1000;
const CMD_KP_VER: u64 = 0x1008;
const CMD_K_VER: u64 = 0x1009;
const CMD_KPM_LOAD: u64 = 0x1020;
const CMD_KPM_UNLOAD: u64 = 0x1021;
const CMD_KPM_CONTROL: u64 = 0x1022;
const CMD_KPM_NUM: u64 = 0x1030;
const CMD_KPM_LIST: u64 = 0x1031;
const CMD_KPM_INFO: u64 = 0x1032;
const CMD_KSTORAGE_WRITE: u64 = 0x1042;
const CMD_KSTORAGE_READ: u64 = 0x1044;
const CMD_REHOOK_SYSCALL: u64 = 0x1100;
const CMD_REHOOK_STATUS: u64 = 0x1101;

const KSTORAGE_EXCLUDE_LIST_GROUP: i64 = 1;

fn compact_cmd(cmd: u64) -> libc::c_long {
    let kpver = unsafe { libc::syscall(SYS_TRUNCATE, 0i64, CMD_KP_VER as libc::c_long) };
    if kpver > 0xa04 {
        ((SUPERCALL_VER_CODE << 32) | (SUPERCALL_MAGIC << 16) | cmd) as libc::c_long
    } else {
        cmd as libc::c_long
    }
}

fn raw_call(
    cmd: u64,
    a1: libc::c_long,
    a2: libc::c_long,
    a3: libc::c_long,
    a4: libc::c_long,
) -> Result<i64, String> {
    let encoded = compact_cmd(cmd);
    let rc = unsafe { libc::syscall(SYS_TRUNCATE, 0i64, encoded, a1, a2, a3, a4) };
    if rc < 0 {
        let err = io::Error::last_os_error();
        return Err(format!("supercall 0x{:x} failed: {} ({})", cmd, rc, err));
    }
    Ok(rc as i64)
}

pub fn hello() -> Result<&'static str, String> {
    let rc = raw_call(CMD_HELLO, 0, 0, 0, 0)?;
    match rc {
        SUPERCALL_HELLO_MAGIC_NEXT => Ok("hello2026"),
        SUPERCALL_HELLO_MAGIC_LEGACY => Ok("hello1158"),
        _ => Err(format!("unexpected hello magic: 0x{:x}", rc)),
    }
}

pub fn kp_version() -> Result<u32, String> {
    let rc = raw_call(CMD_KP_VER, 0, 0, 0, 0)?;
    Ok(rc as u32)
}

pub fn kernel_version() -> Result<u32, String> {
    let rc = raw_call(CMD_K_VER, 0, 0, 0, 0)?;
    Ok(rc as u32)
}

pub fn kpm_load(path: &str, args: Option<&str>) -> Result<(), String> {
    let c_path = CString::new(path).map_err(|_| "invalid path".to_string())?;
    let c_args = match args {
        Some(a) if !a.is_empty() => Some(CString::new(a).map_err(|_| "invalid args".to_string())?),
        _ => None,
    };
    let args_ptr = c_args
        .as_ref()
        .map_or(0, |s| s.as_ptr() as libc::c_long);
    raw_call(CMD_KPM_LOAD, c_path.as_ptr() as libc::c_long, args_ptr, 0, 0)?;
    Ok(())
}

pub fn kpm_unload(name: &str) -> Result<(), String> {
    let c_name = CString::new(name).map_err(|_| "invalid module name".to_string())?;
    raw_call(CMD_KPM_UNLOAD, c_name.as_ptr() as libc::c_long, 0, 0, 0)?;
    Ok(())
}

pub fn kpm_control(name: &str, ctl_args: &str) -> Result<String, String> {
    let c_name = CString::new(name).map_err(|_| "invalid module name".to_string())?;
    let c_args = CString::new(ctl_args).map_err(|_| "invalid control args".to_string())?;
    let mut out = vec![0u8; 4096];
    let rc = raw_call(
        CMD_KPM_CONTROL,
        c_name.as_ptr() as libc::c_long,
        c_args.as_ptr() as libc::c_long,
        out.as_mut_ptr() as libc::c_long,
        out.len() as libc::c_long,
    )?;
    let _ = rc;
    Ok(read_c_buf(&out))
}

pub fn kpm_num() -> Result<i64, String> {
    raw_call(CMD_KPM_NUM, 0, 0, 0, 0)
}

pub fn kpm_list() -> Result<String, String> {
    let mut out = vec![0u8; 4096];
    raw_call(
        CMD_KPM_LIST,
        out.as_mut_ptr() as libc::c_long,
        out.len() as libc::c_long,
        0,
        0,
    )?;
    Ok(read_c_buf(&out))
}

pub fn kpm_info(name: &str) -> Result<String, String> {
    let c_name = CString::new(name).map_err(|_| "invalid module name".to_string())?;
    let mut out = vec![0u8; 4096];
    raw_call(
        CMD_KPM_INFO,
        c_name.as_ptr() as libc::c_long,
        out.as_mut_ptr() as libc::c_long,
        out.len() as libc::c_long,
        0,
    )?;
    Ok(read_c_buf(&out))
}

pub fn exclude_set(uid: i64, exclude: i32) -> Result<(), String> {
    let val: i32 = if exclude != 0 { 1 } else { 0 };
    raw_call(
        CMD_KSTORAGE_WRITE,
        KSTORAGE_EXCLUDE_LIST_GROUP as libc::c_long,
        uid as libc::c_long,
        (&val as *const i32) as libc::c_long,
        ((std::mem::size_of::<i32>() as u64) << 32) as libc::c_long,
    )?;
    Ok(())
}

pub fn exclude_get(uid: i64) -> Result<i32, String> {
    let mut val: i32 = 0;
    let encoded = compact_cmd(CMD_KSTORAGE_READ);
    let rc = unsafe {
        libc::syscall(
            SYS_TRUNCATE,
            0i64,
            encoded,
            KSTORAGE_EXCLUDE_LIST_GROUP as libc::c_long,
            uid as libc::c_long,
            (&mut val as *mut i32) as libc::c_long,
            std::mem::size_of::<i32>() as libc::c_long,
        )
    };
    if rc < 0 {
        return Ok(0);
    }
    Ok(val)
}

pub fn rehook_set(mode: i64) -> Result<i64, String> {
    raw_call(CMD_REHOOK_SYSCALL, mode, 0, 0, 0)
}

pub fn rehook_status() -> Result<i64, String> {
    raw_call(CMD_REHOOK_STATUS, 0, 0, 0, 0)
}

fn read_c_buf(buf: &[u8]) -> String {
    match buf.iter().position(|&b| b == 0) {
        Some(end) => CStr::from_bytes_with_nul(&buf[..=end])
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        None => String::from_utf8_lossy(buf).into_owned(),
    }
}
