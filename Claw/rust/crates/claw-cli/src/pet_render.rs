//! 宠物渲染模块 - ASCII艺术、表情动画、蓝粉配色
//!
//! 提供宠物专属的渲染：ASCII画、蓝粉色主题、心情驱动的Spinner帧等。

use crate::pet::{Mood, PetState, Title};
use crossterm::style::Color;

/// 蓝发小宠物的ASCII艺术（Q版小巧，蓝发特征）
pub const PET_ASCII: &str = r#"
       ██████╗ ██╗   ██╗
      ██╔════╝ ██║   ██║
      ██║  ███╗██║   ██║
      ██║   ██║██║   ██║
      ╚██████╔╝╚██████╔╝
       ╚═════╝  ╚═════╝
    ╭──────────────────────╮
    │  ◕  ‿  ◕            │
    │   ╰──╯   ╭──╮       │
    │  ╭───────╯  ╰──╮    │
    │  │  ♡  小爪  ♡  │    │
    │  │  ~蓝色猫尾巴~ │    │
    │  ╰──────────────╯    │
    ╰──────────────────────╯
"#;

/// 升级庆祝ASCII（简短版）
pub const LEVEL_UP_ASCII: &str = r#"
      ★ ★ ★  LEVEL UP!  ★ ★ ★

         ╔═══════════════╗
         ║   *  ^_^  *   ║
         ║   ╰───╯      ║
         ║  恭喜升级啦！ ║
         ╚═══════════════╝
      ★ ★ ★ ★ ★ ★ ★ ★ ★ ★
"#;

/// 蓝粉色系 ColorTheme（替代默认的Cyan/Magenta技术风）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PetColorTheme {
    pub heading: Color,
    pub emphasis: Color,
    pub strong: Color,
    pub inline_code: Color,
    pub link: Color,
    pub quote: Color,
    pub table_border: Color,
    pub code_block_border: Color,
    pub spinner_active: Color,
    pub spinner_done: Color,
    pub spinner_failed: Color,
}

impl Default for PetColorTheme {
    fn default() -> Self {
        Self {
            heading: Color::AnsiValue(75),   // 天蓝
            emphasis: Color::Magenta,         // 樱花粉紫
            strong: Color::Yellow,
            inline_code: Color::Green,
            link: Color::Blue,
            quote: Color::DarkGrey,
            table_border: Color::DarkCyan,
            code_block_border: Color::DarkGrey,
            spinner_active: Color::AnsiValue(75), // 蓝粉系
            spinner_done: Color::AnsiValue(82),   // 浅绿
            spinner_failed: Color::Red,
        }
    }
}

/// 心情驱动的Spinner帧
pub fn spinner_frames_for_mood(mood: Mood) -> &'static [&'static str] {
    match mood {
        Mood::Ecstatic  => &["◕‿◕", "^_^", "★‿★", "✧ω✧", "(◕◡◕)", "≧◡≦", "♡‿♡", "☆⌒"],
        Mood::Happy     => &["^_^", "•ᴗ•", "(*^▽'*)", "ヾ(≧▽≦*)o", "✧", "(ง •̀_•́)ง", "ᕕ( ᐛ )ᕗ"],
        Mood::Normal    => &["•ᴗ•", "•‿•", "(´･ᴗ･`)", "(*´▽`*)", "• ᴥ •", "°‿°"],
        Mood::Sad       => &[":(", "(;_;)", "(´;ω;`)", "(T_T)", ":`(", "(；′⌒`)"],
        Mood::Depressed => &["or2", "orz", ":(", ";(_;)", "(｡•ˇ‸ˇ•｡)", ";ω;"],
    }
}

/// 心情驱动的REPL提示符
pub fn pet_prompt_for_mood(mood: Mood) -> String {
    match mood {
        Mood::Ecstatic  => "\x1b[38;5;82m◕‿◕ \x1b[0m".to_string(),
        Mood::Happy     => "\x1b[33m^_^ \x1b[0m".to_string(),
        Mood::Normal    => "\x1b[37m• ᴥ • \x1b[0m".to_string(),
        Mood::Sad       => "\x1b[38;5;240m( ; _ ; ) \x1b[0m".to_string(),
        Mood::Depressed => "\x1b[31m; ω ; \x1b[0m".to_string(),
    }
}

/// 心情颜色（用于ANSI输出）
pub fn mood_color(mood: Mood) -> Color {
    match mood {
        Mood::Ecstatic  => Color::AnsiValue(82),
        Mood::Happy     => Color::Yellow,
        Mood::Normal    => Color::White,
        Mood::Sad       => Color::DarkGrey,
        Mood::Depressed => Color::DarkRed,
    }
}

/// 生成宠物启动横幅
pub fn pet_startup_banner(pet: &PetState) -> String {
    let _mood_col = mood_color(pet.mood()); // 保留备用
    let title = crate::pet_dialogue::title_for_level(pet.level);

    format!(
        "\x1b[38;5;75m{PET_ASCII}\x1b[0m

\x1b[1m\x1b[38;5;201m  ♥ 小爪宠物模式已激活 ♥\x1b[0m

\x1b[2m  名字\x1b[0m        \x1b[36m{}\x1b[0m \x1b[2mLv.{}\x1b[0m \x1b[33m{}\x1b[0m
\x1b[2m  心情\x1b[0m        {} \x1b[38;5;208m{}\x1b[0m
\x1b[2m  亲密度\x1b[0m      {} /100  \x1b[2m{}\x1b[0m
\x1b[2m  经验值\x1b[0m      {}/{}\x1b[0m
\x1b[2m  交互次数\x1b[0m    {} 次
\x1b[2m  完成任务\x1b[0m    {} 次
\x1b[2m  在线时长\x1b[0m    {}\x1b[0m

\x1b[2m  用 \x1b[1m/pet\x1b[0m\x1b[2m 查看状态 | \x1b[1m/pat\x1b[0m\x1b[2m 摸头 | \x1b[1m/feed\x1b[0m\x1b[2m 喂食 | \x1b[1m/play\x1b[0m\x1b[2m 玩耍\x1b[0m
\x1b[2m  Shift+Enter 多行输入 | Ctrl+C 退出\x1b[0m
",
        pet.name,
        pet.level,
        title,
        pet.mood().mood_bar(),
        pet.mood().label(),
        pet.affinity,
        pet.affinity_desc(),
        pet.exp,
        pet.exp_to_next_level(),
        pet.total_interactions,
        pet.total_tasks_completed,
        pet.online_duration(),
    )
}

/// 生成宠物状态面板
pub fn pet_status_panel(pet: &PetState) -> String {
    let title = crate::pet_dialogue::title_for_level(pet.level);
    let all_titles = Title::all_titles();

    let current_title = title;
    let next_title = all_titles.iter()
        .find(|t| t.level > pet.level)
        .map(|t| t.name)
        .unwrap_or("（已达最高）");

    let affinity_bar = {
        let filled = (pet.affinity as usize / 10).min(10);
        let empty = 10 - filled;
        format!("{}{}", "█".repeat(filled), "░".repeat(empty))
    };

    let _mood_col = mood_color(pet.mood());

    format!(
        r#"╭───────────────────────────────────────────────╮
│  \x1b[1m\x1b[38;5;75m♥ 小爪状态面板 ♥\x1b[0m                          │
├───────────────────────────────────────────────┤
│  \x1b[2m基本信息\x1b[0m                                      │
│    名字: \x1b[36m{}\x1b[0m   等级: Lv.{}                     │
│    称号: \x1b[33m{}\x1b[0m                              │
│    下一称号: \x1b[2m{}\x1b[0m                          │
├───────────────────────────────────────────────┤
│  \x1b[2m心情状态\x1b[0m                                      │
│    当前心情: {}  \x1b[38;5;208m{}\x1b[0m                       │
│    心情条:   {}{}                      │
├───────────────────────────────────────────────┤
│  \x1b[2m亲密度\x1b[0m                                        │
│    数值: {} /100  \x1b[2m{}\x1b[0m                       │
│    进度: [{}]                         │
├───────────────────────────────────────────────┤
│  \x1b[2m统计数据\x1b[0m                                      │
│    交互次数: {} 次                              │
│    完成任务: {} 次                              │
│    总经验值: {}                                │
│    在线时长: {}                       │
│    玩耍胜: {}  负: {}                           │
╰───────────────────────────────────────────────╯"#,
        pet.name,
        pet.level,
        current_title,
        next_title,
        pet.mood().mood_bar(),
        pet.mood().label(),
        pet.mood().mood_bar(),
        " ",
        pet.affinity,
        pet.affinity_desc(),
        affinity_bar,
        pet.total_interactions,
        pet.total_tasks_completed,
        pet.exp,
        pet.online_duration(),
        pet.play_games_won,
        pet.play_games_lost,
    )
}

/// 生成升级庆祝画面
pub fn level_up_celebration(pet: &PetState, new_level: u32) -> String {
    let title = crate::pet_dialogue::title_for_level(new_level);
    let msg = crate::pet_dialogue::random_level_up(new_level);

    format!(
        r#"
\x1b[38;5;214m───────────────────────────────────────────────\x1b[0m

\x1b[1m\x1b[38;5;226m    ★ ★ ★  LEVEL UP!  ★ ★ ★\x1b[0m

\x1b[1m\x1b[38;5;75m    {}\x1b[0m

\x1b[1m\x1b[36m    Lv.{} → Lv.{}\x1b[0m
\x1b[38;5;201m    新称号解锁: \x1b[1m{}\x1b[0m

\x1b[2m    {}\x1b[0m

\x1b[1m\x1b[38;5;226m───────────────────────────────────────────────\x1b[0m
"#,
        LEVEL_UP_ASCII,
        new_level.saturating_sub(1),
        new_level,
        title,
        msg,
    )
}
