//! 好感度系统
//!
//! 基于累计 token 消耗驱动好感度经验增长，管理 30 级好感度体系。
//! 每 5 级一个称号段，共 6 段：好朋友→知己→挚友→羁绊→灵魂伴侣→命中注定

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 好感度称号段（每 5 级一段，共 6 段）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AffinityTier {
    GoodFriend, // 1-5  级：好朋友
    Confidant,  // 6-10 级：知己
    Bosom,      // 11-15级：挚友
    Trusted,    // 16-20级：羁绊
    SoulMate,   // 21-25级：灵魂伴侣
    Destined,   // 26-30级：命中注定
}

impl AffinityTier {
    pub fn title(&self) -> &'static str {
        match self {
            AffinityTier::GoodFriend => "好朋友",
            AffinityTier::Confidant  => "知己",
            AffinityTier::Bosom      => "挚友",
            AffinityTier::Trusted    => "羁绊",
            AffinityTier::SoulMate   => "灵魂伴侣",
            AffinityTier::Destined   => "命中注定",
        }
    }

    pub fn bubble_color(&self) -> &'static str {
        match self {
            AffinityTier::GoodFriend => "#E8F4FD",
            AffinityTier::Confidant  => "#FFF0F5",
            AffinityTier::Bosom      => "#FFF5E6",
            AffinityTier::Trusted    => "#E8F5E9",
            AffinityTier::SoulMate   => "#F5F0FF",
            AffinityTier::Destined   => "#FFF0F0",
        }
    }

    pub fn bubble_emoji(&self) -> &'static str {
        match self {
            AffinityTier::GoodFriend => "(｡•ᴗ-)",
            AffinityTier::Confidant  => "(≧◡≦)",
            AffinityTier::Bosom      => "♡(˘▽˘>ʃƪ)",
            AffinityTier::Trusted    => "(๑•̀ㅂ•́)و",
            AffinityTier::SoulMate   => "🌙✨",
            AffinityTier::Destined   => "(♡˘▽˘)",
        }
    }

    pub fn anim_variant(&self) -> &'static str {
        match self {
            AffinityTier::GoodFriend => "_friend",
            AffinityTier::Confidant  => "_confidant",
            AffinityTier::Bosom      => "_bosom",
            AffinityTier::Trusted    => "_trusted",
            AffinityTier::SoulMate   => "_soulmate",
            AffinityTier::Destined   => "_destined",
        }
    }

    /// 从等级推算称号段
    pub fn from_level(level: u8) -> Self {
        match (level.saturating_sub(1)) / 5 {
            0 => AffinityTier::GoodFriend,
            1 => AffinityTier::Confidant,
            2 => AffinityTier::Bosom,
            3 => AffinityTier::Trusted,
            4 => AffinityTier::SoulMate,
            _ => AffinityTier::Destined,
        }
    }
}

/// 好感度等级对应的完整表达风格
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffinityStyle {
    pub tier: AffinityTier,
    pub title: String,
    pub speech_tone: String,
    pub bubble_color: String,
    pub bubble_emoji: String,
    pub anim_variant: String,
}

/// 好感度核心状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffinitySystem {
    pub level: u8,                   // 1-30
    pub exp: u64,                    // 当前段内经验值
    pub total_exp: u64,              // 全局累计经验（单调递增）
    pub total_tokens_consumed: u64,  // 累计消耗 token 数（单调递增）
    pub last_updated: u64,           // Unix timestamp
}

impl Default for AffinitySystem {
    fn default() -> Self {
        Self {
            level: 1,
            exp: 0,
            total_exp: 0,
            total_tokens_consumed: 0,
            last_updated: now_secs(),
        }
    }
}

/// 每级升级所需经验阈值（分段曲线：前期快、后期慢但不暴涨）
const EXP_THRESHOLDS: [u64; 30] = [
    300,  300,  300,  300,  300,   // 1→2, 2→3, 3→4, 4→5, 5→6
    600,  600,  600,  600,  600,   // 6→7, ..., 10→11
    1200, 1200, 1200, 1200, 1200,  // 11→12, ..., 15→16
    2000, 2000, 2000, 2000, 2000,  // 16→17, ..., 20→21
    3000, 3000, 3000, 3000, 3000,  // 21→22, ..., 25→26
    4500, 4500, 4500, 4500, 4500,  // 26→27, ..., 30（满级）
];

/// 各称号段的 token 经验加成倍率
const TIER_MULTIPLIERS: [f64; 6] = [1.0, 1.5, 2.2, 3.2, 4.5, 6.0];

impl AffinitySystem {
    /// 加载或创建（从 ~/.claw/affinity_state.json）
    pub fn load_or_create() -> Self {
        let path = Self::state_file_path();
        if path.exists() {
            if let Ok(contents) = fs::read_to_string(&path) {
                if let Ok(state) = serde_json::from_str::<AffinitySystem>(&contents) {
                    return state;
                }
            }
        }
        Self::default()
    }

    /// 保存到磁盘
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::state_file_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)
    }

    /// 消耗 token 后调用，返回升级后的新等级（若升级）
    pub fn on_tokens_consumed(&mut self, tokens: u64) -> Option<u8> {
        // 1. 更新累计 token（单调递增）
        self.total_tokens_consumed = self.total_tokens_consumed.saturating_add(tokens);

        // 2. 计算经验增量（带称号段加成）
        let tier_idx = ((self.level.saturating_sub(1)) / 5).min(5) as usize;
        let multiplier = TIER_MULTIPLIERS[tier_idx];
        let exp_gain = (tokens as f64 * multiplier).floor() as u64;

        // 3. 更新全局累计经验（单调递增）
        self.total_exp = self.total_exp.saturating_add(exp_gain);

        // 4. 满级时仅累计不升级
        if self.level >= 30 {
            self.last_updated = now_secs();
            return None;
        }

        // 5. 累加当前段经验，处理升级
        self.exp = self.exp.saturating_add(exp_gain);
        let old_level = self.level;

        while self.level < 30 {
            let threshold = EXP_THRESHOLDS[(self.level - 1) as usize];
            if self.exp >= threshold {
                self.exp -= threshold;
                self.level += 1;
            } else {
                break;
            }
        }

        self.last_updated = now_secs();

        if self.level > old_level {
            Some(self.level)
        } else {
            None
        }
    }

    /// 当前称号段
    pub fn current_tier(&self) -> AffinityTier {
        AffinityTier::from_level(self.level)
    }

    /// 当前完整风格配置
    pub fn current_style(&self) -> AffinityStyle {
        let tier = self.current_tier();
        AffinityStyle {
            tier,
            title: tier.title().to_string(),
            speech_tone: self.speech_tone_for_level().to_string(),
            bubble_color: tier.bubble_color().to_string(),
            bubble_emoji: tier.bubble_emoji().to_string(),
            anim_variant: if self.level == 30 {
                "_destined_max".to_string()
            } else {
                tier.anim_variant().to_string()
            },
        }
    }

    /// 距下一级所需经验
    pub fn exp_to_next(&self) -> u64 {
        if self.level >= 30 {
            return 0;
        }
        let threshold = EXP_THRESHOLDS[(self.level - 1) as usize];
        threshold.saturating_sub(self.exp)
    }

    /// 经验进度百分比 [0.0, 1.0]
    pub fn progress(&self) -> f32 {
        if self.level >= 30 {
            return 1.0;
        }
        let threshold = EXP_THRESHOLDS[(self.level - 1) as usize] as f32;
        if threshold == 0.0 {
            return 1.0;
        }
        (self.exp as f32 / threshold).min(1.0)
    }

    /// 根据等级返回说话语气描述
    fn speech_tone_for_level(&self) -> &'static str {
        match self.level {
            1..=5   => "礼貌友好，偶尔俏皮，称呼「你」",
            6..=10  => "亲切自然，称呼「主人」，分享内心想法",
            11..=15 => "温柔亲密，大量使用爱称，语气软糯",
            16..=20 => "深度信任，称你为「我的人」，语气笃定",
            21..=25 => "心灵相通，语气如老友，充满默契",
            26..=29 => "深情专一，每句话都充满羁绊感",
            30      => "满级：深情温柔，充满仪式感，称你为「命中注定的人」",
            _       => "礼貌友好",
        }
    }

    fn state_file_path() -> PathBuf {
        claw_dir().join("affinity_state.json")
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn claw_dir() -> PathBuf {
    std::env::var("CLAW_CONFIG_HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".claw"))
        })
        .or_else(|| {
            std::env::var("USERPROFILE")
                .ok()
                .map(|h| PathBuf::from(h).join(".claw"))
        })
        .unwrap_or_else(|| PathBuf::from(".claw"))
}

// ============================================================
// 单元测试
// ============================================================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_level_is_1() {
        let a = AffinitySystem::default();
        assert_eq!(a.level, 1);
        assert_eq!(a.exp, 0);
        assert_eq!(a.total_tokens_consumed, 0);
    }

    #[test]
    fn test_tier_from_level() {
        assert_eq!(AffinityTier::from_level(1),  AffinityTier::GoodFriend);
        assert_eq!(AffinityTier::from_level(5),  AffinityTier::GoodFriend);
        assert_eq!(AffinityTier::from_level(6),  AffinityTier::Confidant);
        assert_eq!(AffinityTier::from_level(10), AffinityTier::Confidant);
        assert_eq!(AffinityTier::from_level(11), AffinityTier::Bosom);
        assert_eq!(AffinityTier::from_level(15), AffinityTier::Bosom);
        assert_eq!(AffinityTier::from_level(16), AffinityTier::Trusted);
        assert_eq!(AffinityTier::from_level(20), AffinityTier::Trusted);
        assert_eq!(AffinityTier::from_level(21), AffinityTier::SoulMate);
        assert_eq!(AffinityTier::from_level(25), AffinityTier::SoulMate);
        assert_eq!(AffinityTier::from_level(26), AffinityTier::Destined);
        assert_eq!(AffinityTier::from_level(30), AffinityTier::Destined);
    }

    #[test]
    fn test_level_up_on_tokens() {
        let mut a = AffinitySystem::default();
        // 需要 300 exp 升到 2 级，1 token = 1 exp (tier 0 multiplier = 1.0)
        let result = a.on_tokens_consumed(300);
        assert_eq!(result, Some(2));
        assert_eq!(a.level, 2);
    }

    #[test]
    fn test_level_monotonic() {
        let mut a = AffinitySystem::default();
        let mut prev = a.level;
        for _ in 0..100 {
            a.on_tokens_consumed(500);
            assert!(a.level >= prev);
            assert!(a.level <= 30);
            prev = a.level;
        }
    }

    #[test]
    fn test_total_tokens_monotonic() {
        let mut a = AffinitySystem::default();
        let mut prev = a.total_tokens_consumed;
        for i in 1..=10u64 {
            a.on_tokens_consumed(i * 100);
            assert!(a.total_tokens_consumed > prev);
            prev = a.total_tokens_consumed;
        }
    }

    #[test]
    fn test_max_level_locked() {
        let mut a = AffinitySystem {
            level: 30,
            exp: 0,
            total_exp: 0,
            total_tokens_consumed: 0,
            last_updated: 0,
        };
        let old_exp = a.exp;
        let result = a.on_tokens_consumed(100_000);
        assert_eq!(result, None);
        assert_eq!(a.level, 30);
        assert_eq!(a.exp, old_exp); // exp unchanged at max level
        assert!(a.total_tokens_consumed > 0);
    }

    #[test]
    fn test_progress_range() {
        let mut a = AffinitySystem::default();
        a.on_tokens_consumed(150); // half way to level 2
        let p = a.progress();
        assert!(p >= 0.0 && p <= 1.0);
    }

    #[test]
    fn test_exp_to_next_decreases_on_gain() {
        let mut a = AffinitySystem::default();
        let before = a.exp_to_next();
        a.on_tokens_consumed(100);
        let after = a.exp_to_next();
        assert!(after < before);
    }
}

#[cfg(all(test, feature = "proptest-tests"))]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn affinity_level_monotonic(
            tokens_seq in proptest::collection::vec(1u64..=10000u64, 1..=50)
        ) {
            let mut a = AffinitySystem::default();
            let mut prev_level = a.level;
            for tokens in tokens_seq {
                a.on_tokens_consumed(tokens);
                prop_assert!(a.level >= prev_level);
                prop_assert!(a.level <= 30);
                prev_level = a.level;
            }
        }

        #[test]
        fn total_tokens_strictly_monotonic(
            tokens_seq in proptest::collection::vec(1u64..=10000u64, 1..=50)
        ) {
            let mut a = AffinitySystem::default();
            let mut prev = a.total_tokens_consumed;
            for tokens in tokens_seq {
                a.on_tokens_consumed(tokens);
                prop_assert!(a.total_tokens_consumed > prev);
                prev = a.total_tokens_consumed;
            }
        }

        #[test]
        fn max_level_locked_prop(tokens in 1u64..=1_000_000u64) {
            let mut a = AffinitySystem { level: 30, exp: 0, total_exp: 0,
                                         total_tokens_consumed: 0, last_updated: 0 };
            let old_exp = a.exp;
            a.on_tokens_consumed(tokens);
            prop_assert_eq!(a.level, 30u8);
            prop_assert_eq!(a.exp, old_exp);
        }

        #[test]
        fn tier_matches_level(level in 1u8..=30u8) {
            let expected = match (level - 1) / 5 {
                0 => AffinityTier::GoodFriend,
                1 => AffinityTier::Confidant,
                2 => AffinityTier::Bosom,
                3 => AffinityTier::Trusted,
                4 => AffinityTier::SoulMate,
                _ => AffinityTier::Destined,
            };
            prop_assert_eq!(AffinityTier::from_level(level), expected);
        }
    }
}
