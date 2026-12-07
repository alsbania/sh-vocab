//! 发音：先试有道在线发音，失败（离线 / 接口抽风）退回浏览器自带的 Web Speech。
//!
//! 有道那个接口是 `dict.youdao.com/dictvoice`，用 `<audio src>` 直连，不需要 key，
//! 也不需要 CORS（audio 元素不受同源策略限制）。

use wasm_bindgen::JsCast;
use web_sys::HtmlAudioElement;

/// 有道英音
const YOUDAO: &str = "https://dict.youdao.com/dictvoice?audio=";

/// 念一个词。`enabled=false` 时直接返回（设置页的发音开关）。
pub fn speak(word: &str, enabled: bool) {
    if !enabled || word.trim().is_empty() {
        return;
    }
    let url = format!("{}{}&type=1", YOUDAO, js_sys::encode_uri_component(word));
    match HtmlAudioElement::new_with_src(&url) {
        Ok(audio) => {
            // 播放失败（离线最常见）时退回系统语音
            let word = word.to_string();
            let on_err = wasm_bindgen::closure::Closure::<dyn FnMut()>::once(move || {
                speak_fallback(&word)
            });
            audio.set_onerror(Some(on_err.as_ref().unchecked_ref()));
            on_err.forget();
            let _ = audio.play();
        }
        Err(_) => speak_fallback(word),
    }
}

/// 用浏览器语音合成兜底。系统没中文/英音也不会报错，就是没声音。
fn speak_fallback(word: &str) {
    let Some(win) = web_sys::window() else { return };
    let Ok(synth) = win.speech_synthesis() else { return };
    if let Ok(u) = web_sys::SpeechSynthesisUtterance::new_with_text(word) {
        u.set_lang("en-GB");
        u.set_rate(0.9);
        let _ = synth.speak(&u);
    }
}
