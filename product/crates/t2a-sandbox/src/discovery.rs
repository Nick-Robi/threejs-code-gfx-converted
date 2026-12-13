use std::path::PathBuf;

use t2a_types::{T2aError, T2aResult};

fn env_chrome_candidate(var_name: &str) -> T2aResult<Option<PathBuf>> {
    let Ok(raw) = std::env::var(var_name) else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(trimmed);
    if path.is_file() {
        Ok(Some(path))
    } else {
        Err(T2aError::Sandbox(format!(
            "{var_name} points to a missing Chromium binary: {}",
            path.display()
        )))
    }
}

fn playwright_chromium_candidates() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("ms-playwright"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        roots.push(
            PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("ms-playwright"),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(home);
        roots.push(home_path.join(".cache").join("ms-playwright"));
        roots.push(
            home_path
                .join("Library")
                .join("Caches")
                .join("ms-playwright"),
        );
    }

    let mut versioned: Vec<(u64, PathBuf)> = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(rev_str) = name.strip_prefix("chromium-") else {
                continue;
            };
            let rev = rev_str.parse::<u64>().unwrap_or(0);
            for rel in [
                "chrome-win64/chrome.exe",
                "chrome-win/chrome.exe",
                "chrome-linux/chrome",
                "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
            ] {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    versioned.push((rev, candidate));
                }
            }
        }
    }
    versioned.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    versioned.into_iter().map(|(_, p)| p).collect()
}

fn system_browser_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        out.push(PathBuf::from(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ));
        out.push(PathBuf::from(
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            out.push(
                PathBuf::from(local)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe"),
            );
        }
        out.push(PathBuf::from(
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ));
        out.push(PathBuf::from(
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ));
    }
    #[cfg(not(windows))]
    {
        for p in [
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ] {
            out.push(PathBuf::from(p));
        }
    }
    out
}

pub fn discover_chromium_binary() -> T2aResult<PathBuf> {
    if let Some(p) = env_chrome_candidate("T2A_CHROME_PATH")? {
        return Ok(p);
    }
    if let Some(p) = env_chrome_candidate("CHROME_PATH")? {
        return Ok(p);
    }
    for cand in playwright_chromium_candidates() {
        if cand.is_file() {
            return Ok(cand);
        }
    }
    for cand in system_browser_candidates() {
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(T2aError::Sandbox(
        "no Chromium/Chrome/Edge executable found; set T2A_CHROME_PATH or CHROME_PATH".to_string(),
    ))
}
