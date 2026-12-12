//! Voice input for the AI assistant (Windows speech recognition, WinRT).
//!
//! WebView2 has no working Web Speech API, so dictation runs natively:
//! `speech_start` spins up one worker thread that owns a continuous
//! dictation session and emits events to the UI:
//! - `speech-partial` { text }  live hypothesis while the user is talking
//! - `speech-final`   { text }  a finished phrase
//! - `speech-end`     { error } session over (error = None on a normal stop)
//! `speech_stop` ends the session; a new start replaces a running one.

use std::sync::Mutex;

static STOP: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);

#[tauri::command]
pub fn speech_supported() -> bool {
    cfg!(windows)
}

#[tauri::command]
pub fn speech_stop() {
    if let Some(tx) = STOP.lock().unwrap().take() {
        let _ = tx.send(());
    }
}

#[tauri::command]
pub fn speech_start(app: tauri::AppHandle, lang: String) -> Result<(), String> {
    speech_stop();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    *STOP.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        use tauri::Emitter;
        let err = imp::run(&app, &lang, rx).err();
        let _ = app.emit("speech-end", serde_json::json!({ "error": err }));
    });
    Ok(())
}

#[cfg(not(windows))]
mod imp {
    pub fn run(_: &tauri::AppHandle, _: &str, _: std::sync::mpsc::Receiver<()>) -> Result<(), String> {
        Err("unsupported".into())
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter};
    use windows::core::{Interface, HSTRING};
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Globalization::Language;
    use windows::Media::SpeechRecognition::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    /// Windows error when "Online speech recognition" is off in privacy settings.
    const PRIVACY_HR: i32 = 0x8004_5509_u32 as i32;

    fn code(e: windows::core::Error) -> String {
        if e.code().0 == PRIVACY_HR { "privacy".into() } else { format!("{e}") }
    }

    fn recognizer(lang: &str) -> windows::core::Result<SpeechRecognizer> {
        if !lang.is_empty() {
            if let Ok(l) = Language::CreateLanguage(&HSTRING::from(lang)) {
                if let Ok(r) = SpeechRecognizer::Create(&l) {
                    return Ok(r);
                }
            }
        }
        SpeechRecognizer::new()
    }

    pub fn run(app: &AppHandle, lang: &str, stop: Receiver<()>) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = session(app, lang, stop);
        unsafe { CoUninitialize() };
        r
    }

    fn session(app: &AppHandle, lang: &str, stop: Receiver<()>) -> Result<(), String> {
        let rec = recognizer(lang).map_err(code)?;
        let topic = SpeechRecognitionTopicConstraint::Create(SpeechRecognitionScenario::Dictation, &HSTRING::from("dictation"))
            .map_err(code)?;
        rec.Constraints()
            .and_then(|c| c.Append(&topic.cast::<ISpeechRecognitionConstraint>()?))
            .map_err(code)?;
        let compiled = rec.CompileConstraintsAsync().and_then(|op| op.join()).map_err(code)?;
        let st = compiled.Status().map_err(code)?;
        if st != SpeechRecognitionResultStatus::Success {
            return Err(if st == SpeechRecognitionResultStatus::TopicLanguageNotSupported { "language".into() } else { format!("compile {}", st.0) });
        }

        let a = app.clone();
        rec.HypothesisGenerated(&TypedEventHandler::<SpeechRecognizer, SpeechRecognitionHypothesisGeneratedEventArgs>::new(
            move |_, args| {
                if let Ok(args) = args.ok() {
                    let text = args.Hypothesis()?.Text()?.to_string();
                    let _ = a.emit("speech-partial", serde_json::json!({ "text": text }));
                }
                Ok(())
            },
        ))
        .map_err(code)?;

        let ses = rec.ContinuousRecognitionSession().map_err(code)?;
        // Stop by itself after 20 s of silence.
        let _ = ses.SetAutoStopSilenceTimeout(TimeSpan { Duration: 20 * 10_000_000 });
        let a = app.clone();
        ses.ResultGenerated(&TypedEventHandler::<SpeechContinuousRecognitionSession, SpeechContinuousRecognitionResultGeneratedEventArgs>::new(
            move |_, args| {
                if let Ok(args) = args.ok() {
                    let res = args.Result()?;
                    if res.Status()? == SpeechRecognitionResultStatus::Success {
                        let text = res.Text()?.to_string();
                        if !text.trim().is_empty() {
                            let _ = a.emit("speech-final", serde_json::json!({ "text": text }));
                        }
                    }
                }
                Ok(())
            },
        ))
        .map_err(code)?;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<Option<String>>();
        ses.Completed(&TypedEventHandler::<SpeechContinuousRecognitionSession, SpeechContinuousRecognitionCompletedEventArgs>::new(
            move |_, args| {
                let st = args.ok().ok().and_then(|a| a.Status().ok());
                let err = match st {
                    Some(SpeechRecognitionResultStatus::Success) | Some(SpeechRecognitionResultStatus::UserCanceled) | None => None,
                    Some(SpeechRecognitionResultStatus::MicrophoneUnavailable) => Some("mic".to_string()),
                    Some(SpeechRecognitionResultStatus::TimeoutExceeded) => None,
                    Some(s) => Some(format!("status {}", s.0)),
                };
                let _ = done_tx.send(err);
                Ok(())
            },
        ))
        .map_err(code)?;

        ses.StartAsync().and_then(|op| op.join()).map_err(code)?;

        // Wait for speech_stop, or for the session to end by itself.
        loop {
            if let Ok(err) = done_rx.try_recv() {
                return err.map_or(Ok(()), Err);
            }
            match stop.recv_timeout(Duration::from_millis(100)) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        // StopAsync delivers the last pending phrase before it returns.
        let _ = ses.StopAsync().and_then(|op| op.join());
        let _ = done_rx.recv_timeout(Duration::from_millis(1500));
        let _ = rec.Close();
        Ok(())
    }
}

/// Opens Windows' speech privacy page (for the "privacy" error).
#[tauri::command]
pub fn speech_open_settings() {
    #[cfg(windows)]
    unsafe {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let _ = ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from("ms-settings:privacy-speech"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}
