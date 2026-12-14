use super::Status;
use std::{fs, path::PathBuf, process::Command};

const LABEL: &str = "ru.spolzermod.yamusic-rs.music-redirect";

fn path() -> Option<PathBuf> {
    Some(
        std::env::home_dir()?
            .join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist")),
    )
}

pub(super) fn installed() -> bool {
    path().is_some_and(|p| p.is_file())
}

fn domain() -> String {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    format!("gui/{}", unsafe { getuid() })
}

fn launchctl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("/bin/launchctl")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "launchctl {}: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

pub(super) fn loaded() -> bool {
    launchctl(&["print", &format!("{}/{LABEL}", domain())]).is_ok()
}

pub(super) fn status() -> Status {
    if requires_approval() {
        return Status::RequiresApproval;
    }
    let job = launchctl(&["print", &format!("{}/{LABEL}", domain())]);
    if job.is_ok_and(|text| text.lines().any(|line| line.trim().starts_with("pid = "))) {
        Status::Enabled
    } else {
        Status::Disabled
    }
}

fn requires_approval() -> bool {
    let Some(class) = super::AnyClass::get(c"SMAppService") else {
        return false;
    };
    let Some(path) = path() else { return false };
    let url = super::NSURL::fileURLWithPath(&super::NSString::from_str(&path.to_string_lossy()));
    let status: isize = unsafe { objc2::msg_send![class, statusForLegacyURL: &*url] };
    status == 2
}

pub(super) fn reconcile() -> Result<(), String> {
    if requires_approval() {
        return Ok(());
    }
    let path = path().ok_or("Нет домашней папки")?;
    if fs::read_to_string(&path).map_err(|e| e.to_string())? != configuration()? {
        install()?;
    } else if !loaded() {
        let plist = path.to_str().ok_or("Недопустимый путь к LaunchAgent")?;
        launchctl(&["bootstrap", &domain(), plist])?;
    }
    Ok(())
}

pub(super) fn remove() -> Result<(), String> {
    let path = path().ok_or("Нет домашней папки")?;
    if loaded() {
        launchctl(&["bootout", &format!("{}/{LABEL}", domain())])?;
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}

fn configuration() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_str().ok_or("Недопустимый путь к приложению")?;
    if exe.contains("/AppTranslocation/") || exe.starts_with("/Volumes/") {
        return Err("Сначала перенесите Я Музыку в папку Программы".into());
    }
    Ok(render(exe))
}

pub(super) fn install() -> Result<(), String> {
    let config = configuration()?;
    let path = path().ok_or("Нет домашней папки")?;
    let plist = path.to_str().ok_or("Недопустимый путь к LaunchAgent")?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let previous = if installed() {
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        remove()?;
        Some(data)
    } else {
        None
    };
    if let Err(error) = bootstrap(plist, config.as_bytes(), false) {
        if let Some(data) = previous {
            bootstrap(plist, &data, true)
                .map_err(|rollback| format!("{error} (rollback: {rollback})"))?;
        }
        return Err(error);
    }
    Ok(())
}

fn bootstrap(plist: &str, data: &[u8], restoring: bool) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::File::create_new(plist).map_err(|e| e.to_string())?;
    if let Err(error) = file.write_all(data) {
        let _ = fs::remove_file(plist);
        return Err(error.to_string());
    }
    drop(file);
    let result = launchctl(&["bootstrap", &domain(), plist]).map(|_| ());
    if result.is_err() && !restoring {
        let _ = fs::remove_file(plist);
    }
    result
}

fn render(exe: &str) -> String {
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{LABEL}</string>
<key>ProgramArguments</key><array><string>{exe}</string><string>--apple-music-agent</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>"#
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_app_path_in_launch_arguments() {
        let xml = super::render("/Users/A & B/<Music>/yamusic-rs");
        assert!(xml.contains("<string>/Users/A &amp; B/&lt;Music&gt;/yamusic-rs</string>"));
        assert!(xml.contains("<string>--apple-music-agent</string>"));
    }
}
