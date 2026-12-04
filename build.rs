// Stamps the Windows VERSIONINFO resource on both exes so that Explorer > Properties >
// Details, the git tag, the release title, the README and the in-app label all read the
// same version: 2027.0.0.0.
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_windres() -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(rc) = env::var("RC") {
        candidates.push(rc);
    }
    let target = env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        candidates.push("x86_64-w64-mingw32-windres".to_string());
        candidates.push("windres".to_string());
    }
    for c in candidates {
        if Command::new(&c)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(c);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=resources");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = match env::var("OUT_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    let windres = match find_windres() {
        Some(w) => w,
        None => {
            println!("cargo:warning=no windres found: exe version metadata was skipped");
            return;
        }
    };
    let jobs = [
        ("safe", "resources/version_safe.rc", "version_safe.o"),
        ("safe-rescue", "resources/version_rescue.rc", "version_rescue.o"),
    ];
    for (bin, rc, obj) in jobs {
        let obj_path = out.join(obj);
        let ok = Command::new(&windres)
            .arg("--input")
            .arg(rc)
            .arg("--output")
            .arg(&obj_path)
            .arg("--output-format=coff")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            println!("cargo:rustc-link-arg-bin={}={}", bin, obj_path.display());
        } else {
            println!("cargo:warning=could not compile {} (version metadata skipped)", rc);
        }
    }
}
