pub fn detect_sensitive(content: &str) -> bool {
    if content.contains("-----BEGIN PRIVATE KEY-----")
        || content.contains("-----BEGIN RSA PRIVATE KEY-----")
        || content.contains("-----BEGIN OPENSSH PRIVATE KEY-----")
        || content.contains("-----BEGIN PGP PRIVATE KEY BLOCK-----")
    {
        return true;
    }

    let lower = content.to_lowercase();

    let secret_patterns = [
        "sk-",
        "sk_live_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "akia",
        "aiza",
        "ya29.",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "hooks.slack.com/services/t",
        "apikey:",
        "api_key=",
        "secret=",
        "password=",
        "passwd=",
        "token=",
        "access_token=",
        "auth_token=",
        "private_key=",
    ];

    for pattern in &secret_patterns {
        if let Some(pos) = lower.find(pattern) {
            let after = &lower[pos + pattern.len()..];
            let after_trimmed = after.trim_start_matches(['"', '\'', ' ', ':']);
            if after_trimmed.len() > 4 && after_trimmed.chars().next().is_some_and(|c| c.is_alphanumeric()) {
                return true;
            }
        }
    }

    if content.starts_with("eyJ") && content.len() > 20 {
        return true;
    }

    let digits: String = content.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 13 && digits.len() <= 19
        && luhn_check(&digits)
    {
        return true;
    }

    // Phone numbers
    if is_phone_number(content.trim()) {
        return true;
    }

    // Email addresses
    if is_email(content.trim()) {
        return true;
    }

    false
}

fn is_email(s: &str) -> bool {
    if s.len() > 320 || !s.contains('@') {
        return false;
    }
    let parts: Vec<&str> = s.rsplitn(2, '@').collect();
    if parts.len() != 2 { return false; }
    let local = parts[1];
    let domain = parts[0];
    if local.is_empty() || domain.is_empty() { return false; }
    if !domain.contains('.') { return false; }
    let tld = domain.rsplit('.').next().unwrap_or("");
    if tld.len() < 2 { return false; }
    let local_valid = local.chars().all(|c| c.is_alphanumeric() || "._%+-".contains(c));
    let domain_valid = domain.chars().all(|c| c.is_alphanumeric() || ".-".contains(c));
    local_valid && domain_valid
}

fn is_phone_number(s: &str) -> bool {
    // Chinese mobile: 1[3-9]xxxxxxxxx
    if s.starts_with('1') && s.len() == 11 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        let second = s.chars().nth(1).unwrap_or('0');
        if ('3'..='9').contains(&second) {
            return true;
        }
    }
    // International: +digits (8-16 digits)
    if s.starts_with('+') && s.len() >= 8 && s.len() <= 16 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    // Landline with area code: 0xxx-xxxxxxx or 0xxxxxxxxxx
    if s.starts_with('0') {
        let digits_only: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits_only.len() >= 10 && digits_only.len() <= 12 {
            return true;
        }
    }
    false
}

fn luhn_check(number: &str) -> bool {
    let digits: Vec<u32> = number.chars().filter_map(|c| c.to_digit(10)).collect();
    if digits.len() < 13 || digits.len() > 19 {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for &d in digits.iter().rev() {
        let mut n = d;
        if double {
            n *= 2;
            if n > 9 { n -= 9; }
        }
        sum += n;
        double = !double;
    }
    sum.is_multiple_of(10)
}
