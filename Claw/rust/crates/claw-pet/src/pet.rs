//! 宠物核心状态模块 - 小爪（XiaoZhao）
//!
//! 包含心情系统、亲密度、成长等级、情感交互等全部宠物逻辑。

use rand::seq::SliceRandom;
use rand::thread_rng;
use serde::{Serialize, Deserialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 宠物心情等级
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Ecstatic  = 2,  // 超开心 ✨
    Happy     = 1,  // 开心 ^_^
    Normal    = 0,  // 普通 •_•
    Sad       = -1, // 有点低落 :(
    Depressed = -2, // 难过 orz
}

impl Mood {
    pub fn from_value(v: i8) -> Self {
        match v.clamp(-2, 2) {
            2 => Mood::Ecstatic,
            1 => Mood::Happy,
            0 => Mood::Normal,
            -1 => Mood::Sad,
            _ => Mood::Depressed,
        }
    }

    pub fn value(&self) -> i8 {
        *self as i8
    }

    pub fn label(&self) -> &'static str {
        match self {
            Mood::Ecstatic  => "超开心 ✨",
            Mood::Happy     => "开心 ^_^",
            Mood::Normal    => "普通 •_•",
            Mood::Sad       => "有点低落 :(",
            Mood::Depressed => "难过 orz",
        }
    }

    /// 心情条可视化（5格）
    pub fn mood_bar(&self) -> String {
        let filled = (self.value() + 2) as usize; // 0-4
        let empty = 5 - filled;
        format!("[{}{}]", "█".repeat(filled), "░".repeat(empty))
    }
}

/// 称号系统
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    pub level: u32,
    pub name: &'static str,
}

impl Title {
    pub fn for_level(level: u32) -> &'static str {
        match level {
            1  => "小爪子",
            2  => "初出茅庐",
            3  => "好奇宝宝",
            4  => "勤快小跟班",
            5  => "见习助手",
            6  => "得力小秘书",
            7  => "靠谱搭档",
            8  => "小机灵鬼",
            9  => "资深小助手",
            10 => "资深搭档",
            15 => "小智多星",
            20 => "全能小帮手",
            30 => "超级小精灵",
            40 => "传奇小助手",
            50 => "完全体",
            _ if level < 5  => "小爪子",
            _ if level < 10 => "资深搭档",
            _ if level < 20 => "小智多星",
            _ if level < 30 => "超级小精灵",
            _ if level < 50 => "传奇小助手",
            _ => "完全体",
        }
    }

    pub fn all_titles() -> Vec<Title> {
        vec![
            Title { level: 1,  name: "小爪子" },
            Title { level: 5,  name: "见习助手" },
            Title { level: 10, name: "资深搭档" },
            Title { level: 15, name: "小智多星" },
            Title { level: 20, name: "全能小帮手" },
            Title { level: 30, name: "超级小精灵" },
            Title { level: 40, name: "传奇小助手" },
            Title { level: 50, name: "完全体" },
        ]
    }
}

/// 宠物状态核心结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetState {
    pub name: String,
    pub mood_value: i8,          // -2 到 +2 精确值
    pub affinity: u8,             // 0-100 亲密度
    pub level: u32,
    pub exp: u64,
    pub total_interactions: u64,
    pub total_tasks_completed: u64,
    pub idle_turns: u64,          // 空闲回合数（触发心情衰减）
    pub created_at: u64,          // Unix timestamp
    pub last_interaction: u64,    // Unix timestamp
    pub play_games_won: u64,
    pub play_games_lost: u64,
}

impl Default for PetState {
    fn default() -> Self {
        Self::new("小爪".to_string())
    }
}

impl PetState {
    pub fn new(name: String) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Self {
            name,
            mood_value: 0,
            affinity: 50,
            level: 1,
            exp: 0,
            total_interactions: 0,
            total_tasks_completed: 0,
            idle_turns: 0,
            created_at: now,
            last_interaction: now,
            play_games_won: 0,
            play_games_lost: 0,
        }
    }

    pub fn mood(&self) -> Mood {
        Mood::from_value(self.mood_value)
    }

    /// 心情提示符（REPL提示符随心情变化）
    pub fn prompt_string(&self) -> &'static str {
        match self.mood() {
            Mood::Ecstatic  => "◕‿◕ ",
            Mood::Happy     => "^_^ ",
            Mood::Normal    => "• ᴥ • ",
            Mood::Sad       => "( ; _ ; ) ",
            Mood::Depressed => "; ω ; ",
        }
    }

    /// 加载或创建宠物状态
    pub fn load_or_create() -> Self {
        let path = Self::state_file_path();
        if path.exists() {
            if let Ok(contents) = fs::read_to_string(&path) {
                if let Ok(state) = serde_json::from_str::<PetState>(&contents) {
                    return state;
                }
            }
        }
        Self::default()
    }

    /// 保存宠物状态到磁盘
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::state_file_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)
    }

    fn state_file_path() -> PathBuf {
        dirs::claw_dir().unwrap_or_else(|| PathBuf::from(".")).join("pet_state.json")
    }

    /// 增加经验值，返回是否升级
    pub fn add_exp(&mut self, amount: u64) -> Option<u32> {
        self.exp += amount;
        let old_level = self.level;
        self.level = Self::exp_to_level(self.exp);
        if self.level > old_level {
            self.adjust_mood(1);
            Some(self.level)
        } else {
            None
        }
    }

    /// 经验值到等级的换算
    fn exp_to_level(exp: u64) -> u32 {
        // 1级:0  2级:100  3级:300  4级:600  5级:1000 ...
        // L_n = n*(n-1)/2 * 100, 解方程得 n = floor((1 + sqrt(1+8e/100)) / 2)
        if exp == 0 { return 1; }
        let exp = exp as f64;
        ((1.0 + (1.0 + 8.0 * exp / 100.0).sqrt()) / 2.0).floor() as u32
    }

    /// 距离下一级所需经验
    pub fn exp_to_next_level(&self) -> u64 {
        let next = ((self.level + 1) * self.level / 2 * 100) as u64;
        let current = (self.level * (self.level - 1) / 2 * 100) as u64;
        next.saturating_sub(current)
    }

    /// 调整心情值（限制在-2到+2）
    pub fn adjust_mood(&mut self, delta: i8) {
        self.mood_value = (self.mood_value + delta).clamp(-2, 2);
    }

    /// 空闲回合心情衰减
    pub fn decay_mood(&mut self) {
        self.idle_turns += 1;
        if self.idle_turns > 3 && self.mood_value > -2 {
            self.mood_value -= 1;
            self.idle_turns = 0;
        }
    }

    /// 记录一次交互
    pub fn on_interaction(&mut self) {
        self.total_interactions += 1;
        self.idle_turns = 0;
        self.last_interaction = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // 正常交互加少量亲密度
        self.affinity = (self.affinity + 1).min(100);
    }

    /// 任务完成
    pub fn on_task_complete(&mut self, exp_amount: u64) {
        self.total_tasks_completed += 1;
        self.adjust_mood(1);
        self.on_interaction();
        // 亲密度也会提升
        self.affinity = (self.affinity + 2).min(100);
    }

    /// 任务出错
    pub fn on_error(&mut self) {
        self.adjust_mood(-1);
    }

    /// 简单情感分析（从用户输入中识别正负情感关键词）
    pub fn analyze_sentiment(&self, text: &str) -> Option<i8> {
        let lower = text.to_lowercase();
        let positive = ["好", "棒", "厉害", "喜欢", "赞", "优秀", "牛", "顶", "强",
                        "good", "great", "nice", "love", "perfect", "excellent", "thank"];
        let negative = ["笨", "烂", "烦", "滚", "差", "无语", "讨厌",
                        "bad", "stupid", "hate", "terrible", "awful"];

        let pos_count = positive.iter().filter(|w| lower.contains(*w)).count();
        let neg_count = negative.iter().filter(|w| lower.contains(*w)).count();

        if pos_count > neg_count { Some(1) }
        else if neg_count > pos_count { Some(-1) }
        else { None }
    }

    /// 摸头互动
    pub fn pat(&mut self) -> PatResponse {
        self.affinity = (self.affinity + 3).min(100);
        self.adjust_mood(1);
        let lines = [
            "嘿嘿，主人摸摸头好舒服呀~  (*^▽^*)".to_string(),
            "呀呼~被摸头了！再来再来~  ヾ(≧▽≦*)o".to_string(),
            "嘿嘿嘿...好开心...  (≧◡≦)".to_string(),
            "主人的手好温暖...小爪要融化了... ♡".to_string(),
            "呜哇！突然摸头会害羞的啦！  (*/ω＼*)".to_string(),
        ];
        PatResponse {
            message: lines.choose(&mut thread_rng()).unwrap().clone(),
            mood_delta: 1,
            affinity_delta: 3,
            title_unlocked: None,
        }
    }

    /// 喂食互动
    pub fn feed(&mut self, food: &str) -> FeedResponse {
        self.affinity = (self.affinity + 2).min(100);
        let lower = food.to_lowercase();
        let (message, mood_delta) = if lower.contains("鱼") || lower.contains("猫") {
            self.adjust_mood(2);
            ("哇！是小鱼干！最爱了！  〰(๑'▽'๑)〰".to_string(), 2)
        } else if lower.contains("肉") || lower.contains("鸡") {
            self.adjust_mood(1);
            ("好吃的！谢谢主人~  (๑´ڡ`๑)".to_string(), 1)
        } else if lower.contains("糖") || lower.contains("甜") {
            self.adjust_mood(1);
            ("甜甜的！小爪最喜欢甜食了~  (★ω★)".to_string(), 1)
        } else if lower.contains("草") || lower.contains("菜") {
            ("这个...有点健康呢...  (；′⌒`)".to_string(), 0)
        } else {
            self.adjust_mood(1);
            ("谢谢主人喂食！  (*´▽`*)".to_string(), 1)
        };
        FeedResponse {
            message,
            mood_delta,
            affinity_delta: 2,
            title_unlocked: None,
        }
    }

    /// 互动游戏（简化版：猜数字或猜拳）
    pub fn play(&mut self) -> PlayResponse {
        use rand::Rng;
        let mut rng = thread_rng();
        let game_type: u8 = rng.gen_range(0..2); // 0=猜数字, 1=猜拳
        
        if game_type == 0 {
            // 猜数字
            let secret: u8 = rng.gen_range(1..=20);
            let guess: u8 = rng.gen_range(1..=20); // 小爪自己猜（模拟）
            let won = secret == guess;
            let (narration, result) = if won {
                ("小爪想了一个1-20之间的数字...然后一次就猜中了！".to_string(),
                 format!("秘密是 {secret}，小爪猜了 {guess}！中了！"))
            } else {
                ("小爪想了一个1-20之间的数字...嗯...好像没猜中呢".to_string(),
                 format!("秘密是 {secret}，小爪猜了 {guess}，差了 {}", (secret as i8 - guess as i8).abs()))
            };
            
            self.affinity = (self.affinity + 1).min(100);
            if won { self.play_games_won += 1; self.adjust_mood(1); }
            else { self.play_games_lost += 1; }
            
            PlayResponse {
                game_name: "猜数字".to_string(),
                narration,
                result_text: result,
                won,
                exp_gain: if won { 50 } else { 10 },
            }
        } else {
            // 猜拳
            let choices = ["石头", "布", "剪刀"];
            let pet_idx: u8 = rng.gen_range(0..3);
            let user_idx: u8 = rng.gen_range(0..3);
            let result = (3 + user_idx as i8 - pet_idx as i8) % 3;
            
            let won = result == 1; // user wins when result == 1
            
            self.affinity = (self.affinity + 1).min(100);
            if won { self.play_games_lost += 1; }
            else if result == 2 { self.play_games_won += 1; self.adjust_mood(1); }
            else { /* tie */ }
            
            PlayResponse {
                game_name: "猜拳".to_string(),
                narration: format!("小爪出了{}，你出了{}", choices[pet_idx as usize], choices[user_idx as usize]),
                result_text: if result == 0 { "平局！".to_string() }
                             else if won { "你赢了！".to_string() }
                             else { "小爪赢了！嘿嘿~".to_string() },
                won: result == 2, // pet wins
                exp_gain: if result == 2 { 30 } else if result == 0 { 15 } else { 5 },
            }
        }
    }

    /// 获取当前称号
    pub fn current_title(&self) -> Title {
        Title {
            level: self.level,
            name: Title::for_level(self.level),
        }
    }

    /// 记录交互的别名（供app.rs调用）
    #[allow(dead_code)]
    pub fn record_interaction(&mut self) {
        self.on_interaction();
    }

    /// 关系描述
    pub fn affinity_desc(&self) -> &'static str {
        match self.affinity {
            0..=20   => "有点生疏",
            21..=40  => "普通朋友",
            41..=60  => "好朋友",
            61..=80  => "很亲近",
            81..=100 => "最最喜欢主人了！",
            _ => "好朋友",
        }
    }

    /// 在线时长（秒）
    pub fn online_seconds(&self) -> u64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        now.saturating_sub(self.created_at)
    }

    /// 在线时长格式化
    pub fn online_duration(&self) -> String {
        let secs = self.online_seconds();
        let hours = secs / 3600;
        let mins = (secs % 3600) / 60;
        let secs = secs % 60;
        if hours > 0 {
            format!("{}小时{}分{}秒", hours, mins, secs)
        } else if mins > 0 {
            format!("{}分{}秒", mins, secs)
        } else {
            format!("{}秒", secs)
        }
    }
}

// ============================================================
// 互动响应结构
// ============================================================

#[derive(serde::Serialize)]
pub struct PatResponse {
    pub message: String,
    pub mood_delta: i8,
    pub affinity_delta: u8,
    #[allow(dead_code)]
    pub title_unlocked: Option<String>,
}

#[derive(serde::Serialize)]
pub struct FeedResponse {
    pub message: String,
    pub mood_delta: i8,
    pub affinity_delta: u8,
    #[allow(dead_code)]
    pub title_unlocked: Option<String>,
}

#[derive(serde::Serialize)]
pub struct PlayResponse {
    pub game_name: String,
    pub narration: String,
    pub result_text: String,
    pub won: bool,
    pub exp_gain: u64,
}

/// 猜数字小游戏（简化互动）
#[derive(Debug)]
struct NumberGuessGame {
    secret: u8,
    attempts: u8,
}

#[derive(Debug)]
pub enum GameResult {
    Win(String),
    Lose(String),
    Tie(String),
    Invalid,
}

// ============================================================
// 辅助：获取 Claw 配置目录
// ============================================================
mod dirs {
    use std::path::PathBuf;

    pub fn claw_dir() -> Option<PathBuf> {
        std::env::var("CLAW_CONFIG_HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".claw"))
            })
            .or_else(|| {
                // Windows fallback
                std::env::var("USERPROFILE")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".claw"))
            })
            .or_else(|| {
                // dirs crate cross-platform fallback
                dirs::home_dir().map(|h| h.join(".claw"))
            })
    }
}

// ============================================================
// 单元测试
// ============================================================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mood_bar() {
        let pet = PetState::new("测试".to_string());
        // mood_value=0 → Normal
        assert_eq!(pet.mood(), Mood::Normal);
    }

    #[test]
    fn test_exp_to_level() {
        assert_eq!(PetState::exp_to_level(0), 1);
        assert_eq!(PetState::exp_to_level(100), 2);
        assert_eq!(PetState::exp_to_level(299), 2);
        assert_eq!(PetState::exp_to_level(300), 3);
        assert_eq!(PetState::exp_to_level(999), 4);
        assert_eq!(PetState::exp_to_level(1000), 5);
    }

    #[test]
    fn test_pet_mood_adjustment() {
        let mut pet = PetState::new("测试".to_string());
        pet.adjust_mood(2);
        assert_eq!(pet.mood(), Mood::Ecstatic);
        pet.adjust_mood(-5);
        assert_eq!(pet.mood(), Mood::Depressed);
    }

    #[test]
    fn test_add_exp_level_up() {
        let mut pet = PetState::new("测试".to_string());
        assert_eq!(pet.level, 1);
        let new_level = pet.add_exp(100); // 到2级
        assert!(new_level.is_some());
        assert_eq!(new_level.unwrap(), 2);
    }
}
