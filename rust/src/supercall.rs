use std::ffi::{CStr, CString};
use std::io;
use std::sync::OnceLock;

const SYS_TRUNCATE: libc::c_long = 45;

const SUPERCALL_HELLO_MAGIC_LEGACY: i64 = 0x11581158;
const SUPERCALL_HELLO_MAGIC_NEXT: i64 = 0x20262026;

const SUPERCALL_VER_CODE: u64 = {
    let maj = parse_u64(env!("CARGO_PKG_VERSION_MAJOR"));
    let min = parse_u64(env!("CARGO_PKG_VERSION_MINOR"));
    let pat = parse_u64(env!("CARGO_PKG_VERSION_PATCH"));
    (maj << 16) | (min << 8) | pat
};

const SUPERCALL_MAGIC_NEXT: u64 = 0x2026;

const CMD_HELLO: u64 = 0x1000;
const CMD_KLOG: u64 = 0x1004;
const CMD_KP_VER: u64 = 0x1008;
const CMD_K_VER: u64 = 0x1009;
const CMD_KPM_LOAD: u64 = 0x1020;
const CMD_KPM_UNLOAD: u64 = 0x1021;
const CMD_KPM_CONTROL: u64 = 0x1022;
const CMD_KPM_NUM: u64 = 0x1030;
const CMD_KPM_LIST: u64 = 0x1031;
const CMD_KPM_INFO: u64 = 0x1032;

const CMD_KSTORAGE_WRITE: u64 = 0x1041;
const CMD_KSTORAGE_READ: u64 = 0x1042;
const CMD_KSTORAGE_REMOVE: u64 = 0x1044;

const CMD_BOOTLOG: u64 = 0x10fd;
const CMD_REHOOK_SYSCALL: u64 = 0x1100;
const CMD_REHOOK_STATUS: u64 = 0x1101;

const KSTORAGE_EXCLUDE_LIST_GROUP: i64 = 1;
const KPM_LOAD_RESULT_MAGIC: u32 = 0x4b504d52;
const KPM_LOAD_ERROR_MESSAGE_LEN: usize = 160;

static KP_VER_CACHE: OnceLock<i64> = OnceLock::new();
static HELLO_KIND_CACHE: OnceLock<HelloKind> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelloKind {
    KernelPatch,
    KPatchNext,
}

#[repr(C)]
struct KpmLoadResult {
    magic: u32,
    size: u32,
    code: i32,
    message: [u8; KPM_LOAD_ERROR_MESSAGE_LEN],
}

impl Default for KpmLoadResult {
    fn default() -> Self {
        Self {
            magic: KPM_LOAD_RESULT_MAGIC,
            size: std::mem::size_of::<Self>() as u32,
            code: 0,
            message: [0u8; KPM_LOAD_ERROR_MESSAGE_LEN],
        }
    }
}

const fn parse_u64(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut val = 0u64;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b >= b'0' && b <= b'9' {
            val = val * 10 + (b - b'0') as u64;
        }
        i += 1;
    }
    val
}

pub fn encode_cmd(kpver: i64, cmd: u64) -> libc::c_long {
    if kpver > 0xa04 {
        ((SUPERCALL_VER_CODE << 32) | (SUPERCALL_MAGIC_NEXT << 16) | (cmd & 0xffff)) as libc::c_long
    } else {
        cmd as libc::c_long
    }
}

pub fn pack_kstorage_len(offset: i32, dlen: i32) -> libc::c_long {
    (((offset as i64) << 32) | ((dlen as u32) as i64)) as libc::c_long
}

fn cached_kpver() -> i64 {
    *KP_VER_CACHE.get_or_init(|| {
        let probe = encode_cmd(0xa05, CMD_KP_VER);
        let v = unsafe { libc::syscall(SYS_TRUNCATE, 0i64, probe) };
        if v > 0 {
            v as i64
        } else {
            unsafe { libc::syscall(SYS_TRUNCATE, 0i64, CMD_KP_VER as libc::c_long) as i64 }
        }
    })
}

fn raw_call(
    cmd: u64,
    a1: libc::c_long,
    a2: libc::c_long,
    a3: libc::c_long,
    a4: libc::c_long,
) -> Result<i64, String> {
    let encoded = encode_cmd(cached_kpver(), cmd);
    let rc = unsafe { libc::syscall(SYS_TRUNCATE, 0i64, encoded, a1, a2, a3, a4) };
    if rc < 0 {
        let err = io::Error::last_os_error();
        return Err(format!("supercall 0x{:x} failed: {} ({})", cmd, rc, err));
    }
    Ok(rc as i64)
}

pub fn hello_kind() -> Result<HelloKind, String> {
    if let Some(&kind) = HELLO_KIND_CACHE.get() {
        return Ok(kind);
    }
    let rc = raw_call(CMD_HELLO, 0, 0, 0, 0)?;
    let kind = match rc {
        SUPERCALL_HELLO_MAGIC_NEXT => HelloKind::KPatchNext,
        SUPERCALL_HELLO_MAGIC_LEGACY => HelloKind::KernelPatch,
        _ => return Err(format!("unexpected hello magic: 0x{:x}", rc)),
    };
    let _ = HELLO_KIND_CACHE.set(kind);
    Ok(kind)
}

pub fn hello() -> Result<&'static str, String> {
    match hello_kind()? {
        HelloKind::KPatchNext => Ok("hello2026"),
        HelloKind::KernelPatch => Ok("hello1158"),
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

pub fn klog(msg: &str) -> Result<(), String> {
    let c_msg = CString::new(msg).map_err(|_| "invalid klog message".to_string())?;
    raw_call(CMD_KLOG, c_msg.as_ptr() as libc::c_long, 0, 0, 0)?;
    Ok(())
}

pub fn bootlog() -> Result<(), String> {
    raw_call(CMD_BOOTLOG, 0, 0, 0, 0)?;
    Ok(())
}

pub fn kpm_load(path: &str, args: Option<&str>) -> Result<(), String> {
    let c_path = CString::new(path).map_err(|_| "invalid path".to_string())?;
    let c_args = match args {
        Some(a) if !a.is_empty() => Some(CString::new(a).map_err(|_| "invalid args".to_string())?),
        _ => None,
    };
    let args_ptr = c_args.as_ref().map_or(0, |s| s.as_ptr() as libc::c_long);

    let use_result = kp_version().map(|v| v >= 0x0e00).unwrap_or(false);
    if use_result {
        let mut res = KpmLoadResult::default();
        let encoded = encode_cmd(cached_kpver(), CMD_KPM_LOAD);
        let rc = unsafe {
            libc::syscall(
                SYS_TRUNCATE,
                0i64,
                encoded,
                c_path.as_ptr() as libc::c_long,
                args_ptr,
                (&mut res as *mut KpmLoadResult) as libc::c_long,
                0i64,
            )
        };
        if rc < 0 {
            let msg = read_c_buf(&res.message);
            if res.magic == KPM_LOAD_RESULT_MAGIC && !msg.is_empty() {
                return Err(format!("kpm load failed ({}): {}", res.code, msg));
            }
            let err = io::Error::last_os_error();
            return Err(format!("kpm load failed: {} ({})", rc, err));
        }
        return Ok(());
    }

    raw_call(CMD_KPM_LOAD, c_path.as_ptr() as libc::c_long, args_ptr, 0, 0)?;
    Ok(())
}

pub fn kpm_unload(name: &str) -> Result<(), String> {
    let c_name = CString::new(name).map_err(|_| "invalid module name".to_string())?;
    raw_call(CMD_KPM_UNLOAD, c_name.as_ptr() as libc::c_long, 0, 0, 0)?;
    Ok(())
}

pub fn kpm_control(name: &str, ctl_args: &str) -> Result<String, String> {
    if name.is_empty() || ctl_args.is_empty() {
        return Err("module name and control args must not be empty".to_string());
    }
    let c_name = CString::new(name).map_err(|_| "invalid module name".to_string())?;
    let c_args = CString::new(ctl_args).map_err(|_| "invalid control args".to_string())?;
    let mut out = vec![0u8; 4096];
    let encoded = encode_cmd(cached_kpver(), CMD_KPM_CONTROL);
    let rc = unsafe {
        libc::syscall(
            SYS_TRUNCATE,
            0i64,
            encoded,
            c_name.as_ptr() as libc::c_long,
            c_args.as_ptr() as libc::c_long,
            out.as_mut_ptr() as libc::c_long,
            out.len() as libc::c_long,
        )
    };
    let msg = read_c_buf(&out);
    if rc < 0 {
        let err = io::Error::last_os_error();
        if !msg.is_empty() {
            return Err(format!("kpm ctl0 failed ({}): {}", err, msg));
        }
        return Err(format!("supercall 0x{:x} failed: {} ({})", CMD_KPM_CONTROL, rc, err));
    }
    Ok(msg)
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
    if exclude != 0 {
        let val: i32 = 1;
        raw_call(
            CMD_KSTORAGE_WRITE,
            KSTORAGE_EXCLUDE_LIST_GROUP as libc::c_long,
            uid as libc::c_long,
            (&val as *const i32) as libc::c_long,
            pack_kstorage_len(0, std::mem::size_of::<i32>() as i32),
        )?;
    } else {
        raw_call(
            CMD_KSTORAGE_REMOVE,
            KSTORAGE_EXCLUDE_LIST_GROUP as libc::c_long,
            uid as libc::c_long,
            0,
            0,
        )?;
    }
    Ok(())
}

pub fn exclude_get(uid: i64) -> Result<i32, String> {
    let mut val: i32 = 0;
    let encoded = encode_cmd(cached_kpver(), CMD_KSTORAGE_READ);
    let rc = unsafe {
        libc::syscall(
            SYS_TRUNCATE,
            0i64,
            encoded,
            KSTORAGE_EXCLUDE_LIST_GROUP as libc::c_long,
            uid as libc::c_long,
            (&mut val as *mut i32) as libc::c_long,
            pack_kstorage_len(0, std::mem::size_of::<i32>() as i32),
        )
    };
    if rc < 0 {
        return Ok(0);
    }
    Ok(val)
}

pub fn rehook_set(mode: i64) -> Result<i64, String> {
    if hello_kind()? != HelloKind::KPatchNext {
        return Err("rehook is only supported on KPatch-Next".to_string());
    }
    raw_call(CMD_REHOOK_SYSCALL, mode, 0, 0, 0)
}

pub fn rehook_status() -> Result<i64, String> {
    if hello_kind()? != HelloKind::KPatchNext {
        return Err("rehook is only supported on KPatch-Next".to_string());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kstorage_len_packs_offset_high_and_len_low() {
        assert_eq!(pack_kstorage_len(0, 4) as u64, 4);
        assert_eq!(pack_kstorage_len(8, 4) as u64, (8u64 << 32) | 4u64);
    }

    #[test]
    fn encode_cmd_uses_compact_form_above_0xa04() {
        let encoded = encode_cmd(0x0e00, CMD_KSTORAGE_WRITE) as u64;
        assert_eq!(encoded & 0xffff, CMD_KSTORAGE_WRITE);
        assert_eq!((encoded >> 16) & 0xffff, SUPERCALL_MAGIC_NEXT);
        assert_eq!(encode_cmd(0x0a04, CMD_KSTORAGE_WRITE) as u64, CMD_KSTORAGE_WRITE);
    }
}
