use reqwest::{Client, Proxy};
use std::time::Duration;

pub const BROWSER_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Detects active Windows system proxy (WinINET / VPN clients like v2ray, Nekoray, Clash, etc.)
/// so `reqwest` automatically routes Spotify, SoundCloud, YouTube & Lyrics through the user's VPN!
pub fn detect_windows_proxy_url() -> Option<String> {
    for var in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "https_proxy", "http_proxy", "all_proxy"] {
        if let Ok(v) = std::env::var(var) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(normalize_proxy(t));
            }
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut enabled = false;
        let mut server: Option<String> = None;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with("ProxyEnable") && (t.ends_with("0x1") || t.ends_with(" 1")) {
                enabled = true;
            } else if t.starts_with("ProxyServer") {
                if let Some(val) = t.split_whitespace().last() {
                    if !val.is_empty() && val != "REG_SZ" {
                        server = Some(val.to_string());
                    }
                }
            }
        }
        if enabled {
            if let Some(srv) = server {
                // Handle "http=127.0.0.1:1080;https=127.0.0.1:1080" format
                let picked = if srv.contains('=') {
                    srv.split(';')
                        .find_map(|p| {
                            p.strip_prefix("https=")
                                .or_else(|| p.strip_prefix("http="))
                        })
                        .or_else(|| srv.split(';').next().and_then(|p| p.split('=').nth(1)))
                        .unwrap_or(&srv)
                } else {
                    &srv
                };
                return Some(normalize_proxy(picked));
            }
        }
    }
    None
}

fn normalize_proxy(raw: &str) -> String {
    let r = raw.trim();
    if r.contains("://") {
        r.to_string()
    } else {
        format!("http://{r}")
    }
}

/// Build a `reqwest::Client` that respects Windows system proxy & env proxy automatically.
pub fn build_http_client(user_agent: &str, timeout: Duration) -> Client {
    let mut builder = Client::builder().user_agent(user_agent).timeout(timeout);
    if let Some(proxy_url) = detect_windows_proxy_url() {
        tracing::info!("Using Windows system proxy: {proxy_url}");
        if let Ok(p) = Proxy::all(&proxy_url) {
            builder = builder.proxy(p);
        }
    }
    builder.build().unwrap_or_default()
}
