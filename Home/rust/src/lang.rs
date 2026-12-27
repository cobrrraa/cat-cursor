use serde_json::Value;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

static EN_JSON: &str = include_str!("../../Languages/en.json");
static RU_JSON: &str = include_str!("../../Languages/ru.json");

#[derive(Clone, Debug)]
pub struct Language {
    pub id: String,
    pub code: String,
    pub name: String,
    pub texts: HashMap<String, String>,
}

impl Language {
    fn from_json(json: &str, id: &str) -> Self {
        let trimmed = json.trim_start_matches('\u{FEFF}');
        let val: Value = serde_json::from_str(trimmed).unwrap_or(Value::Null);
        let str_field = |k: &str| {
            val.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let mut texts = HashMap::new();
        if let Some(obj) = val.get("texts").and_then(|v| v.as_object()) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    texts.insert(k.clone(), s.to_string());
                }
            }
        }
        Self {
            id: id.to_string(),
            code: str_field("code"),
            name: str_field("language"),
            texts,
        }
    }
}

struct LangState {
    en: Language,
    all: Vec<Language>,
    current: usize,
}

static STATE: OnceLock<RwLock<LangState>> = OnceLock::new();

fn state() -> &'static RwLock<LangState> {
    STATE.get_or_init(|| {
        let en = Language::from_json(EN_JSON, "en");
        let ru = Language::from_json(RU_JSON, "ru");
        let all = vec![en.clone(), ru];
        RwLock::new(LangState { en, all, current: 1 }) // default ru
    })
}

pub fn use_lang(id: &str) {
    let mut s = state().write().unwrap();
    if let Some(idx) = s.all.iter().position(|l| l.id == id) {
        s.current = idx;
    } else if id.is_empty() {
        // Default to ru if system locale starts with ru, else en
        s.current = 1;
    } else {
        s.current = 0;
    }
}

pub fn current_code() -> String {
    let s = state().read().unwrap();
    s.all[s.current].code.clone()
}

pub fn l(key: &str) -> String {
    l_fill(key, &[])
}

pub fn l_fill(key: &str, fill: &[(&str, &str)]) -> String {
    let s = state().read().unwrap();
    let cur = &s.all[s.current].texts;
    let en = &s.en.texts;
    let win_key = format!("{key}.windows");
    let raw = cur
        .get(&win_key)
        .or_else(|| cur.get(key))
        .or_else(|| en.get(&win_key))
        .or_else(|| en.get(key))
        .map(|v| v.as_str())
        .unwrap_or(key);
    if fill.is_empty() {
        return raw.to_string();
    }
    let mut out = raw.to_string();
    for (k, v) in fill {
        let pat = format!("{{{k}}}");
        out = out.replace(&pat, v);
    }
    out
}
