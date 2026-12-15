//! Two processes of one ordinary user: what one can open of the other through `/proc`. Root opens
//! everything, and CI runs the tests as root, so there both are started as `nobody`. Used by the
//! tests of `rachi-lock-auth` too.

use std::os::unix::process::CommandExt;
use std::process::Command;

/// `nobody`, when the test runs as root.
pub fn other_than_root() -> Option<u32> {
    rustix::process::geteuid().is_root().then_some(65534)
}

/// The command, run by an ordinary user.
pub fn ordinary(mut command: Command) -> Command {
    if let Some(user) = other_than_root() {
        command.uid(user).gid(user);
    }
    command
}

/// Which of `files` of the process another process of the same user can open for reading or for
/// writing. A file that cannot be opened for any reason but a refusal is a panic: the process is
/// gone, and nothing is learned from it.
pub fn open_to_another_process(process: u32, files: &[&str]) -> Vec<String> {
    const SCRIPT: &str = r#"for file; do
        for way in r w; do
            if [ "$way" = r ]; then said=$( (exec 3<"$file") 2>&1 ); else said=$( (exec 3>"$file") 2>&1 ); fi
            case "$?:$said" in
                0:*) echo "open $file" ;;
                *"Permission denied"*) ;;
                *) echo "odd $file $said" ;;
            esac
        done
    done"#;
    let mut reader = Command::new("sh");
    reader
        .env("LC_ALL", "C")
        .args(["-c", SCRIPT, "sh"])
        .args(files.iter().map(|file| format!("/proc/{process}/{file}")));
    let output = ordinary(reader).output().expect("the reader runs");
    let text = String::from_utf8(output.stdout).expect("the reader writes text");
    assert!(!text.contains("odd "), "not a refusal:\n{text}");
    text.lines().map(str::to_owned).collect()
}
