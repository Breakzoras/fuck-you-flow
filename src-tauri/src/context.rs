//! Which application is the user dictating into, and what style fits it.
//! Privacy first: process name and window title only. Password fields are
//! detected through UI Automation and refused. Nearby text is read only when
//! Context Awareness is switched on, and never from sensitive applications.

use serde::{Deserialize, Serialize};

use crate::insertion::Target;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Chat,
    Email,
    Document,
    Code,
    AiChat,
    Browser,
    Terminal,
    Sensitive,
    Unknown,
}

impl AppCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            AppCategory::Chat => "chat",
            AppCategory::Email => "email",
            AppCategory::Document => "document",
            AppCategory::Code => "code",
            AppCategory::AiChat => "ai_chat",
            AppCategory::Browser => "browser",
            AppCategory::Terminal => "terminal",
            AppCategory::Sensitive => "sensitive",
            AppCategory::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppContext {
    pub target: Target,
    pub category: AppCategory,
    pub friendly_name: String,
    /// Style decisions derived from category (overridable by app_styles rows).
    pub trailing_punctuation: bool,
    pub capitalize_first: bool,
    /// Terminals need Ctrl+Shift+V.
    pub shift_paste: bool,
    pub nearby_text: Option<String>,
}

/// Applications where dictation must never read context and where insertion is
/// refused for password-like fields. Matched on the process name (lowercase).
const SENSITIVE_PROCESSES: &[&str] = &[
    "1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe", "lastpass.exe", "dashlane.exe", "nordpass.exe",
    "enpass.exe", "authy.exe", "consent.exe", "logonui.exe", "credentialuihost.exe", "lockapp.exe",
];

/// Linux process names carry no ".exe" and some differ outright, so they are
/// turned into the Windows names the tables below know. Without this the
/// password-manager check never matched on Linux and failed open.
fn windows_name(p: &str) -> String {
    if p.is_empty() || p.ends_with(".exe") {
        return p.to_string();
    }
    let mapped = match p {
        "gnome-terminal-server" | "gnome-terminal" | "konsole" | "xterm" | "uxterm" | "kitty" | "tilix" | "xfce4-terminal"
        | "terminator" | "foot" | "ptyxis" | "mate-terminal" | "lxterminal" | "qterminal" | "alacritty" | "wezterm-gui"
        | "kgx" | "gnome-console" => "wt.exe",
        "firefox-bin" | "firefox-esr" | "firefox" => "firefox.exe",
        "chrome" | "chromium" | "chromium-browser" | "google-chrome" => "chrome.exe",
        "brave" | "brave-browser" => "brave.exe",
        "telegram-desktop" => "telegram.exe",
        "signal-desktop" => "signal.exe",
        "gedit" | "gnome-text-editor" | "kate" | "kwrite" | "mousepad" | "xed" | "pluma" | "soffice.bin" => "notepad.exe",
        "1password" => "1password.exe",
        _ => return format!("{p}.exe"),
    };
    mapped.to_string()
}

fn classify_process(proc_name: &str, title: &str) -> (AppCategory, &'static str) {
    let p = windows_name(&proc_name.to_ascii_lowercase());
    let t = title.to_ascii_lowercase();
    if SENSITIVE_PROCESSES.iter().any(|s| p == *s) {
        return (AppCategory::Sensitive, "Sensitive application");
    }
    match p.as_str() {
        "telegram.exe" | "telegram desktop.exe" => (AppCategory::Chat, "Telegram"),
        "viber.exe" => (AppCategory::Chat, "Viber"),
        "whatsapp.exe" => (AppCategory::Chat, "WhatsApp"),
        "discord.exe" => (AppCategory::Chat, "Discord"),
        "slack.exe" => (AppCategory::Chat, "Slack"),
        "ms-teams.exe" | "teams.exe" => (AppCategory::Chat, "Teams"),
        "signal.exe" => (AppCategory::Chat, "Signal"),
        "messenger.exe" => (AppCategory::Chat, "Messenger"),
        "outlook.exe" | "olk.exe" => (AppCategory::Email, "Outlook"),
        "thunderbird.exe" => (AppCategory::Email, "Thunderbird"),
        "winword.exe" => (AppCategory::Document, "Word"),
        "excel.exe" => (AppCategory::Document, "Excel"),
        "powerpnt.exe" => (AppCategory::Document, "PowerPoint"),
        "onenote.exe" => (AppCategory::Document, "OneNote"),
        "notepad.exe" => (AppCategory::Document, "Notepad"),
        "notepad++.exe" => (AppCategory::Code, "Notepad++"),
        "obsidian.exe" => (AppCategory::Document, "Obsidian"),
        "notion.exe" => (AppCategory::Document, "Notion"),
        "code.exe" => (AppCategory::Code, "VS Code"),
        "cursor.exe" => (AppCategory::Code, "Cursor"),
        "windsurf.exe" => (AppCategory::Code, "Windsurf"),
        "idea64.exe" | "pycharm64.exe" | "webstorm64.exe" | "rider64.exe" | "clion64.exe" => (AppCategory::Code, "JetBrains IDE"),
        "devenv.exe" => (AppCategory::Code, "Visual Studio"),
        "windowsterminal.exe" | "wt.exe" => (AppCategory::Terminal, "Windows Terminal"),
        "cmd.exe" | "powershell.exe" | "pwsh.exe" | "conhost.exe" | "mintty.exe" | "alacritty.exe" | "wezterm-gui.exe" => (AppCategory::Terminal, "Terminal"),
        "claude.exe" => (AppCategory::AiChat, "Claude"),
        "chatgpt.exe" => (AppCategory::AiChat, "ChatGPT"),
        "grok bot.exe" => (AppCategory::AiChat, "Grok"),
        "chrome.exe" | "msedge.exe" | "firefox.exe" | "brave.exe" | "opera.exe" | "vivaldi.exe" | "arc.exe" => classify_browser(&t),
        _ => (AppCategory::Unknown, "Application"),
    }
}

fn classify_browser(title: &str) -> (AppCategory, &'static str) {
    if title.contains("gmail") || title.contains("outlook") || title.contains("mail") {
        (AppCategory::Email, "Webmail")
    } else if title.contains("chatgpt") || title.contains("claude") || title.contains("gemini") || title.contains("copilot") || title.contains("perplexity") {
        (AppCategory::AiChat, "AI chat")
    } else if title.contains("google docs") || title.contains("google docs") || title.contains("notion") || title.contains("- docs") {
        (AppCategory::Document, "Web document")
    } else if title.contains("telegram") || title.contains("whatsapp") || title.contains("slack") || title.contains("discord") || title.contains("messenger") || title.contains("teams") {
        (AppCategory::Chat, "Web chat")
    } else if title.contains("bank") || title.contains("τράπεζα") || title.contains("paypal") || title.contains("stripe") || title.contains("revolut") || title.contains("login") || title.contains("sign in") || title.contains("σύνδεση") {
        (AppCategory::Sensitive, "Sensitive web page")
    } else {
        (AppCategory::Browser, "Browser")
    }
}

/// Final period, capital at the start and Ctrl+Shift+V for one category.
fn category_style(category: AppCategory) -> (bool, bool, bool) {
    match category {
        AppCategory::Chat => (false, true, false),
        AppCategory::Terminal => (false, false, true),
        AppCategory::Code => (false, false, false),
        AppCategory::AiChat => (true, true, false),
        AppCategory::Email | AppCategory::Document => (true, true, false),
        _ => (true, true, false),
    }
}

pub fn build_context(target: Target) -> AppContext {
    let (category, friendly) = classify_process(&target.process_name, &target.title);
    let (trailing, cap, shift_paste) = category_style(category);
    AppContext { target, category, friendly_name: friendly.to_string(), trailing_punctuation: trailing, capitalize_first: cap, shift_paste, nearby_text: None }
}

fn style_matches(s: &crate::db::AppStyle, process_lower: &str, category: &str) -> bool {
    let m = s.process_match.to_ascii_lowercase();
    s.enabled && ((!m.is_empty() && process_lower.contains(&m)) || (!category.is_empty() && s.category == category))
}

/// The style a History entry was dictated under, rebuilt from what the entry
/// stores: (final period, capital at the start). The window title is not
/// stored, so this starts from the stored category, never from the process
/// name: a web chat in a browser was stored as "chat" and stays chat. A
/// transcribed file ("file") was cleaned with the default style and no
/// overrides, and so is a category this program does not know.
pub fn stored_style(process: Option<&str>, category: Option<&str>, styles: &[crate::db::AppStyle]) -> (bool, bool) {
    let known = [
        AppCategory::Chat, AppCategory::Email, AppCategory::Document, AppCategory::Code, AppCategory::AiChat,
        AppCategory::Browser, AppCategory::Terminal, AppCategory::Sensitive, AppCategory::Unknown,
    ];
    let Some(parsed) = known.into_iter().find(|c| Some(c.as_str()) == category) else {
        let (trailing, cap, _) = category_style(AppCategory::Unknown);
        return (trailing, cap);
    };
    let (mut trailing, mut cap, _) = category_style(parsed);
    let p = process.unwrap_or("").to_ascii_lowercase();
    for s in styles.iter().filter(|s| style_matches(s, &p, parsed.as_str())) {
        trailing = s.trailing_punctuation;
        cap = s.capitalize_first;
    }
    (trailing, cap)
}

/// Overrides from the user's app style table (process_match is a case-insensitive
/// substring of the process name, or the category name).
pub fn apply_style_overrides(ctx: &mut AppContext, styles: &[crate::db::AppStyle]) {
    let p = ctx.target.process_name.to_ascii_lowercase();
    let category = ctx.category.as_str();
    for s in styles.iter() {
        if style_matches(s, &p, category) {
            ctx.trailing_punctuation = s.trailing_punctuation;
            ctx.capitalize_first = s.capitalize_first;
            if !s.name.is_empty() {
                ctx.friendly_name = s.name.clone();
            }
        }
    }
}

#[cfg(windows)]
pub mod uia {
    //! UI Automation: focused element inspection. Used for password detection
    //! and, when the user enabled Context Awareness, a little text near the caret.
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationValuePattern, TextPatternRangeEndpoint_End,
        TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPatternId, UIA_ValuePatternId,
    };

    /// How much text in front of the caret is read. The engine is given at
    /// most 200 characters of it (`pipeline::join_prompt`); a little more
    /// leaves room to cut at a word.
    const BEFORE_CARET: i32 = 300;

    /// The text that ends where `anchor` starts: what stands before the caret
    /// when `anchor` is the selection, or the end of the document when it is
    /// an empty range at the end.
    unsafe fn text_ending_at(anchor: &IUIAutomationTextRange) -> Option<String> {
        let r = anchor.Clone().ok()?;
        r.MoveEndpointByRange(TextPatternRangeEndpoint_End, anchor, TextPatternRangeEndpoint_Start).ok()?;
        r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -BEFORE_CARET).ok()?;
        let t = r.GetText(BEFORE_CARET + 10).ok()?.to_string();
        (!t.trim().is_empty()).then_some(t)
    }

    /// The text before the caret, or the end of the field when the app keeps
    /// no caret for UI Automation. 0.9.24 and before read the first 400
    /// characters of the field instead, which in a long message is its start.
    unsafe fn text_before_caret(p: &IUIAutomationTextPattern) -> Option<String> {
        if let Ok(sel) = p.GetSelection() {
            if sel.Length().unwrap_or(0) > 0 {
                if let Ok(caret) = sel.GetElement(0) {
                    if let Some(t) = text_ending_at(&caret) {
                        return Some(t);
                    }
                }
            }
        }
        let doc = p.DocumentRange().ok()?;
        let end = doc.Clone().ok()?;
        end.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &doc, TextPatternRangeEndpoint_End).ok()?;
        text_ending_at(&end)
    }

    #[derive(Debug, Clone, Default)]
    pub struct FocusInfo {
        pub is_password: bool,
        pub control_type: i32,
        pub name: String,
        pub value_preview: Option<String>,
    }

    /// Runs on a fresh thread each time so COM apartment state never leaks into
    /// the caller. Cheap enough (a few ms).
    pub fn inspect_focus(read_text: bool) -> FocusInfo {
        let handle = std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(automation): windows::core::Result<IUIAutomation> = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return FocusInfo::default() };
            let Ok(el) = automation.GetFocusedElement() else { return FocusInfo::default() };
            let is_password = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
            let control_type = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
            let name = el.CurrentName().map(|n| n.to_string()).unwrap_or_default();
            let mut value_preview = None;
            if read_text && !is_password {
                if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                    value_preview = text_before_caret(&p);
                }
                if value_preview.is_none() {
                    if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                        if let Ok(v) = p.CurrentValue() {
                            let s = v.to_string();
                            value_preview = Some(s.chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect());
                        }
                    }
                }
            }
            FocusInfo { is_password, control_type, name, value_preview }
        });
        handle.join().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Linux the process is "keepassxc", never "keepassxc.exe"; the
    /// password-manager refusal has to fire for both.
    #[test]
    fn linux_process_names_hit_the_same_tables() {
        assert_eq!(classify_process("keepassxc", "").0, AppCategory::Sensitive);
        assert_eq!(classify_process("KeePassXC.exe", "").0, AppCategory::Sensitive);
        assert_eq!(classify_process("bitwarden", "").0, AppCategory::Sensitive);
        assert_eq!(classify_process("gnome-terminal-server", "").0, AppCategory::Terminal);
        assert_eq!(classify_process("firefox-bin", "Gmail").0, AppCategory::Email);
        assert_eq!(classify_process("", "").0, AppCategory::Unknown);
    }

    #[test]
    fn classifies_known_apps() {
        assert_eq!(classify_process("Telegram.exe", "Telegram").0, AppCategory::Chat);
        assert_eq!(classify_process("chrome.exe", "Inbox (3) - Gmail - Google Chrome").0, AppCategory::Email);
        assert_eq!(classify_process("chrome.exe", "ChatGPT - Google Chrome").0, AppCategory::AiChat);
        assert_eq!(classify_process("Code.exe", "main.rs - lalia").0, AppCategory::Code);
        assert_eq!(classify_process("1Password.exe", "").0, AppCategory::Sensitive);
        assert_eq!(classify_process("WindowsTerminal.exe", "").0, AppCategory::Terminal);
    }

    #[test]
    fn chat_style_has_no_trailing_period() {
        let ctx = build_context(Target { process_name: "Telegram.exe".into(), ..Default::default() });
        assert!(!ctx.trailing_punctuation);
        assert!(ctx.capitalize_first);
        let ctx = build_context(Target { process_name: "WINWORD.EXE".into(), ..Default::default() });
        assert!(ctx.trailing_punctuation);
    }

    fn style(process_match: &str, category: &str, trailing: bool, enabled: bool) -> crate::db::AppStyle {
        crate::db::AppStyle {
            id: "s".into(),
            name: String::new(),
            process_match: process_match.into(),
            category: category.into(),
            trailing_punctuation: trailing,
            capitalize_first: true,
            tone: String::new(),
            enabled,
        }
    }

    /// History "Re-clean" used to clean every entry with a final period,
    /// chat rows included (29 October 2026).
    #[test]
    fn a_history_entry_gets_back_the_style_it_was_dictated_under() {
        // a web chat in a browser: the stored category decides, not the process
        assert_eq!(stored_style(Some("chrome.exe"), Some("chat"), &[]), (false, true));
        assert_eq!(stored_style(Some("WINWORD.EXE"), Some("document"), &[]), (true, true));
        assert_eq!(stored_style(Some("code.exe"), Some("code"), &[]), (false, false));
        // the user's own styles apply as they did live
        assert_eq!(stored_style(Some("Telegram.exe"), Some("chat"), &[style("telegram", "", true, true)]), (true, true));
        assert_eq!(stored_style(Some("notepad.exe"), Some("document"), &[style("", "document", false, true)]), (false, true));
        assert_eq!(stored_style(Some("Telegram.exe"), Some("chat"), &[style("telegram", "", true, false)]), (false, true));
        // a transcribed file, an unknown or a missing category: the default, no overrides
        assert_eq!(stored_style(Some("talk.mp3"), Some("file"), &[style("talk", "", false, true)]), (true, true));
        assert_eq!(stored_style(None, None, &[style("", "", false, true)]), (true, true));
    }
}
