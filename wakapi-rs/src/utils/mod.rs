/// Parse a Go-style duration string (e.g. "168h", "30m", "1h30m") into milliseconds.
/// ponytail: only simple ns/us/ms/s/m/h units; upgrade to full Go duration grammar if needed.
pub fn parse_go_duration_ms(input: &str) -> Result<i64, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("empty duration".to_string());
    }
    let mut total: f64 = 0.0;
    let mut num = String::new();
    let mut unit = String::new();
    let mut chars = s.chars().peekable();
    let mut parsed_any = false;

    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() || c == '.' {
            if !unit.is_empty() {
                total += apply_unit(&num, &unit)?;
                parsed_any = true;
                num.clear();
                unit.clear();
            }
            num.push(c);
            chars.next();
        } else {
            unit.push(c);
            chars.next();
        }
    }
    if !num.is_empty() || !unit.is_empty() {
        total += apply_unit(&num, &unit)?;
        parsed_any = true;
    }
    if !parsed_any {
        return Err(format!("invalid duration '{}'", input));
    }
    Ok(total.round() as i64)
}

fn apply_unit(num: &str, unit: &str) -> Result<f64, String> {
    let n: f64 = num
        .parse()
        .map_err(|_| format!("invalid duration number '{}'", num))?;
    let factor_ms = match unit {
        "ns" => 1e-6,
        "us" | "µs" | "μs" => 1e-3,
        "ms" => 1.0,
        "s" => 1_000.0,
        "m" => 60_000.0,
        "h" => 3_600_000.0,
        _ => return Err(format!("unknown duration unit '{}'", unit)),
    };
    Ok(n * factor_ms)
}
