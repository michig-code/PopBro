//! Still image of a tab webview. Native tab webviews always sit above the UI,
//! so while a popover (menu, shield, extensions …) is open the UI hides them.
//! Without a picture the start page would show through meanwhile; with this
//! the UI paints the last frame of the page under the popover instead.

use tauri::{AppHandle, Manager, Webview};

use crate::winctx::WinCtx;

const SNAP_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(800);

/// JPEG of the tab as a data: URL, or None (no such tab / capture failed).
#[tauri::command]
pub async fn tab_snapshot(app: AppHandle, webview: Webview, id: u32) -> Result<Option<String>, String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let Some(wv) = app.get_webview(&ctx.tab_label(id)) else { return Ok(None) };
    #[cfg(windows)]
    {
        match tokio::time::timeout(SNAP_TIMEOUT, win::capture(&wv, false)).await {
            Ok(Ok(bytes)) if !bytes.is_empty() => {
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                Ok(Some(format!("data:image/jpeg;base64,{b64}")))
            }
            Ok(Err(e)) => {
                crate::diag::log(format!("snapshot {}: {e}", ctx.tab_label(id)));
                Ok(None)
            }
            _ => Ok(None),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, SNAP_TIMEOUT);
        Ok(None)
    }
}

#[cfg(windows)]
pub mod win {
    use std::sync::{Arc, Mutex};

    use tauri::Webview;
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG};
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    fn read_all(stream: &IStream) -> windows::core::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        unsafe {
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            loop {
                let mut n = 0u32;
                stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)).ok()?;
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n as usize]);
            }
        }
        Ok(out)
    }

    pub async fn capture(wv: &Webview, png: bool) -> Result<Vec<u8>, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<Vec<u8>, String>>();
        let tx = Arc::new(Mutex::new(Some(tx)));
        wv.with_webview(move |w| {
            let tx2 = tx.clone();
            let run = || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let stream = SHCreateMemStream(None).ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))?;
                    let s2 = stream.clone();
                    let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
                        let res = hr.and_then(|_| read_all(&s2)).map_err(|e| e.to_string());
                        if let Some(tx) = tx2.lock().unwrap().take() {
                            let _ = tx.send(res);
                        }
                        Ok(())
                    }));
                    let fmt = if png { COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG } else { COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG };
                    core.CapturePreview(fmt, &stream, &handler)
                }
            };
            if let Err(e) = run() {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|_| "capture callback dropped".to_string())?
    }
}

/// PNG of the visible part of a tab (for "Screenshot der Seite").
pub async fn capture_png(app: &AppHandle, ctx: &WinCtx, id: u32) -> Result<Vec<u8>, String> {
    let wv = app.get_webview(&ctx.tab_label(id)).ok_or("Tab nicht gefunden")?;
    #[cfg(windows)]
    {
        tokio::time::timeout(std::time::Duration::from_secs(5), win::capture(&wv, true))
            .await
            .map_err(|_| "Zeitüberschreitung".to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = wv;
        Err("nur unter Windows".into())
    }
}
