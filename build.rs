use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Howard Hinnant's civil-from-days algorithm: converts days since 1970-01-01 (UTC) to (Y, M, D).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

fn emit_build_metadata() {
    println!("cargo:rerun-if-changed=LICENSE");
    println!("cargo:rerun-if-env-changed=BUILD_NUMBER");

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    println!("cargo:rustc-env=APP_BUILD_DATE={year:04}-{month:02}-{day:02}");

    let profile = match env::var("PROFILE").as_deref() {
        Ok("release") => "Release",
        _ => "Debug",
    };
    println!("cargo:rustc-env=APP_BUILD_PROFILE={profile}");

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "unknown".to_string());
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| "unknown".to_string());
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_label = if target_env.is_empty() {
        format!("{arch} ({os})")
    } else {
        format!("{arch} ({os}-{target_env})")
    };
    println!("cargo:rustc-env=APP_TARGET_ARCH={target_label}");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let git_head = manifest_dir.join(".git").join("HEAD");
    if git_head.exists() {
        println!("cargo:rerun-if-changed=.git/HEAD");
    }
    let git_hash = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=APP_GIT_HASH={git_hash}");

    let rustc_bin = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let rustc_version = Command::new(rustc_bin)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=APP_RUSTC_VERSION={rustc_version}");

    let build_number = env::var("BUILD_NUMBER")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=APP_BUILD_NUMBER={build_number}");
}

fn main() {
    println!("cargo:rerun-if-changed=src/icons/netspeed.ico");
    println!("cargo:rerun-if-changed=build.rs");
    emit_build_metadata();

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = manifest_dir.join("src").join("icons").join("netspeed.ico");

    if !ico_path.exists() {
        println!("cargo:warning=Icon file not found at {}", ico_path.display());
        return;
    }

    // Use forward slashes in the .rc script so both windres and rc.exe parse it cleanly
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
    let rc_path = out_dir.join("netspeed.rc");
    let rc_content = format!("1 ICON \"{}\"\n", ico_escaped);
    fs::write(&rc_path, rc_content).expect("Failed to write .rc file");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let res_obj = out_dir.join("netspeed_res.o");
        let windres_candidates = ["windres", "x86_64-w64-mingw32-windres", "C:\\mingw64\\bin\\windres.exe"];

        let mut compiled = false;
        for tool in windres_candidates {
            if let Ok(status) = Command::new(tool)
                .args([
                    "-i",
                    rc_path.to_str().unwrap(),
                    "-o",
                    res_obj.to_str().unwrap(),
                    "-O",
                    "coff",
                    "--target=pe-x86-64",
                ])
                .status()
            {
                if status.success() {
                    compiled = true;
                    break;
                }
            }
        }

        if compiled {
            println!("cargo:rustc-link-arg={}", res_obj.display());
        } else {
            println!("cargo:warning=Could not compile Windows icon resource with windres");
        }
    } else if target_env == "msvc" {
        let res_file = out_dir.join("netspeed.res");
        if let Ok(status) = Command::new("rc.exe")
            .args([
                "/fo",
                res_file.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .status()
        {
            if status.success() {
                println!("cargo:rustc-link-arg={}", res_file.display());
            }
        }
    }
}
