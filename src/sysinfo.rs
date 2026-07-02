use std::fs;

pub fn collect() -> Vec<String> {
    let mut out = Vec::new();

    out.push("Device".to_string());
    out.push(format!("  Model:     {}", read_first("/proc/cpuinfo", &["Hardware", "Processor model"])));
    out.push(format!("  CPU:       {}", cpu_model()));
    out.push(format!("  Cores:     {}", count_cores()));

    out.push(String::new());
    out.push("Performance".to_string());
    let (total, avail) = mem_kb();
    let pct = if total > 0 { (total - avail) * 100 / total } else { 0 };
    out.push(format!("  RAM:       {} / {}  ({}%)", fmt_kb(total - avail), fmt_kb(total), pct));

    out.push(String::new());
    out.push("Network".to_string());
    out.push(format!("  Local IP:  {}", local_ip()));
    out.push(format!("  Public IP: {}", public_ip()));

    out.push(String::new());
    out.push("System".to_string());
    out.push(format!("  Uptime:    {}", uptime()));

    out
}

fn read_first(path: &str, names: &[&str]) -> String {
    let data = fs::read_to_string(path).unwrap_or_default();
    for line in data.lines() {
        for name in names {
            if line.contains(name) {
                if let Some(val) = line.split(':').nth(1) {
                    return val.trim().to_string();
                }
            }
        }
    }
    "Unknown".to_string()
}

fn cpu_model() -> String {
    let d = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    for line in d.lines() {
        if line.contains("model name") || line.contains("Hardware") {
            if let Some(v) = line.split(':').nth(1) {
                return v.trim().to_string();
            }
        }
    }
    if let Ok(m) = fs::read_to_string("/proc/device-tree/model") {
        let t = m.trim_matches('\0').trim();
        if !t.is_empty() { return t.to_string(); }
    }
    "Unknown".to_string()
}

fn count_cores() -> usize {
    fs::read_dir("/sys/devices/system/cpu").map(|e|
        e.filter_map(|e| e.ok())
         .filter(|e| {
             let n = e.file_name().to_string_lossy().to_string();
             n.starts_with("cpu") && n.len() > 3 && n[3..].chars().all(|c| c.is_ascii_digit())
         })
         .count()
    ).unwrap_or(0)
}

fn mem_kb() -> (u64, u64) {
    let d = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut t = 0u64; let mut a = 0u64;
    for line in d.lines() {
        if line.starts_with("MemTotal:") {
            if let Some(n) = line.split_whitespace().nth(1) { t = n.parse().unwrap_or(0); }
        }
        if line.starts_with("MemAvailable:") {
            if let Some(n) = line.split_whitespace().nth(1) { a = n.parse().unwrap_or(0); }
        }
    }
    (t, a)
}

fn fmt_kb(kb: u64) -> String {
    if kb < 1024 { format!("{} KB", kb) }
    else if kb < 1024*1024 { format!("{:.1} MB", kb as f64 / 1024.0) }
    else { format!("{:.2} GB", kb as f64 / (1024.0 * 1024.0)) }
}

fn local_ip() -> String {
    if let Ok(d) = fs::read_to_string("/proc/net/fib_trie") {
        for line in d.lines() {
            let t = line.trim();
            if t.len() > 7 && t.chars().filter(|&c| c == '.').count() == 3 {
                let ip = t.split_whitespace().next().unwrap_or("");
                if !ip.is_empty() && ip != "127.0.0.1" && !ip.starts_with("0.") {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn public_ip() -> String {
    use std::io::Read;
    use std::net::TcpStream;
    for host in &["api.ipify.org:80", "icanhazip.com:80"] {
        let addr: std::net::SocketAddr = match host.parse() {
            Ok(a) => a,
            Err(_) => continue,
        };
        if let Ok(mut s) = TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(3)) {
            let h = host.trim_end_matches(":80");
            let req = format!("GET / HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n", h);
            let _ = std::io::Write::write_all(&mut s, req.as_bytes());
            let mut resp = String::new();
            if s.read_to_string(&mut resp).is_ok() {
                for line in resp.lines() {
                    let t = line.trim();
                    if !t.is_empty() && !t.starts_with("HTTP/") && !t.starts_with("<!") {
                        return t.to_string();
                    }
                }
            }
        }
    }
    "Unavailable".to_string()
}

fn uptime() -> String {
    let d = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let secs = d.split_whitespace().next()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|s| s as u64).unwrap_or(0);
    format!("{}d {}h {}m", secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60)
}
