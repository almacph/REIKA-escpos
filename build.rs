use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/packed-refs");

    if let Ok(files) = Command::new("git").args(["ls-files", "-z"]).output() {
        if files.status.success() {
            for path in files
                .stdout
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
            {
                if let Ok(path) = std::str::from_utf8(path) {
                    println!("cargo:rerun-if-changed={path}");
                }
            }
        }
    }

    if let Ok(head) = Command::new("git")
        .args(["symbolic-ref", "--quiet", "HEAD"])
        .output()
    {
        if head.status.success() {
            if let Ok(reference) = String::from_utf8(head.stdout) {
                if let Ok(path) = Command::new("git")
                    .args(["rev-parse", "--git-path", reference.trim()])
                    .output()
                {
                    if path.status.success() {
                        if let Ok(path) = String::from_utf8(path.stdout) {
                            println!("cargo:rerun-if-changed={}", path.trim());
                        }
                    }
                }
            }
        }
    }

    let commit = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| (!output.stdout.is_empty()).to_string())
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=REIKA_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=REIKA_BUILD_DIRTY={dirty}");
}
