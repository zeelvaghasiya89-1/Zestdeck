use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../artwork/app.ico");
    println!("cargo:rerun-if-changed=windows.rc");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let rc = include_str!("windows.rc")
        .replace("@NUMBERS@", &numbers)
        .replace("@VERSION@", version);
    fs::write(out.join("app.rc"), rc).expect("write version resource");
    fs::copy("../../artwork/app.ico", out.join("app.ico")).expect("copy app icon");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let tool = env::var_os("RC").unwrap_or_else(|| {
        if !msvc {
            return "windres".into();
        }
        let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
            .join("Windows Kits/10/bin");
        let mut tools: Vec<_> = fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|dir| dir.path().join("x64/rc.exe"))
            .filter(|file| file.is_file())
            .collect();
        tools.sort();
        tools
            .pop()
            .unwrap_or_else(|| PathBuf::from("rc.exe"))
            .into_os_string()
    });
    let (file, args): (&str, &[&str]) = if msvc {
        ("app.res", &["/nologo", "/fo", "app.res", "app.rc"])
    } else {
        ("app.o", &["-i", "app.rc", "-O", "coff", "-o", "app.o"])
    };
    let status = Command::new(tool)
        .args(args)
        .current_dir(&out)
        .status()
        .expect("Install Windows SDK rc.exe or MinGW windres, or set RC");
    assert!(status.success(), "Windows resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=ZestDeck={}",
        out.join(file).display()
    );
}
