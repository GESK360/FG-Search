/// 按 Flux Graph `DeepLinkHandler.ts` 规则对查询参数值进行可读编码。
pub fn encode_readable_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 2);
    for ch in value.chars() {
        let code = ch as u32;
        if code <= 0x1f
            || code == 0x7f
            || ch.is_whitespace()
            || matches!(ch, '%' | '&' | '=' | '+' | '#' | '?')
        {
            let mut buf = [0u8; 4];
            for b in ch.encode_utf8(&mut buf).as_bytes() {
                out.push('%');
                out.push_str(&format!("{:02X}", b));
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn build_prg_deep_link(
    path: &str,
    target_uuid: Option<&str>,
    doc_id: Option<&str>,
) -> String {
    let mut entries = Vec::with_capacity(3);
    entries.push(format!("path={}", encode_readable_query_value(path)));
    if let Some(doc) = doc_id {
        if !doc.trim().is_empty() {
            entries.push(format!("doc={}", encode_readable_query_value(doc.trim())));
        }
    }
    if let Some(target) = target_uuid {
        if !target.trim().is_empty() {
            entries.push(format!(
                "target={}",
                encode_readable_query_value(target.trim())
            ));
        }
    }
    format!("prg://open?{}", entries.join("&"))
}

pub fn open_deep_link(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
        let target: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect();
        let res = unsafe {
            ShellExecuteW(
                Some(HWND::default()),
                PCWSTR(op.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err(format!("无法唤起 Flux Graph 深链接（错误码 {:?}）", res.0));
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err("当前仅支持在 Windows 上通过 ShellExecuteW 唤起 prg://".to_string())
    }
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let normalized = path.replace('/', "\\");
        Command::new("explorer.exe")
            .arg(format!("/select,{normalized}"))
            .spawn()
            .map_err(|e| format!("无法打开资源管理器: {e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("当前平台不支持资源管理器定位".to_string())
    }
}
