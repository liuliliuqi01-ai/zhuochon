//! 动画状态机
//!
//! 管理宠物的 10 种动画状态，支持一次性动画阻断逻辑，
//! 并提供 idle 帧集合保底（确保 current_frames() 永不返回空切片）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 帧信息（与前端 FrameInfo 对应）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameInfo {
    pub path: String,     // 相对于 temp_dir 的路径
    pub duration: u32,    // 帧时长 ms
}

/// 动画状态枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimState {
    Idle,
    IdleHappy,
    Walk,
    Think,
    TouchHead,
    TouchBody,
    Eat,
    Sleep,
    LevelUp,
    Chat,
}

impl AnimState {
    /// 对应的帧集合 key（与 VPet 素材目录名对应）
    pub fn anim_key(&self) -> &'static str {
        match self {
            AnimState::Idle      => "idle",
            AnimState::IdleHappy => "idle_happy",
            AnimState::Walk      => "walk",
            AnimState::Think     => "think",
            AnimState::TouchHead => "touch_head",
            AnimState::TouchBody => "touch_body",
            AnimState::Eat       => "eat",
            AnimState::Sleep     => "sleep",
            AnimState::LevelUp   => "levelup",
            AnimState::Chat      => "chat",
        }
    }

    /// 是否为一次性动画（播完后自动回 Idle）
    pub fn is_one_shot(&self) -> bool {
        matches!(
            self,
            AnimState::TouchHead | AnimState::TouchBody | AnimState::Eat | AnimState::LevelUp
        )
    }
}

/// 动画状态转换结果
#[derive(Debug, Clone)]
pub struct AnimTransition {
    pub from: AnimState,
    pub to: AnimState,
    pub frames: Vec<FrameInfo>,
}

/// 动画控制器
pub struct AnimationController {
    pub current: AnimState,
    frames: HashMap<String, Vec<FrameInfo>>,
    pub loop_count: u32,
}

impl AnimationController {
    /// 创建控制器，frames 必须至少包含 "idle" 键
    pub fn new(frames: HashMap<String, Vec<FrameInfo>>) -> Self {
        Self {
            current: AnimState::Idle,
            frames,
            loop_count: 0,
        }
    }

    /// 状态转换
    ///
    /// 若当前正在播放一次性动画且目标不是 Idle，则阻断转换（等待当前动画完成）。
    pub fn transition(&mut self, new_state: AnimState) -> AnimTransition {
        // 一次性动画阻断：当前是一次性动画且目标不是 Idle，保持当前状态
        if self.current.is_one_shot() && new_state != AnimState::Idle {
            return AnimTransition {
                from: self.current,
                to: self.current,
                frames: self.current_frames().to_vec(),
            };
        }

        let old_state = self.current;
        self.current = new_state;
        self.loop_count = 0;

        AnimTransition {
            from: old_state,
            to: new_state,
            frames: self.current_frames().to_vec(),
        }
    }

    /// 当前动画帧集合（idle 保底，永不返回空切片）
    pub fn current_frames(&self) -> &[FrameInfo] {
        let key = self.current.anim_key();
        if let Some(frames) = self.frames.get(key) {
            if !frames.is_empty() {
                return frames;
            }
        }
        // 保底：回退到 idle
        if let Some(idle) = self.frames.get("idle") {
            if !idle.is_empty() {
                return idle;
            }
        }
        // 极端情况：返回空切片（调用方应确保 idle 存在）
        &[]
    }

    /// 当前动画 key
    pub fn anim_key(&self) -> &str {
        self.current.anim_key()
    }
}

// ============================================================
// 单元测试
// ============================================================
#[cfg(test)]
mod tests {
    use super::*;

    fn make_frames() -> HashMap<String, Vec<FrameInfo>> {
        let mut m = HashMap::new();
        m.insert("idle".to_string(), vec![
            FrameInfo { path: "idle/0.png".to_string(), duration: 100 },
            FrameInfo { path: "idle/1.png".to_string(), duration: 100 },
        ]);
        m.insert("touch_head".to_string(), vec![
            FrameInfo { path: "touch_head/0.png".to_string(), duration: 150 },
        ]);
        m.insert("eat".to_string(), vec![
            FrameInfo { path: "eat/0.png".to_string(), duration: 200 },
        ]);
        m
    }

    #[test]
    fn test_initial_state_is_idle() {
        let ctrl = AnimationController::new(make_frames());
        assert_eq!(ctrl.current, AnimState::Idle);
    }

    #[test]
    fn test_transition_to_touch_head() {
        let mut ctrl = AnimationController::new(make_frames());
        let t = ctrl.transition(AnimState::TouchHead);
        assert_eq!(t.from, AnimState::Idle);
        assert_eq!(t.to, AnimState::TouchHead);
        assert!(!t.frames.is_empty());
    }

    #[test]
    fn test_one_shot_blocks_other_transitions() {
        let mut ctrl = AnimationController::new(make_frames());
        ctrl.transition(AnimState::TouchHead);
        // 当前是一次性动画，尝试切换到 Eat 应被阻断
        let t = ctrl.transition(AnimState::Eat);
        assert_eq!(t.to, AnimState::TouchHead); // 保持不变
        assert_eq!(ctrl.current, AnimState::TouchHead);
    }

    #[test]
    fn test_one_shot_allows_idle_transition() {
        let mut ctrl = AnimationController::new(make_frames());
        ctrl.transition(AnimState::TouchHead);
        // 一次性动画可以被 Idle 打断（动画完成回调）
        let t = ctrl.transition(AnimState::Idle);
        assert_eq!(t.to, AnimState::Idle);
        assert_eq!(ctrl.current, AnimState::Idle);
    }

    #[test]
    fn test_current_frames_never_empty_with_idle_fallback() {
        let mut frames = HashMap::new();
        frames.insert("idle".to_string(), vec![
            FrameInfo { path: "idle/0.png".to_string(), duration: 100 },
        ]);
        // 没有 touch_head 帧，应回退到 idle
        let mut ctrl = AnimationController::new(frames);
        ctrl.current = AnimState::TouchHead;
        let f = ctrl.current_frames();
        assert!(!f.is_empty());
        assert_eq!(f[0].path, "idle/0.png");
    }

    #[test]
    fn test_anim_key_matches_state() {
        let ctrl = AnimationController::new(make_frames());
        assert_eq!(ctrl.anim_key(), "idle");
    }
}
