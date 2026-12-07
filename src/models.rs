//! 数据结构：词库、词条、分组。

use serde::Deserialize;

/// 一条例句（英中对照）
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Ex {
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub zh: String,
}

/// 一个词条
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Word {
    /// 书里的序号
    #[serde(default)]
    pub i: u32,
    /// 单词 / 词组
    pub w: String,
    /// IPA 音标，形如 /əˈbɪləti/
    #[serde(default)]
    pub p: String,
    /// 音标来源：cmu / ocr / none
    #[serde(default)]
    pub ps: String,
    /// 词性，如 n. adj.
    #[serde(default)]
    pub pos: String,
    /// 中文释义
    #[serde(default)]
    pub m: String,
    /// 书里标了 ★ 的常考词
    #[serde(default)]
    pub star: bool,
    /// 书里的页码
    #[serde(default)]
    pub pg: u32,
    #[serde(default)]
    pub ex: Vec<Ex>,
    /// 所属首字母分组（A-Z）。由 load_deck 在载入时打上，不写进 JSON。
    #[serde(skip)]
    pub g: String,
}

/// `"words:ability"` → `("words", "ability")`
pub fn split_key(key: &str) -> Option<(&str, &str)> {
    key.split_once(':')
}

/// 给一批词打上分组标记（load_deck 每读一个字母文件调一次）
pub fn tag_group(words: &mut [Word], group: &str) {
    for w in words.iter_mut() {
        w.g = group.to_string();
    }
}

/// 按 key 建索引，错题本和卡片渲染都从这查，避免线性扫
pub fn index_by_key<'a>(words: &'a [Word], deck: &str) -> std::collections::HashMap<String, &'a Word> {
    words.iter().map(|w| (w.key(deck), w)).collect()
}

impl Word {
    /// 稳定的唯一键，进度和错题本都用它
    pub fn key(&self, deck: &str) -> String {
        format!("{deck}:{}", self.w.to_lowercase())
    }

    pub fn first_example(&self) -> Option<&Ex> {
        self.ex.first()
    }
}

/// 一个首字母分组（A-Z）
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    pub key: String,
    pub count: u32,
    pub file: String,
    #[serde(default)]
    pub bytes: u32,
}

/// 一本词库
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Deck {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub short: String,
    pub count: u32,
    pub groups: Vec<Group>,
}

/// data/index.json
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DeckIndex {
    #[serde(default)]
    pub version: u32,
    pub decks: Vec<Deck>,
}

impl DeckIndex {
    pub fn deck(&self, id: &str) -> Option<&Deck> {
        self.decks.iter().find(|d| d.id == id)
    }
}
