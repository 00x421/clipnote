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

#[cfg(test)]
mod tests {
    use super::*;

    // ── detect_sensitive ──

    #[test]
    fn private_key_detected() {
        assert!(detect_sensitive("-----BEGIN PRIVATE KEY-----\nMIIEvgIBADANBgk"));
        assert!(detect_sensitive("-----BEGIN RSA PRIVATE KEY-----\nabc123"));
        assert!(detect_sensitive("-----BEGIN OPENSSH PRIVATE KEY-----\ndata"));
        assert!(detect_sensitive("-----BEGIN PGP PRIVATE KEY BLOCK-----\ndata"));
    }

    #[test]
    fn secret_patterns_detected() {
        assert!(detect_sensitive("sk-1234567890abcdef"));
        assert!(detect_sensitive("ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ"));
        assert!(detect_sensitive("api_key=sk_test_1234567890abcdef"));
        assert!(detect_sensitive("token=eyJhbGciOiJIUzI1NiJ9.payload"));
    }

    #[test]
    fn short_values_not_detected() {
        assert!(!detect_sensitive("sk-123"));
        assert!(!detect_sensitive("ghp_AB"));
    }

    #[test]
    fn jwt_detected() {
        assert!(detect_sensitive("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.payload.sig"));
    }

    #[test]
    fn plain_text_not_sensitive() {
        assert!(!detect_sensitive("Hello World"));
        assert!(!detect_sensitive("This is a normal sentence."));
        assert!(!detect_sensitive("The quick brown fox jumps over the lazy dog"));
    }

    // ── is_email ──

    #[test]
    fn valid_emails() {
        assert!(is_email("user@example.com"));
        assert!(is_email("test.name+tag@domain.co.uk"));
        assert!(is_email("a@b.cn"));
    }

    #[test]
    fn invalid_emails() {
        assert!(!is_email("plaintext"));
        assert!(!is_email("@domain.com"));
        assert!(!is_email("user@"));
        assert!(!is_email("user@domain.c"));
    }

    // ── is_phone_number ──

    #[test]
    fn chinese_mobile() {
        assert!(is_phone_number("13812345678"));
        assert!(is_phone_number("15999999999"));
        assert!(is_phone_number("18600001111"));
    }

    #[test]
    fn international_phone() {
        assert!(is_phone_number("+8613812345678"));
        assert!(is_phone_number("+1234567890"));
    }

    #[test]
    fn invalid_phone() {
        assert!(!is_phone_number("12345"));
        assert!(!is_phone_number("abcdefghijk"));
    }

    // ── luhn_check ──

    #[test]
    fn valid_luhn() {
        // Known valid test card numbers
        assert!(luhn_check("4111111111111111"));
        assert!(luhn_check("4242424242424242"));
    }

    #[test]
    fn invalid_luhn() {
        assert!(!luhn_check("4111111111111112"));
    }

    #[test]
    fn luhn_length_check() {
        assert!(!luhn_check("12345678"));     // too short
        assert!(!luhn_check("12345678901234567890")); // too long
    }
}
