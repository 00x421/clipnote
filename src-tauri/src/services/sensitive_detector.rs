// SPDX-License-Identifier: GPL-3.0-or-later
//! Privacy-sensitive content detector with category-aware dispatch.
//!
//! `detect_sensitive(content, enabled, custom_patterns)` checks the content
//! against only the categories the user has enabled. Each category maps to a
//! dedicated `is_xxx` predicate; the dispatch table is the single source of
//! truth for which predicate backs which category ID.

/// All category IDs the user can toggle in privacy settings. Order matters
/// only for deterministic migration defaults; do not reorder without bumping
/// the migration version.
pub const PRIVACY_CATEGORY_IDS: &[&str] = &[
    "private_key",
    "api_key",
    "key_value",
    "credit_card",
    "email",
    "cn_phone",
    "intl_phone",
    "landline",
    "cn_id",
    "ipv4",
    "password_like",
    "custom",
];

/// Cache of compiled custom regexes, keyed by the patterns source string.
/// Regex compilation is expensive; the clipboard pipeline hits detect_sensitive
/// on every clipboard event, so we recompile only when the patterns change.
/// Regex::Clone is cheap (Arc-based), so cloning out of the cache is fine.
static COMPILED_CUSTOM_CACHE: std::sync::Mutex<Option<(String, Vec<regex::Regex>)>> =
    std::sync::Mutex::new(None);

fn compiled_custom_patterns(custom_patterns: &[String]) -> Vec<regex::Regex> {
    let key = custom_patterns.join("\x00");
    if let Some(cached) = {
        let guard = COMPILED_CUSTOM_CACHE.lock().ok();
        guard
            .and_then(|g| g.as_ref().filter(|(k, _)| *k == key).map(|(_, v)| v.clone()))
    } {
        return cached;
    }
    let compiled: Vec<regex::Regex> = custom_patterns
        .iter()
        .filter_map(|p| {
            match regex::RegexBuilder::new(p)
                .size_limit(1_000_000)
                .build()
            {
                Ok(re) => Some(re),
                Err(e) => {
                    log::warn!("Custom sensitive pattern failed to compile: {} ({})", p, e);
                    None
                }
            }
        })
        .collect();
    if let Ok(mut guard) = COMPILED_CUSTOM_CACHE.lock() {
        *guard = Some((key, compiled.clone()));
    }
    compiled
}

/// Returns true if `id` is a known category ID.
pub fn is_valid_category(id: &str) -> bool {
    PRIVACY_CATEGORY_IDS.contains(&id)
}

/// Run detectors for the categories in `enabled`. Returns true if any enabled
/// category matches. Categories not in `enabled` are skipped entirely (no CPU
/// spent). The `"custom"` category triggers regex matching against
/// `custom_patterns`.
pub fn detect_sensitive(content: &str, enabled: &[String], custom_patterns: &[String]) -> bool {
    let trimmed = content.trim();

    let has = |id: &str| enabled.iter().any(|e| e == id);

    if has("private_key") && is_private_key(content) {
        return true;
    }
    if has("api_key") && is_api_key_or_token(content) {
        return true;
    }
    if has("key_value") && is_key_value_form(content) {
        return true;
    }
    if has("credit_card") && is_credit_card(content) {
        return true;
    }
    if has("email") && is_email(trimmed) {
        return true;
    }
    if has("cn_phone") && is_cn_phone(trimmed) {
        return true;
    }
    if has("intl_phone") && is_intl_phone(trimmed) {
        return true;
    }
    if has("landline") && is_landline(trimmed) {
        return true;
    }
    if has("cn_id") && is_chinese_id(trimmed) {
        return true;
    }
    if has("ipv4") && is_ipv4(trimmed) {
        return true;
    }
    if has("password_like") && is_password_like(trimmed) {
        return true;
    }
    if has("custom") {
        let compiled = compiled_custom_patterns(custom_patterns);
        for re in &compiled {
            if re.is_match(content) {
                return true;
            }
        }
    }

    false
}

// ── Category detectors ──────────────────────────────────────

/// Sensitive patterns (API keys, key=value creds) are short by nature.
/// Content longer than this is almost certainly a log/code blob, not a
/// credential — skip the case-fold scan to avoid a full-length allocation
/// on every clipboard event.
const MAX_SCAN_LEN: usize = 64 * 1024;

fn is_private_key(content: &str) -> bool {
    content.contains("-----BEGIN PRIVATE KEY-----")
        || content.contains("-----BEGIN RSA PRIVATE KEY-----")
        || content.contains("-----BEGIN OPENSSH PRIVATE KEY-----")
        || content.contains("-----BEGIN PGP PRIVATE KEY BLOCK-----")
}

fn is_api_key_or_token(content: &str) -> bool {
    // API keys / tokens are short credentials; a multi-KB blob is never one.
    // Bail out before to_lowercase() to avoid a full-content heap allocation
    // on the hot clipboard path (logs, code, large pastes).
    if content.len() > MAX_SCAN_LEN {
        return false;
    }
    let lower = content.to_lowercase();

    const SECRET_PREFIXES: &[&str] = &[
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
    ];

    for pattern in SECRET_PREFIXES {
        if let Some(pos) = lower.find(pattern) {
            let after = &lower[pos + pattern.len()..];
            let after_trimmed = after.trim_start_matches(['"', '\'', ' ', ':']);
            if after_trimmed.len() > 4
                && after_trimmed.chars().next().is_some_and(|c| c.is_alphanumeric())
            {
                return true;
            }
        }
    }

    if content.starts_with("eyJ") && content.len() > 20 {
        return true;
    }

    false
}

fn is_key_value_form(content: &str) -> bool {
    if content.len() > MAX_SCAN_LEN {
        return false;
    }
    let lower = content.to_lowercase();

    const KV_KEYS: &[&str] = &[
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

    for pattern in KV_KEYS {
        if let Some(pos) = lower.find(pattern) {
            let after = &lower[pos + pattern.len()..];
            let after_trimmed = after.trim_start_matches(['"', '\'', ' ', ':']);
            if after_trimmed.len() > 4
                && after_trimmed
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric())
            {
                return true;
            }
        }
    }

    false
}

fn is_credit_card(content: &str) -> bool {
    let trimmed = content.trim();
    // CC numbers are typically just digits with optional spaces/dashes as
    // separators. Rejecting any other surrounding text avoids false positives
    // on prose that incidentally contains 13-19 Luhn-valid digits.
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
    {
        return false;
    }
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 13 && digits.len() <= 19 && luhn_check(&digits) {
        return true;
    }
    false
}

fn is_email(s: &str) -> bool {
    if s.len() > 320 || !s.contains('@') {
        return false;
    }
    let parts: Vec<&str> = s.rsplitn(2, '@').collect();
    if parts.len() != 2 {
        return false;
    }
    let local = parts[1];
    let domain = parts[0];
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if !domain.contains('.') {
        return false;
    }
    let tld = domain.rsplit('.').next().unwrap_or("");
    if tld.len() < 2 {
        return false;
    }
    let local_valid = local.chars().all(|c| c.is_alphanumeric() || "._%+-".contains(c));
    let domain_valid = domain.chars().all(|c| c.is_alphanumeric() || ".-".contains(c));
    local_valid && domain_valid
}

fn is_cn_phone(s: &str) -> bool {
    if s.starts_with('1') && s.len() == 11 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        let second = s.chars().nth(1).unwrap_or('0');
        if ('3'..='9').contains(&second) {
            return true;
        }
    }
    false
}

fn is_intl_phone(s: &str) -> bool {
    s.starts_with('+')
        && s.len() >= 8
        && s.len() <= 16
        && s[1..].chars().all(|c| c.is_ascii_digit())
}

fn is_landline(s: &str) -> bool {
    if !s.starts_with('0') {
        return false;
    }
    // Landlines are digits with optional separators. Rejecting other text
    // avoids false positives on prose starting with '0' that incidentally
    // contains 10-12 digits.
    if !s
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
    {
        return false;
    }
    let digits_only: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits_only.len() >= 10 && digits_only.len() <= 12 {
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
            if n > 9 {
                n -= 9;
            }
        }
        sum += n;
        double = !double;
    }
    sum.is_multiple_of(10)
}

fn is_chinese_id(s: &str) -> bool {
    if s.len() != 18 {
        return false;
    }
    let bytes = s.as_bytes();
    if !bytes[..17].iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if !bytes[17].is_ascii_digit() && bytes[17] != b'X' && bytes[17] != b'x' {
        return false;
    }
    let weights = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let check_chars = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];
    let digits: Vec<u32> = s[..17].chars().filter_map(|c| c.to_digit(10)).collect();
    let sum: u32 = digits.iter().zip(weights.iter()).map(|(d, w)| d * w).sum();
    let check = check_chars[(sum as usize) % 11];
    let last = s.chars().last().unwrap().to_ascii_uppercase();
    last == check
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.iter().all(|p| {
        if p.is_empty() || p.len() > 3 {
            return false;
        }
        let Ok(_) = p.parse::<u8>() else {
            return false;
        };
        true
    })
}

fn is_password_like(s: &str) -> bool {
    let len = s.len();
    if len < 8 || len > 32 {
        return false;
    }
    if s.contains(' ') || s.contains('\n') {
        return false;
    }
    let has_upper = s.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = s.chars().any(|c| c.is_ascii_lowercase());
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    // Only count "password-style" symbols — chars common in passwords but
    // rare in code identifiers, version strings, paths, URLs. We deliberately
    // EXCLUDE `_`, `-`, `.`, `/`, `:`, `,`, `#`, `;` because they appear in
    // tokens like "mimo-2.5pro", "node_modules/react", "v1.2.3", etc.
    const PASSWORD_SYMBOLS: &[char] = &[
        '@', '!', '$', '%', '^', '&', '*', '(', ')', '+', '=',
        '{', '}', '[', ']', '|', '\\', '"', '\'', '<', '>', '?', '~', '`',
    ];
    let has_password_symbol = s.chars().any(|c| PASSWORD_SYMBOLS.contains(&c));

    let classes = [has_upper, has_lower, has_digit, has_password_symbol]
        .iter()
        .filter(|&&x| x)
        .count();
    classes >= 3 && has_password_symbol
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<String> {
        PRIVACY_CATEGORY_IDS.iter().map(|s| s.to_string()).collect()
    }

    // ── detect_sensitive dispatch ──

    #[test]
    fn private_key_detected() {
        assert!(detect_sensitive(
            "-----BEGIN PRIVATE KEY-----\nMIIEvgIBADANBgk",
            &all(),
            &[],
        ));
        assert!(detect_sensitive(
            "-----BEGIN RSA PRIVATE KEY-----\nabc123",
            &all(),
            &[],
        ));
        assert!(detect_sensitive(
            "-----BEGIN OPENSSH PRIVATE KEY-----\ndata",
            &all(),
            &[],
        ));
        assert!(detect_sensitive(
            "-----BEGIN PGP PRIVATE KEY BLOCK-----\ndata",
            &all(),
            &[],
        ));
    }

    #[test]
    fn secret_patterns_detected() {
        assert!(detect_sensitive("sk-1234567890abcdef", &all(), &[]));
        assert!(detect_sensitive("ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ", &all(), &[]));
        assert!(detect_sensitive("api_key=sk_test_1234567890abcdef", &all(), &[]));
        assert!(detect_sensitive("token=eyJhbGciOiJIUzI1NiJ9.payload", &all(), &[]));
    }

    #[test]
    fn short_values_not_detected() {
        assert!(!detect_sensitive("sk-123", &all(), &[]));
        assert!(!detect_sensitive("ghp_AB", &all(), &[]));
    }

    #[test]
    fn jwt_detected() {
        assert!(detect_sensitive(
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.payload.sig",
            &all(),
            &[],
        ));
    }

    #[test]
    fn plain_text_not_sensitive() {
        assert!(!detect_sensitive("Hello World", &all(), &[]));
        assert!(!detect_sensitive("This is a normal sentence.", &all(), &[]));
        assert!(!detect_sensitive(
            "The quick brown fox jumps over the lazy dog",
            &all(),
            &[],
        ));
    }

    #[test]
    fn disabled_categories_skipped() {
        // Email content, but email category not enabled → not detected.
        let no_email: Vec<String> = PRIVACY_CATEGORY_IDS
            .iter()
            .filter(|s| **s != "email")
            .map(|s| s.to_string())
            .collect();
        assert!(!detect_sensitive("user@example.com", &no_email, &[]));
        // Enable email → detected.
        let email_only = vec!["email".to_string()];
        assert!(detect_sensitive("user@example.com", &email_only, &[]));
    }

    #[test]
    fn empty_enabled_matches_nothing() {
        let empty: Vec<String> = vec![];
        assert!(!detect_sensitive("user@example.com", &empty, &[]));
        assert!(!detect_sensitive("-----BEGIN PRIVATE KEY-----", &empty, &[]));
        assert!(!detect_sensitive("192.168.1.1", &empty, &[]));
    }

    #[test]
    fn credit_card_branch() {
        let cc_only = vec!["credit_card".to_string()];
        assert!(detect_sensitive("4111111111111111", &cc_only, &[]));
        assert!(!detect_sensitive("4111111111111112", &cc_only, &[]));
    }

    #[test]
    fn ipv4_branch() {
        let ip_only = vec!["ipv4".to_string()];
        assert!(detect_sensitive("192.168.1.1", &ip_only, &[]));
        assert!(!detect_sensitive("256.1.1.1", &ip_only, &[]));
    }

    #[test]
    fn cn_id_branch() {
        let cn_only = vec!["cn_id".to_string()];
        assert!(detect_sensitive("11010519491231002X", &cn_only, &[]));
        assert!(!detect_sensitive("110105194912310021", &cn_only, &[]));
    }

    #[test]
    fn phone_branches_split_correctly() {
        let cn = vec!["cn_phone".to_string()];
        let intl = vec!["intl_phone".to_string()];
        let land = vec!["landline".to_string()];

        assert!(detect_sensitive("13812345678", &cn, &[]));
        assert!(!detect_sensitive("13812345678", &intl, &[]));

        assert!(detect_sensitive("+8613812345678", &intl, &[]));
        assert!(!detect_sensitive("+8613812345678", &cn, &[]));

        assert!(detect_sensitive("010-87654321", &land, &[]));
        assert!(!detect_sensitive("010-87654321", &cn, &[]));
    }

    #[test]
    fn custom_pattern_match() {
        let enabled = vec!["custom".to_string()];
        let patterns = vec!["CUSTOM-\\d{4}".to_string()];
        assert!(detect_sensitive("CUSTOM-1234", &enabled, &patterns));
        assert!(!detect_sensitive("NORMAL TEXT", &enabled, &patterns));
    }

    #[test]
    fn custom_disabled_ignores_patterns() {
        let enabled: Vec<String> = vec![];
        let patterns = vec!["CUSTOM-\\d{4}".to_string()];
        assert!(!detect_sensitive("CUSTOM-1234", &enabled, &patterns));
    }

    #[test]
    fn custom_invalid_regex_ignored() {
        let enabled = vec!["custom".to_string()];
        let patterns = vec!["[invalid(".to_string()];
        assert!(!detect_sensitive("anything", &enabled, &patterns));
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

    // ── phone subfunctions ──

    #[test]
    fn cn_phone_branches() {
        assert!(is_cn_phone("13812345678"));
        assert!(is_cn_phone("15999999999"));
        assert!(is_cn_phone("18600001111"));
        assert!(!is_cn_phone("12345"));
        assert!(!is_cn_phone("12812345678"));
    }

    #[test]
    fn intl_phone_branches() {
        assert!(is_intl_phone("+8613812345678"));
        assert!(is_intl_phone("+1234567890"));
        assert!(!is_intl_phone("12345"));
        assert!(!is_intl_phone("abcdefghijk"));
    }

    #[test]
    fn landline_branches() {
        assert!(is_landline("010-87654321"));
        assert!(is_landline("02187654321"));
        assert!(!is_landline("12345"));
    }

    // ── luhn_check ──

    #[test]
    fn valid_luhn() {
        assert!(luhn_check("4111111111111111"));
        assert!(luhn_check("4242424242424242"));
    }

    #[test]
    fn invalid_luhn() {
        assert!(!luhn_check("4111111111111112"));
    }

    #[test]
    fn luhn_length_check() {
        assert!(!luhn_check("12345678"));
        assert!(!luhn_check("12345678901234567890"));
    }

    // ── is_chinese_id ──

    #[test]
    fn valid_chinese_id() {
        assert!(is_chinese_id("11010519491231002X"));
    }

    #[test]
    fn invalid_chinese_id() {
        assert!(!is_chinese_id("110105194912310021"));
        assert!(!is_chinese_id("12345678901234567"));
        assert!(!is_chinese_id("abcdefghijklmnopqr"));
    }

    // ── is_ipv4 ──

    #[test]
    fn valid_ipv4() {
        assert!(is_ipv4("192.168.1.1"));
        assert!(is_ipv4("0.0.0.0"));
        assert!(is_ipv4("255.255.255.255"));
        assert!(is_ipv4("10.0.0.1"));
    }

    #[test]
    fn invalid_ipv4() {
        assert!(!is_ipv4("256.1.1.1"));
        assert!(!is_ipv4("1.2.3"));
        assert!(!is_ipv4("not.an.ip.address"));
    }

    // ── is_password_like ──

    #[test]
    fn strong_passwords() {
        assert!(is_password_like("MyP@ss123"));
        assert!(is_password_like("Abc123!@"));
        assert!(is_password_like("P@ssw0rd"));
    }

    #[test]
    fn not_passwords() {
        assert!(!is_password_like("password"));
        assert!(!is_password_like("Hello World"));
        assert!(!is_password_like("abc"));
        assert!(!is_password_like("This is a normal sentence with mixed case"));
    }

    #[test]
    fn code_identifiers_not_flagged() {
        // CamelCase + digit, no punctuation — common code identifier.
        assert!(!is_password_like("HelloWorld123"));
        assert!(!is_password_like("MyClassName456"));
        // Underscore alone is not enough (snake_case identifier).
        assert!(!is_password_like("my_var_name_123"));
        // Hyphen alone is not enough (kebab-case identifier).
        assert!(!is_password_like("fs-ticket-456"));
        // Dot is NOT a password symbol — version/model strings like
        // "mimo-2.5pro" or "node-18.0.0" should not be flagged.
        assert!(!is_password_like("mimo-2.5pro"));
        assert!(!is_password_like("v1.2.3-rc"));
        // Slash is NOT a password symbol — paths and module specifiers.
        assert!(!is_password_like("node_modules/react"));
        assert!(!is_password_like("src/lib/v2/util"));
    }

    #[test]
    fn credit_card_rejects_prose_with_digits() {
        let cc_only = vec!["credit_card".to_string()];
        // Valid Luhn but wrapped in prose — should NOT match.
        assert!(!detect_sensitive(
            "Order #4111-1111-1111-1111 shipped",
            &cc_only,
            &[],
        ));
        assert!(!detect_sensitive(
            "Ref: 4992739871362541 confirmed",
            &cc_only,
            &[],
        ));
        // Pure CC with separators — should match.
        assert!(detect_sensitive("4111-1111-1111-1111", &cc_only, &[]));
        assert!(detect_sensitive("4111 1111 1111 1111", &cc_only, &[]));
    }

    #[test]
    fn landline_rejects_prose_starting_with_zero() {
        let land_only = vec!["landline".to_string()];
        // Prose starting with '0' containing 10-12 digits — should NOT match.
        assert!(!detect_sensitive(
            "0 failed retries: 02187654321 found",
            &land_only,
            &[],
        ));
        // Pure landline with separators — should match.
        assert!(detect_sensitive("010-87654321", &land_only, &[]));
    }

    #[test]
    fn custom_patterns_are_cached() {
        // Twice in a row — cache should be hit on second call (no recompile).
        let enabled = vec!["custom".to_string()];
        let patterns = vec!["CACHE-TEST-\\d+".to_string()];
        assert!(detect_sensitive("CACHE-TEST-42", &enabled, &patterns));
        assert!(detect_sensitive("CACHE-TEST-99", &enabled, &patterns));
        // Different patterns invalidate cache and recompile.
        let patterns2 = vec!["OTHER-\\d+".to_string()];
        assert!(!detect_sensitive("CACHE-TEST-42", &enabled, &patterns2));
        assert!(detect_sensitive("OTHER-1", &enabled, &patterns2));
    }
}
