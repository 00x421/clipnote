// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(target_os = "windows")]
pub fn extract_text(image_path: &str) -> Result<Option<String>, String> {
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::StorageFile;
    use windows::Storage::FileAccessMode;
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::core::HSTRING;

    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("系统不支持 OCR: {}", e))?;

    let path = HSTRING::from(image_path);
    let file = StorageFile::GetFileFromPathAsync(&path)
        .map_err(|e| format!("打开文件失败: {}", e))?
        .get()
        .map_err(|e| format!("打开文件失败: {}", e))?;

    let stream = file.OpenAsync(FileAccessMode::Read)
        .map_err(|e| format!("读取文件失败: {}", e))?
        .get()
        .map_err(|e| format!("读取文件失败: {}", e))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("解码图片失败: {}", e))?
        .get()
        .map_err(|e| format!("解码图片失败: {}", e))?;

    let bitmap = decoder.GetSoftwareBitmapAsync()
        .map_err(|e| format!("获取位图失败: {}", e))?
        .get()
        .map_err(|e| format!("获取位图失败: {}", e))?;

    let result = engine.RecognizeAsync(&bitmap)
        .map_err(|e| format!("OCR 识别失败: {}", e))?
        .get()
        .map_err(|e| format!("OCR 识别失败: {}", e))?;

    let text = result.Text()
        .map_err(|e| format!("获取文本失败: {}", e))?
        .to_string();

    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text.trim().to_string()))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn extract_text(_image_path: &str) -> Result<Option<String>, String> {
    Err("当前系统不支持 OCR".to_string())
}
