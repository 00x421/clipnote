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
