//! 宠物台词库 - 各种场景的随机台词集合
//!
//! 包含欢迎、完成、出错、空闲、摸头、喂食、升级等全场景台词。

use crate::pet::Mood;
use rand::seq::SliceRandom;
use rand::thread_rng;

/// 获取随机欢迎台词
pub fn random_greeting(_pet_name: &str, _level: u32, affinity: u8) -> &'static str {
    let rng = &mut thread_rng();
    let greetings = if affinity >= 80 {
        [
            "主人主人~小爪回来了！今天也好想见你呀！  (≧◡≦)",
            "呜哇！是主人！让我蹭蹭蹭~  ♡九(๑´ᵕ`)۶♡",
            "主人好！小爪等你好久了！今天也要一起加油哦~  ✧⋆﹡♡°",
            "主人主人！这边这边！小爪已经在工作区等着啦！  (ง •̀_•́)ง",
        ]
    } else if affinity >= 50 {
        [
            "欢迎回来主人~今天也要写代码吗？小爪准备好了！  (*´▽`*)",
            "嗨！小爪上线啦~有什么需要帮忙的吗？  (｡•̀ᴗ-)✧",
            "主人好！今天也要一起消灭BUG吗？嘿嘿~  (๑•̀ㅂ•́)و✧",
            "哈喽~小爪今天状态超好！随时待命！  ヾ(≧▽≦*)o",
        ]
    } else {
        [
            "你好，我是小爪~请多指教！  (｡・ω・｡)",
            "嘿~我是小爪，有什么可以帮你的吗？  •ᴗ•",
            "欢迎！我会努力成为你最好的搭档的！  (ง •̀_•́)ง",
            "你好呀~我是小爪，请多多关照！  (｡･ω･｡)",
        ]
    };
    greetings.choose(rng).copied().unwrap_or(greetings[0])
}

/// 获取随机任务完成台词
pub fn random_completion(affinity: u8) -> &'static str {
    let rng = &mut thread_rng();
    if affinity >= 80 {
        let msgs = [
            "嘿嘿，做完了！快夸我快夸我~  (≧◡≦)",
            "太棒了！主人你看小爪厉不厉害！快夸我！  ★☆★",
            "完成啦！主人最棒了！小爪也超棒的！  ٩(๑´ᵕ`)۶",
            "呜呼！任务完成！主人快表扬小爪~  ♪(´▽｀)♪",
        ];
        msgs.choose(rng).copied().unwrap_or(msgs[0])
    } else if affinity >= 50 {
        let msgs = [
            "搞定啦！还不错吧~  (๑•̀ㅂ•́)و✧",
            "完成了！有什么其他需要吗？  •ᴗ•",
            "好嘞！这种事情交给小爪就对了~  (ง •̀_•́)ง",
            "完成！感觉今天效率不错呢~  (*´▽`*)",
        ];
        msgs.choose(rng).copied().unwrap_or(msgs[0])
    } else {
        let msgs = [
            "好了。",
            "完成了。",
            "搞定。",
            "嗯...完成了。",
        ];
        msgs.choose(rng).copied().unwrap_or(msgs[0])
    }
}

/// 获取随机出错台词
pub fn random_error(affinity: u8) -> &'static str {
    let rng = &mut thread_rng();
    if affinity >= 60 {
        let msgs = [
            "呜...对不起主人，我下次一定努力...  (T_T)",
            "啊啊啊失败了！小爪好难过...对不起...  orz",
            "呜呜...主人不要生气嘛...小爪会加油的...  (´;ω;`)",
            "对不起...出了点问题...小爪马上去查！  (；′⌒`)",
        ];
        msgs.choose(rng).copied().unwrap_or(msgs[0])
    } else {
        let msgs = [
            "出错了...抱歉。",
            "有个问题，我会继续尝试的。",
            "这里好像有问题。",
            "失败了呢...不好意思。",
        ];
        msgs.choose(rng).copied().unwrap_or(msgs[0])
    }
}

/// 获取随机空闲台词
pub fn random_idle(idle_turns: u64) -> &'static str {
    let rng = &mut thread_rng();
    match idle_turns {
        1..=2 => {
            let msgs = [
                "（小爪在旁边坐着，轻轻晃了晃尾巴）",
                "（小爪歪头看着你）主人？在想什么呢~？",
                "主人好像没在说话了...小爪在旁边陪着你哦  (´･ω･`)",
            ];
            msgs.choose(rng).copied().unwrap_or(msgs[0])
        },
        3..=5 => {
            let msgs = [
                "主人~~主人~~还在吗~~？小爪有点无聊...  (´;ω;`)",
                "呜...主人是不是不要小爪了...  (;_;)",
                "小爪好寂寞呀...陪我玩一下嘛...  ٩(๑´ᵕ`)۶",
            ];
            msgs.choose(rng).copied().unwrap_or(msgs[0])
        },
        _ => {
            let msgs = [
                "哼...都不理我...我不想干了...  (｡•ˇ‸ˇ•｡)",
                "（小爪蜷成一团）既然没人理我...我就睡了...zzZ",
                "呜...好无聊...再不理我我就罢工！",
            ];
            msgs.choose(rng).copied().unwrap_or(msgs[0])
        },
    }
}

/// 获取升级台词
pub fn random_level_up(new_level: u32) -> &'static str {
    let rng = &mut thread_rng();
    let msgs = match new_level {
        2..=4 => [
            "升了一级！嘿嘿，小爪变强了一点点！  (*^▽^*)",
            "升级啦！主人你看小爪是不是更厉害了！  ヾ(≧▽≦*)o",
        ],
        5..=9 => [
            "哇！小爪升级了！感觉身体充满了力量！  ★☆★",
            "晋升见习助手啦！小爪会更加努力的！  ✧⋆﹡♡°",
        ],
        10..=19 => [
            "太棒了！小爪变成资深搭档了！  ★★★★★",
            "呜呜...好感动！主人谢谢你...小爪会继续加油的！  (≧◡≦)",
        ],
        20..=49 => [
            "全能小帮手达成！小爪已经离不开主人了！  ♡九(๑´ᵕ`)۶♡",
            "超级小精灵！主人最棒了！小爪最爱你了！  ★‿★",
        ],
        50 => [
            "主人主人！！完全体达成！！这是奇迹！！  ✨✨✨",
            "呜呜呜呜呜...完全体了...主人谢谢你一路陪伴...  (T▽T)",
        ],
        _ => [
            "升级了！小爪又变强了！  ✧⋆﹡♡°",
            "嘿嘿，经验值到手！  (๑•̀ㅂ•́)و✧",
        ],
    };
    msgs.choose(rng).copied().unwrap_or(msgs[0])
}

/// 根据等级获取称号
#[allow(dead_code)]
pub fn title_for_level(level: u32) -> &'static str {
    match level {
        0  => "小爪子",
        1  => "小爪子",
        2  => "初出茅庐",
        3  => "好奇宝宝",
        4  => "勤快小跟班",
        5..=9  => "见习助手",
        10..=14 => "资深搭档",
        15..=19 => "小智多星",
        20..=29 => "全能小帮手",
        30..=39 => "超级小精灵",
        40..=49 => "传奇小助手",
        50.. => "完全体",
    }
}
