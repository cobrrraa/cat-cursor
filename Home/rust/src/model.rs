use crate::lang;
use crate::style::Style;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

pub static RED_THEME: AtomicBool = AtomicBool::new(true);

pub fn accent_hex() -> &'static str {
    if RED_THEME.load(Ordering::Relaxed) {
        "C23A54"
    } else {
        "E5B437"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub selected: String,
    pub language: String,
    pub look: String,
    pub toy: String,
    pub enabled: bool,
    pub naps: bool,
    #[serde(rename = "mouseActions")]
    pub mouse_actions: bool,
    #[serde(rename = "pausePreview")]
    pub pause_preview: bool,
    #[serde(rename = "fpsLimit")]
    pub fps_limit: i32,
    pub size: f64,
    pub opacity: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            selected: "tortie".into(),
            language: "ru".into(),
            look: "yarn".into(),
            toy: "yarn".into(),
            enabled: true,
            naps: true,
            mouse_actions: false,
            pause_preview: true,
            fps_limit: 0,
            size: 93.0,
            opacity: 1.0,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if !self.size.is_finite() {
            self.size = 93.0;
        }
        self.size = self.size.clamp(36.0, 150.0);
        if !self.opacity.is_finite() {
            self.opacity = 1.0;
        }
        self.opacity = self.opacity.clamp(0.3, 1.0);
        if !matches!(self.fps_limit, 0 | 60 | 75 | 120 | 144 | 180) {
            self.fps_limit = 0;
        }
    }
}

pub struct Store {
    pub folder: PathBuf,
}

impl Store {
    pub fn default_folder() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(feature = "production")]
        {
            base.join("CatCursorHome")
        }
        #[cfg(not(feature = "production"))]
        {
            base.join("CatCursorHomeRustExperimental")
        }
    }

    pub fn new(folder: PathBuf) -> Self {
        let _ = fs::create_dir_all(&folder);
        Self { folder }
    }

    pub fn write_atomic(&self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let _ = fs::create_dir_all(&self.folder);
        let target = self.folder.join(name);
        let tmp = self.folder.join(format!("{name}.new"));
        fs::write(&tmp, data)?;
        if target.exists() {
            // Atomic replace on Windows via ReplaceFileW fallback to rename
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::remove_file(&target);
                fs::rename(&tmp, &target)?;
            }
        } else {
            fs::rename(&tmp, &target)?;
        }
        Ok(())
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
}

#[derive(Clone)]
pub struct ModelSnapshot {
    pub settings: Settings,
    pub current: Style,
    pub custom: Vec<Style>,
    pub builtins: Vec<Style>,
}

pub struct Model {
    pub store: Store,
    inner: RwLock<ModelSnapshot>,
}

impl Model {
    pub fn load(folder: PathBuf) -> Arc<Self> {
        let store = Store::new(folder);
        let mut settings = Settings::default();
        let s_path = store.path("settings.json");
        if s_path.exists() {
            if let Ok(text) = fs::read_to_string(&s_path) {
                if let Ok(parsed) = serde_json::from_str::<Settings>(text.trim_start_matches('\u{FEFF}')) {
                    settings = parsed;
                }
            }
        }
        settings.sanitize();
        lang::use_lang(&settings.language);
        RED_THEME.store(settings.look != "parts", Ordering::Relaxed);

        let mut custom = Vec::new();
        let l_path = store.path("styles.json");
        if l_path.exists() {
            match fs::read_to_string(&l_path)
                .ok()
                .and_then(|t| serde_json::from_str::<Vec<serde_json::Value>>(t.trim_start_matches('\u{FEFF}')).ok())
            {
                Some(arr) => {
                    for v in arr {
                        custom.push(Style::from_json_value(&v));
                    }
                }
                None => {
                    // Backup corrupted styles.json without crashing or losing user data
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let backup = store.path(&format!("styles-unreadable-{ts}.json"));
                    let _ = fs::copy(&l_path, &backup);
                }
            }
        }

        let builtins = Style::builtins();
        let current = find_style(&builtins, &custom, &settings.selected);
        Arc::new(Self {
            store,
            inner: RwLock::new(ModelSnapshot {
                settings,
                current,
                custom,
                builtins,
            }),
        })
    }

    pub fn snapshot(&self) -> ModelSnapshot {
        self.inner.read().unwrap().clone()
    }

    pub fn settings(&self) -> Settings {
        self.inner.read().unwrap().settings.clone()
    }

    pub fn current_style(&self) -> Style {
        self.inner.read().unwrap().current.clone()
    }

    pub fn all_styles(&self) -> Vec<Style> {
        let g = self.inner.read().unwrap();
        let mut out = g.builtins.clone();
        out.extend(g.custom.iter().cloned());
        out
    }

    pub fn select(&self, id: &str) {
        {
            let mut g = self.inner.write().unwrap();
            g.settings.selected = id.to_string();
            g.current = find_style(&g.builtins, &g.custom, &g.settings.selected);
        }
        self.save();
    }

    pub fn toggle(&self, enabled: bool) {
        {
            let mut g = self.inner.write().unwrap();
            if g.settings.enabled == enabled {
                return;
            }
            g.settings.enabled = enabled;
        }
        self.save();
    }

    pub fn update_from_ipc(&self, mut settings: Settings, custom: Option<Vec<Style>>) {
        settings.sanitize();
        lang::use_lang(&settings.language);
        RED_THEME.store(settings.look != "parts", Ordering::Relaxed);
        {
            let mut g = self.inner.write().unwrap();
            g.settings = settings;
            if let Some(c) = custom {
                g.custom = c;
            }
            g.current = find_style(&g.builtins, &g.custom, &g.settings.selected);
        }
        self.save();
    }

    pub fn save(&self) {
        let snap = self.snapshot();
        if let Ok(s_json) = serde_json::to_vec(&snap.settings) {
            let _ = self.store.write_atomic("settings.json", &s_json);
        }
        if let Ok(c_json) = serde_json::to_vec(&snap.custom) {
            let _ = self.store.write_atomic("styles.json", &c_json);
        }
    }

    pub fn store_folder(&self) -> &Path {
        &self.store.folder
    }
}

fn find_style(builtins: &[Style], custom: &[Style], id: &str) -> Style {
    custom
        .iter()
        .chain(builtins.iter())
        .find(|s| s.id == id)
        .cloned()
        .unwrap_or_else(|| builtins[0].clone())
}
