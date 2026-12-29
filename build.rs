use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/icons/netspeed.ico");
    println!("cargo:rerun-if-changed=build.rs");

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
