//! Pure hosts-file rewriting + the privileged file I/O it drives.
//!
//! Website blocking redirects each domain to `0.0.0.0` inside a clearly marked
//! managed region so the rest of the user's hosts file is never touched. The
//! string transforms are pure and unit-tested; the actual read/write requires
//! administrator rights and is performed by the privileged helper.

use std::io;
use std::path::PathBuf;

/// Marker lines delimiting the region DeepWork OS owns. Everything outside is
/// left byte-for-byte intact.
pub const BEGIN_MARKER: &str = "# >>> DeepWork OS (managed) >>>";
pub const END_MARKER: &str = "# <<< DeepWork OS (managed) <<<";

/// The Windows hosts file path.
pub fn hosts_path() -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    PathBuf::from(root).join("System32\\drivers\\etc\\hosts")
}

/// Validate + normalize a domain for safe inclusion. Returns `None` for anything
/// that isn't a plausible bare hostname (defense against injection into hosts).
pub fn sanitize_domain(input: &str) -> Option<String> {
    let d = input.trim().trim_start_matches("www.").to_ascii_lowercase();
    if d.is_empty() || d.len() > 253 || !d.contains('.') {
        return None;
    }
    let ok = d
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !ok || d.starts_with('.') || d.ends_with('.') || d.contains("..") {
        return None;
    }
    Some(d)
}

/// Render the managed region for a set of domains (both apex and `www.`).
pub fn render_region(domains: &[String]) -> String {
    let mut out = String::new();
    out.push_str(BEGIN_MARKER);
    out.push('\n');
    let mut seen = std::collections::BTreeSet::new();
    for d in domains.iter().filter_map(|d| sanitize_domain(d)) {
        if seen.insert(d.clone()) {
            out.push_str(&format!("0.0.0.0 {d}\n"));
            out.push_str(&format!("0.0.0.0 www.{d}\n"));
        }
    }
    out.push_str(END_MARKER);
    out.push('\n');
    out
}

/// Remove any existing managed region from hosts content (idempotent).
pub fn remove_region(content: &str) -> String {
    let mut result = Vec::new();
    let mut inside = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == BEGIN_MARKER {
            inside = true;
            continue;
        }
        if trimmed == END_MARKER {
            inside = false;
            continue;
        }
        if !inside {
            result.push(line);
        }
    }
    let mut joined = result.join("\n");
    // Preserve a trailing newline if the original had content.
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

/// Produce hosts content with the managed region set to `domains` (replacing any
/// prior managed region). Passing an empty list removes the region entirely.
pub fn apply_block(content: &str, domains: &[String]) -> String {
    let base = remove_region(content);
    let sanitized: Vec<String> = domains.iter().filter_map(|d| sanitize_domain(d)).collect();
    if sanitized.is_empty() {
        return base;
    }
    let mut out = base;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&render_region(&sanitized));
    out
}

/// Read the current hosts file.
pub fn read_hosts() -> io::Result<String> {
    std::fs::read_to_string(hosts_path())
}

/// Write hosts content (requires administrator privileges).
pub fn write_hosts(content: &str) -> io::Result<()> {
    std::fs::write(hosts_path(), content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_domains() {
        assert_eq!(
            sanitize_domain(" YouTube.com ").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(sanitize_domain("www.x.com").as_deref(), Some("x.com"));
        assert_eq!(sanitize_domain("nodot"), None);
        assert_eq!(sanitize_domain("bad domain.com"), None);
        assert_eq!(sanitize_domain("0.0.0.0 evil.com\nrm -rf"), None);
        assert_eq!(sanitize_domain(".leading.com"), None);
        assert_eq!(sanitize_domain("a..b.com"), None);
    }

    #[test]
    fn apply_and_remove_are_idempotent() {
        let original = "127.0.0.1 localhost\n::1 localhost\n";
        let blocked = apply_block(original, &["youtube.com".into(), "instagram.com".into()]);
        assert!(blocked.contains("0.0.0.0 youtube.com"));
        assert!(blocked.contains("0.0.0.0 www.instagram.com"));
        assert!(blocked.contains(BEGIN_MARKER));
        // Original lines preserved.
        assert!(blocked.contains("127.0.0.1 localhost"));

        // Re-applying replaces, doesn't stack.
        let reblocked = apply_block(&blocked, &["reddit.com".into()]);
        assert_eq!(reblocked.matches(BEGIN_MARKER).count(), 1);
        assert!(!reblocked.contains("youtube.com"));
        assert!(reblocked.contains("0.0.0.0 reddit.com"));

        // Removing returns to a clean file (region gone).
        let cleared = apply_block(&reblocked, &[]);
        assert!(!cleared.contains(BEGIN_MARKER));
        assert!(cleared.contains("127.0.0.1 localhost"));
        assert!(!cleared.contains("reddit.com"));
    }

    #[test]
    fn remove_region_preserves_user_content_without_region() {
        let content = "1.2.3.4 example.com\n";
        assert_eq!(remove_region(content), content);
    }

    #[test]
    fn invalid_domains_are_dropped() {
        let out = apply_block("", &["ok.com".into(), "garbage".into(), "a b.com".into()]);
        assert!(out.contains("0.0.0.0 ok.com"));
        assert!(!out.contains("garbage"));
    }
}
