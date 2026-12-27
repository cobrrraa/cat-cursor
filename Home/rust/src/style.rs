use crate::lang;
use crate::maths::V4;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Animal {
    Cat = 0,
    Fox = 1,
    Bunny = 2,
    Bear = 3,
    Dog = 4,
    Picture = 5,
}

impl Animal {
    pub fn as_str(self) -> &'static str {
        match self {
            Animal::Cat => "cat",
            Animal::Fox => "fox",
            Animal::Bunny => "bunny",
            Animal::Bear => "bear",
            Animal::Dog => "dog",
            Animal::Picture => "picture",
        }
    }

    pub fn from_str_or_int(v: &Value) -> Option<Self> {
        if let Some(s) = v.as_str() {
            match s {
                "cat" => Some(Animal::Cat),
                "fox" => Some(Animal::Fox),
                "bunny" => Some(Animal::Bunny),
                "bear" => Some(Animal::Bear),
                "dog" => Some(Animal::Dog),
                "picture" => Some(Animal::Picture),
                _ => None,
            }
        } else if let Some(n) = v.as_i64() {
            match n {
                0 => Some(Animal::Cat),
                1 => Some(Animal::Fox),
                2 => Some(Animal::Bunny),
                3 => Some(Animal::Bear),
                4 => Some(Animal::Dog),
                5 => Some(Animal::Picture),
                _ => None,
            }
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Pattern {
    Solid = 0,
    Tabby = 1,
    Tuxedo = 2,
    Patches = 3,
    Points = 4,
    Spots = 5,
}

impl Pattern {
    pub fn from_str_or_int(v: &Value) -> Option<Self> {
        if let Some(n) = v.as_i64() {
            match n {
                0 => Some(Pattern::Solid),
                1 => Some(Pattern::Tabby),
                2 => Some(Pattern::Tuxedo),
                3 => Some(Pattern::Patches),
                4 => Some(Pattern::Points),
                5 => Some(Pattern::Spots),
                _ => None,
            }
        } else if let Some(s) = v.as_str() {
            match s {
                "solid" => Some(Pattern::Solid),
                "tabby" => Some(Pattern::Tabby),
                "tuxedo" => Some(Pattern::Tuxedo),
                "patches" => Some(Pattern::Patches),
                "points" => Some(Pattern::Points),
                "spots" => Some(Pattern::Spots),
                _ => None,
            }
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Accessory {
    None = 0,
    Collar = 1,
    Bow = 2,
    Santa = 3,
}

impl Accessory {
    pub fn as_str(self) -> &'static str {
        match self {
            Accessory::None => "none",
            Accessory::Collar => "collar",
            Accessory::Bow => "bow",
            Accessory::Santa => "santa",
        }
    }

    pub fn from_str_or_int(v: &Value) -> Option<Self> {
        if let Some(s) = v.as_str() {
            match s {
                "none" => Some(Accessory::None),
                "collar" => Some(Accessory::Collar),
                "bow" => Some(Accessory::Bow),
                "santa" => Some(Accessory::Santa),
                _ => None,
            }
        } else if let Some(n) = v.as_i64() {
            match n {
                0 => Some(Accessory::None),
                1 => Some(Accessory::Collar),
                2 => Some(Accessory::Bow),
                3 => Some(Accessory::Santa),
                _ => None,
            }
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub portrait: i32,
    pub animal: Animal,
    pub pattern: Pattern,
    pub fur: String,
    pub fur2: String,
    pub eye: String,
    pub pupil: String,
    pub pupil_size: f32,
    pub eye_size: f32,
    pub outline: String,
    pub outline_width: f32,
    pub inner: String,
    pub nose: bool,
    pub accent: String,
    pub accessory: Accessory,
    pub accessory_color: String,
    pub body_length: f32,
    pub chub: f32,
    pub head: f32,
    pub ears: f32,
    pub tail: f32,
    pub fluff: f32,
    pub word: String,
    pub emoji: String,
    pub image_file: Option<String>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            id: "midnight".to_string(),
            name: "Midnight".to_string(),
            portrait: 0,
            animal: Animal::Cat,
            pattern: Pattern::Solid,
            fur: "050505".to_string(),
            fur2: "2A2A2A".to_string(),
            eye: "E5B437".to_string(),
            pupil: "050505".to_string(),
            pupil_size: 0.68,
            eye_size: 1.0,
            outline: "FAFAF7".to_string(),
            outline_width: 1.0,
            inner: "161616".to_string(),
            nose: false,
            accent: "E5B437".to_string(),
            accessory: Accessory::None,
            accessory_color: "D8392F".to_string(),
            body_length: 1.0,
            chub: 1.0,
            head: 1.0,
            ears: 1.0,
            tail: 1.0,
            fluff: 1.0,
            word: "MEOW!".to_string(),
            emoji: "\u{1F438}".to_string(),
            image_file: None,
        }
    }
}

impl Style {
    #[inline]
    pub fn is_lyutsik(&self) -> bool {
        self.portrait == 3 && self.animal == Animal::Cat
    }

    pub fn builtins() -> Vec<Style> {
        vec![
            Style {
                id: "tortie".into(),
                name: "My cat".into(),
                portrait: 1,
                fur: "27252D".into(),
                fur2: "DCAC77".into(),
                eye: "BFD078".into(),
                pupil: "16131E".into(),
                pupil_size: 0.68,
                eye_size: 1.01,
                inner: "99756A".into(),
                accent: "EA9961".into(),
                pattern: Pattern::Patches,
                body_length: 1.28,
                head: 1.04,
                ears: 1.04,
                chub: 1.11,
                tail: 1.06,
                fluff: 3.0,
                outline_width: 0.7,
                ..Default::default()
            },
            Style {
                id: "sable".into(),
                name: "My dog".into(),
                portrait: 2,
                animal: Animal::Dog,
                fur: "191C23".into(),
                fur2: "CEAA7E".into(),
                eye: "996539".into(),
                pupil: "13151D".into(),
                pupil_size: 0.74,
                eye_size: 1.02,
                inner: "716461".into(),
                accent: "F7B960".into(),
                pattern: Pattern::Patches,
                nose: true,
                body_length: 1.12,
                head: 1.05,
                ears: 1.02,
                tail: 1.04,
                fluff: 1.83,
                chub: 1.04,
                word: "WOOF!".into(),
                outline_width: 0.7,
                ..Default::default()
            },
            Style {
                id: "lyutsik".into(),
                name: "Lyutsik".into(),
                portrait: 3,
                pattern: Pattern::Tabby,
                fur: "BDB9B5".into(),
                fur2: "474247".into(),
                inner: "C69892".into(),
                eye: "FFB124".into(),
                pupil: "20191D".into(),
                pupil_size: 0.65,
                eye_size: 1.04,
                nose: true,
                accent: "FFB124".into(),
                outline_width: 0.73,
                body_length: 1.36,
                chub: 1.35,
                head: 0.82,
                ears: 0.78,
                tail: 0.96,
                fluff: 2.45,
                ..Default::default()
            },
            Style {
                id: "midnight".into(),
                ..Default::default()
            },
            Style {
                id: "marmalade".into(),
                name: "Marmalade".into(),
                pattern: Pattern::Tabby,
                fur: "F08C2E".into(),
                fur2: "B9531A".into(),
                eye: "FFFFFF".into(),
                pupil: "1A1210".into(),
                pupil_size: 0.84,
                inner: "F6B07A".into(),
                ..Default::default()
            },
            Style {
                id: "tuxedo".into(),
                name: "Tuxedo".into(),
                pattern: Pattern::Tuxedo,
                fur: "17181C".into(),
                fur2: "FBFAF6".into(),
                eye: "8CCB5E".into(),
                pupil: "0B0B0B".into(),
                pupil_size: 0.7,
                outline: "D9DCE3".into(),
                inner: "E9A7A7".into(),
                nose: true,
                accessory: Accessory::Bow,
                ..Default::default()
            },
            Style {
                id: "calico".into(),
                name: "Calico".into(),
                pattern: Pattern::Patches,
                fur: "FBF5EA".into(),
                fur2: "E58A3A".into(),
                eye: "5B9E6B".into(),
                pupil: "171310".into(),
                pupil_size: 0.74,
                outline: "C9BBA6".into(),
                inner: "F2B6AC".into(),
                nose: true,
                ..Default::default()
            },
            Style {
                id: "siamese".into(),
                name: "Siamese".into(),
                pattern: Pattern::Points,
                fur: "EFE2CC".into(),
                fur2: "4A382F".into(),
                eye: "6FB6E8".into(),
                pupil: "14202B".into(),
                pupil_size: 0.62,
                inner: "6B5145".into(),
                ..Default::default()
            },
            Style {
                id: "smoke".into(),
                name: "Smoke".into(),
                pattern: Pattern::Tabby,
                fur: "8E97A3".into(),
                fur2: "59626F".into(),
                eye: "F2D24B".into(),
                pupil: "15181C".into(),
                pupil_size: 0.66,
                inner: "C8A3A6".into(),
                nose: true,
                accessory: Accessory::Collar,
                chub: 1.1,
                ..Default::default()
            },
            Style {
                id: "fox".into(),
                name: "Fox".into(),
                animal: Animal::Fox,
                pattern: Pattern::Tuxedo,
                fur: "E2642B".into(),
                fur2: "FFF6EA".into(),
                eye: "2A1712".into(),
                pupil: "1A0E0A".into(),
                pupil_size: 0.9,
                eye_size: 0.85,
                inner: "3A2019".into(),
                nose: true,
                ears: 1.05,
                tail: 1.05,
                fluff: 2.6,
                word: "YIP!".into(),
                ..Default::default()
            },
            Style {
                id: "bunny".into(),
                name: "Bunny".into(),
                animal: Animal::Bunny,
                fur: "FFF9F3".into(),
                fur2: "F3DCD3".into(),
                eye: "3A2B2B".into(),
                pupil: "241919".into(),
                pupil_size: 0.9,
                outline: "D9C6BF".into(),
                inner: "F6B8BE".into(),
                nose: true,
                accent: "F08CA0".into(),
                word: "SQUEAK!".into(),
                ..Default::default()
            },
            Style {
                id: "bear".into(),
                name: "Bear".into(),
                animal: Animal::Bear,
                fur: "8A5A3A".into(),
                fur2: "D9B48C".into(),
                eye: "20130C".into(),
                pupil: "160C07".into(),
                pupil_size: 0.9,
                eye_size: 0.8,
                inner: "D9B48C".into(),
                nose: true,
                chub: 1.18,
                word: "ROAR!".into(),
                ..Default::default()
            },
            Style {
                id: "puppy".into(),
                name: "Puppy".into(),
                animal: Animal::Dog,
                pattern: Pattern::Patches,
                fur: "FFF4E2".into(),
                fur2: "A86A3D".into(),
                eye: "2A1B12".into(),
                pupil: "1B110B".into(),
                pupil_size: 0.9,
                outline: "CDB79C".into(),
                inner: "A86A3D".into(),
                nose: true,
                accessory: Accessory::Collar,
                accessory_color: "3E8EDE".into(),
                word: "WOOF!".into(),
                ..Default::default()
            },
            Style {
                id: "santa".into(),
                name: "Santa Paws".into(),
                accessory: Accessory::Santa,
                ..Default::default()
            },
            Style {
                id: "frog".into(),
                name: "Emoji".into(),
                animal: Animal::Picture,
                word: "RIBBIT!".into(),
                ..Default::default()
            },
        ]
    }

    pub fn title(&self) -> String {
        for b in Self::builtins() {
            if b.id == self.id {
                return if b.name == self.name {
                    lang::l(&format!("style.{}", self.id))
                } else {
                    self.name.clone()
                };
            }
        }
        self.name.clone()
    }

    pub fn says(&self) -> String {
        let key = match self.word.as_str() {
            "MEOW!" => Some("word.meow"),
            "YIP!" => Some("word.yip"),
            "SQUEAK!" => Some("word.squeak"),
            "ROAR!" => Some("word.roar"),
            "WOOF!" => Some("word.woof"),
            "HEY!" => Some("word.hey"),
            "RIBBIT!" => Some("word.ribbit"),
            "ZAP!" => Some("word.zap"),
            "FWOOSH!" => Some("word.fwoosh"),
            "BRRR!" => Some("word.brrr"),
            "BOOM!" => Some("word.boom"),
            "POOF!" => Some("word.poof"),
            "TA-DA!" => Some("word.tada"),
            _ => None,
        };
        if let Some(k) = key {
            lang::l(k)
        } else {
            self.word.clone()
        }
    }

    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.id,
            self.name,
            self.portrait,
            self.animal.as_str(),
            self.pattern as i32,
            self.fur,
            self.fur2,
            self.eye,
            self.pupil,
            self.pupil_size,
            self.eye_size,
            self.outline,
            self.outline_width,
            self.inner,
            self.nose,
            self.accent,
            self.accessory.as_str(),
            self.accessory_color,
            self.body_length,
            self.chub,
            self.head,
            self.ears,
            self.tail,
            self.fluff,
            self.word,
            self.emoji,
            self.image_file.as_deref().unwrap_or("")
        )
    }

    pub fn to_json_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), Value::String(self.id.clone()));
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("portrait".into(), Value::from(self.portrait));
        m.insert("animal".into(), Value::String(self.animal.as_str().into()));
        m.insert("pattern".into(), Value::from(self.pattern as i32));
        m.insert("fur".into(), Value::String(self.fur.clone()));
        m.insert("fur2".into(), Value::String(self.fur2.clone()));
        m.insert("eye".into(), Value::String(self.eye.clone()));
        m.insert("pupil".into(), Value::String(self.pupil.clone()));
        m.insert("pupilSize".into(), Value::from(self.pupil_size));
        m.insert("eyeSize".into(), Value::from(self.eye_size));
        m.insert("outline".into(), Value::String(self.outline.clone()));
        m.insert("outlineWidth".into(), Value::from(self.outline_width));
        m.insert("inner".into(), Value::String(self.inner.clone()));
        m.insert("nose".into(), Value::from(self.nose));
        m.insert("accent".into(), Value::String(self.accent.clone()));
        m.insert("accessory".into(), Value::String(self.accessory.as_str().into()));
        m.insert("accessoryColor".into(), Value::String(self.accessory_color.clone()));
        m.insert("bodyLength".into(), Value::from(self.body_length));
        m.insert("chub".into(), Value::from(self.chub));
        m.insert("head".into(), Value::from(self.head));
        m.insert("ears".into(), Value::from(self.ears));
        m.insert("tail".into(), Value::from(self.tail));
        m.insert("fluff".into(), Value::from(self.fluff));
        m.insert("word".into(), Value::String(self.word.clone()));
        m.insert("emoji".into(), Value::String(self.emoji.clone()));
        if let Some(ref img) = self.image_file {
            m.insert("imageFile".into(), Value::String(img.clone()));
        }
        Value::Object(m)
    }

    pub fn from_json_value(v: &Value) -> Self {
        let mut s = Self::default();
        let Some(obj) = v.as_object() else { return s; };
        let get_str = |k: &str| obj.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
        let get_f32 = |k: &str| {
            obj.get(k)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .filter(|x| x.is_finite())
        };
        if let Some(x) = get_str("id") { s.id = x; }
        if let Some(x) = get_str("name") { s.name = x; }
        if let Some(x) = obj.get("portrait").and_then(|x| x.as_i64()) { s.portrait = x as i32; }
        if let Some(x) = obj.get("animal").and_then(Animal::from_str_or_int) { s.animal = x; }
        if let Some(x) = obj.get("pattern").and_then(Pattern::from_str_or_int) { s.pattern = x; }
        if let Some(x) = get_str("fur") { s.fur = x; }
        if let Some(x) = get_str("fur2") { s.fur2 = x; }
        if let Some(x) = get_str("eye") { s.eye = x; }
        if let Some(x) = get_str("pupil") { s.pupil = x; }
        if let Some(x) = get_f32("pupilSize") { s.pupil_size = x; }
        if let Some(x) = get_f32("eyeSize") { s.eye_size = x; }
        if let Some(x) = get_str("outline") { s.outline = x; }
        if let Some(x) = get_f32("outlineWidth") { s.outline_width = x; }
        if let Some(x) = get_str("inner") { s.inner = x; }
        if let Some(x) = obj.get("nose").and_then(|x| x.as_bool()) { s.nose = x; }
        if let Some(x) = get_str("accent") { s.accent = x; }
        if let Some(x) = obj.get("accessory").and_then(Accessory::from_str_or_int) { s.accessory = x; }
        if let Some(x) = get_str("accessoryColor") { s.accessory_color = x; }
        if let Some(x) = get_f32("bodyLength") { s.body_length = x; }
        if let Some(x) = get_f32("chub") { s.chub = x; }
        if let Some(x) = get_f32("head") { s.head = x; }
        if let Some(x) = get_f32("ears") { s.ears = x; }
        if let Some(x) = get_f32("tail") { s.tail = x; }
        if let Some(x) = get_f32("fluff") { s.fluff = x; }
        if let Some(x) = get_str("word") { s.word = x; }
        if let Some(x) = get_str("emoji") { s.emoji = x; }
        if let Some(x) = get_str("imageFile") { s.image_file = Some(x); }
        s.body_length = s.body_length.clamp(0.7, 1.45);
        s
    }

    pub fn parse_rgb(hex: &str) -> (u8, u8, u8) {
        let v = u32::from_str_radix(hex.trim(), 16).unwrap_or(0);
        (((v >> 16) & 255) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8)
    }

    pub fn argb(hex: &str, alpha: f64) -> u32 {
        let (r, g, b) = Self::parse_rgb(hex);
        let a = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
        (a << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    pub fn vec(hex: &str) -> V4 {
        let (r, g, b) = Self::parse_rgb(hex);
        V4::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }
}

impl Serialize for Style {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json_value().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Style {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(deserializer)?;
        Ok(Style::from_json_value(&v))
    }
}
