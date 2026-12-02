//! Small formatting helpers shared by every screen.

/// `1.4 MB`, `512 B`, `2.3 GB` — decimal, two significant decimals.
pub fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1000.0 && unit + 1 < UNITS.len() {
        size /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// `1.2 MB/s`, or an em dash when the speed is unknown.
pub fn speed(value: f64) -> String {
    if value <= 0.5 {
        "—".to_string()
    } else {
        format!("{}/s", bytes(value.round() as u64))
    }
}

/// `1m 20s`, `12s`, `1h 04m`.
pub fn eta(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "—".to_string();
    }
    let total = seconds.round() as u64;
    match total {
        0..=59 => format!("{total}s"),
        60..=3599 => format!("{}m {:02}s", total / 60, total % 60),
        _ => format!("{}h {:02}m", total / 3600, (total % 3600) / 60),
    }
}

/// Percentage with one decimal, clamped to 0–100. `None` when the total is unknown.
pub fn percent(done: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| (done as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
}

/// Cut a string at `width` characters, appending `…` when it was longer.
pub fn truncate(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= width {
        return text.to_string();
    }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Pad with spaces to exactly `width` characters (truncating when needed).
pub fn pad(text: &str, width: usize) -> String {
    let mut out = truncate(text, width);
    let len = out.chars().count();
    if len < width {
        out.push_str(&" ".repeat(width - len));
    }
    out
}

/// `1,203` — grouped thousands for counters and telemetry.
pub fn count(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if negative { format!("-{out}") } else { out }
}

/// `Ep 12` from an optional episode number.
pub fn episode_label(number: Option<i64>) -> String {
    match number {
        Some(number) => format!("Ep {number}"),
        None => "Ep ?".to_string(),
    }
}

/// A single-line preview of a console line, stripped of control characters.
pub fn console_line(line: &str) -> String {
    line.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_use_binary_prefixes() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1_400_000), "1.4 MB");
        assert_eq!(bytes(3_200_000_000), "3.2 GB");
    }

    #[test]
    fn eta_reads_naturally() {
        assert_eq!(eta(12.2), "12s");
        assert_eq!(eta(80.0), "1m 20s");
        assert_eq!(eta(3900.0), "1h 05m");
        assert_eq!(eta(0.0), "—");
    }

    #[test]
    fn truncate_keeps_width_points() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello world", 5), "hell…");
        assert_eq!(truncate("hello", 0), "");
    }

    #[test]
    fn percent_guards_zero_totals() {
        assert_eq!(percent(5, 0), None);
        assert_eq!(percent(5, 10), Some(50.0));
        assert_eq!(percent(11, 10), Some(100.0));
    }

    #[test]
    fn pad_fills_and_truncates() {
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(pad("abcdef", 4), "abc…");
    }

    #[test]
    fn counts_group_thousands() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_203), "1,203");
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!(count(-4_200), "-4,200");
    }
}
