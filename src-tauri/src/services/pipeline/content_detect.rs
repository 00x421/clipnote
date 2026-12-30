// SPDX-License-Identifier: GPL-3.0-or-later
pub fn detect_content_type(content: &str) -> String {
    let trimmed = content.trim();

    if is_color(trimmed) {
        return "color".to_string();
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return detect_url_type(trimmed);
    }

    if is_file_path(trimmed) {
        return detect_file_type(trimmed);
    }

    if is_code(content, trimmed) {
        return "code".to_string();
    }

    if is_number(trimmed) {
        return "other".to_string();
    }

    "text".to_string()
}

fn is_color(s: &str) -> bool {
    (s.starts_with('#')
        && (s.len() == 4 || s.len() == 5 || s.len() == 7 || s.len() == 9)
        && s[1..].chars().all(|c| c.is_ascii_hexdigit()))
        || s.starts_with("rgb(")
        || s.starts_with("rgba(")
        || s.starts_with("hsl(")
        || s.starts_with("hsla(")
}

fn detect_url_type(url: &str) -> String {
    let lower = url.to_lowercase();
    if lower.contains("youtube.com/watch") || lower.contains("youtu.be/")
        || lower.contains("bilibili.com/video") || lower.contains("vimeo.com/")
    {
        return "video".to_string();
    }
    if has_extension(&lower, &VIDEO_EXTS) {
        return "video".to_string();
    }
    if has_extension(&lower, &AUDIO_EXTS) {
        return "audio".to_string();
    }
    "url".to_string()
}

fn is_file_path(s: &str) -> bool {
    (s.contains(":\\") || s.starts_with("/"))
        && s.lines().next().map_or(false, |line| std::path::Path::new(line).exists())
}

fn detect_file_type(s: &str) -> String {
    let first_line = s.lines().next().unwrap_or(s);
    let lower = first_line.to_lowercase();
    if has_extension(&lower, &IMAGE_EXTS) {
        return "image".to_string();
    }
    if has_extension(&lower, &VIDEO_EXTS) {
        return "video".to_string();
    }
    if has_extension(&lower, &AUDIO_EXTS) {
        return "audio".to_string();
    }
    "file".to_string()
}

fn is_code(content: &str, trimmed: &str) -> bool {
    let mut score = 0;
    let keywords = [
        "import ", "const ", "let ", "var ", "function ", "class ",
        "pub fn ", "impl ", "#include", "package ", "interface ",
        "namespace ", "void ", "return ", "if (", "for (", "while ",
        "=>", "async ", "await ", "struct ", "enum ", "match ",
        "fn ", "-> ", "::", "use ",
    ];
    for k in &keywords {
        if content.contains(k) { score += 1; }
    }
    if content.contains(";") { score += 1; }
    if content.contains("{") && content.contains("}") { score += 1; }
    if content.contains("</") && content.contains(">") { score += 2; }
    if score >= 2 {
        return true;
    }
    trimmed.starts_with("{") && trimmed.ends_with("}")
        && content.contains(":") && content.contains("\"")
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ',')
}

fn has_extension(lower: &str, exts: &[&str]) -> bool {
    exts.iter().any(|ext| lower.ends_with(ext))
}

const VIDEO_EXTS: [&str; 6] = [".mp4", ".webm", ".mov", ".avi", ".mkv", ".flv"];
const AUDIO_EXTS: [&str; 6] = [".mp3", ".wav", ".ogg", ".flac", ".aac", ".m4a"];
const IMAGE_EXTS: [&str; 11] = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".ico", ".svg", ".tiff", ".tif", ".avif"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_hex_short() {
        assert_eq!(detect_content_type("#fff"), "color");
        assert_eq!(detect_content_type("#abcd"), "color");
        assert_eq!(detect_content_type("#ffffff"), "color");
        assert_eq!(detect_content_type("#ffffffff"), "color");
    }

    #[test]
    fn color_css_functions() {
        assert_eq!(detect_content_type("rgb(255, 0, 0)"), "color");
        assert_eq!(detect_content_type("rgba(0,0,0,0.5)"), "color");
        assert_eq!(detect_content_type("hsl(120, 100%, 50%)"), "color");
    }

    #[test]
    fn url_plain() {
        assert_eq!(detect_content_type("https://example.com"), "url");
        assert_eq!(detect_content_type("http://test.org/path?q=1"), "url");
    }

    #[test]
    fn url_video_sites() {
        assert_eq!(detect_content_type("https://www.youtube.com/watch?v=abc"), "video");
        assert_eq!(detect_content_type("https://youtu.be/abc123"), "video");
        assert_eq!(detect_content_type("https://www.bilibili.com/video/BV1234"), "video");
    }

    #[test]
    fn url_video_extensions() {
        assert_eq!(detect_content_type("https://example.com/video.mp4"), "video");
        assert_eq!(detect_content_type("https://example.com/audio.mp3"), "audio");
    }

    #[test]
    fn code_detection() {
        assert_eq!(detect_content_type("import React from 'react';\nconst x = 1;"), "code");
        assert_eq!(detect_content_type("pub fn main() {\n    println!(\"hello\");\n}"), "code");
        assert_eq!(detect_content_type("{\"key\": \"value\"}"), "code");
    }

    #[test]
    fn plain_text() {
        assert_eq!(detect_content_type("Hello World"), "text");
        assert_eq!(detect_content_type("这是一段普通文本"), "text");
    }

    #[test]
    fn number_detection() {
        assert_eq!(detect_content_type("12345"), "other");
        assert_eq!(detect_content_type("3.14"), "other");
        assert_eq!(detect_content_type("-1,000.5"), "other");
    }
}
