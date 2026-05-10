use std::io::{self, Write};
use std::path::PathBuf;

use crate::args::{OutputFormat, PermissionMode};
use crate::input::{LineEditor, ReadOutcome};
use crate::render::{Spinner, TerminalRenderer};
use crate::pet::{Mood, PetState};
use crate::pet_dialogue::{random_completion, random_greeting};
use crate::pet_render::{pet_prompt_for_mood, pet_startup_banner};
use runtime::{ConversationClient, ConversationMessage, RuntimeError, StreamEvent, UsageSummary};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionConfig {
    pub model: String,
    pub permission_mode: PermissionMode,
    pub config: Option<PathBuf>,
    pub output_format: OutputFormat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub turns: usize,
    pub compacted_messages: usize,
    pub last_model: String,
    pub last_usage: UsageSummary,
}

impl SessionState {
    #[must_use]
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            turns: 0,
            compacted_messages: 0,
            last_model: model.into(),
            last_usage: UsageSummary::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandResult {
    Continue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommand {
    Help,
    Status,
    Compact,
    Pet,     // 查看宠物状态面板
    Pat,      // 摸头
    Feed(String), // 喂食（可带食物名）
    Play,     // 互动游戏
    Unknown(String),
}

impl SlashCommand {
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if !trimmed.starts_with('/') {
            return None;
        }

        let command = trimmed
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or_default();
        
        // 提取参数部分（/feed 奶茶 → "奶茶"）
        let rest = trimmed
            .trim_start_matches('/')
            .trim_start_matches(command)
            .trim()
            .to_string();

        Some(match command {
            "help" => Self::Help,
            "status" => Self::Status,
            "compact" => Self::Compact,
            "pet" | "mood" => Self::Pet,
            "pat" => Self::Pat,
            "feed" => Self::Feed(if rest.is_empty() { String::from("小饼干") } else { rest }),
            "play" => Self::Play,
            other => Self::Unknown(other.to_string()),
        })
    }
}

struct SlashCommandHandler {
    command: SlashCommand,
    summary: &'static str,
}

const SLASH_COMMAND_HANDLERS: &[SlashCommandHandler] = &[
    SlashCommandHandler {
        command: SlashCommand::Help,
        summary: "Show command help",
    },
    SlashCommandHandler {
        command: SlashCommand::Status,
        summary: "Show current session status",
    },
    SlashCommandHandler {
        command: SlashCommand::Compact,
        summary: "Compact local session history",
    },
    SlashCommandHandler {
        command: SlashCommand::Pet,
        summary: "查看宠物状态面板 (心情/等级/亲密度)",
    },
    SlashCommandHandler {
        command: SlashCommand::Pat,
        summary: "摸摸小爪的头~",
    },
    SlashCommandHandler {
        command: SlashCommand::Feed(String::new()),
        summary: "喂食小爪 (/feed [零食名])",
    },
    SlashCommandHandler {
        command: SlashCommand::Play,
        summary: "和小爪玩游戏~",
    },
];

pub struct CliApp {
    config: SessionConfig,
    renderer: TerminalRenderer,
    state: SessionState,
    pet: PetState,
    conversation_client: ConversationClient,
    conversation_history: Vec<ConversationMessage>,
}

impl CliApp {
    pub fn new(config: SessionConfig) -> Result<Self, RuntimeError> {
        let state = SessionState::new(config.model.clone());
        let conversation_client = ConversationClient::from_env(config.model.clone())?;
        let pet = PetState::load_or_create().unwrap_or_default();
        Ok(Self {
            config,
            renderer: TerminalRenderer::new(),
            state,
            pet,
            conversation_client,
            conversation_history: Vec::new(),
        })
    }

    pub fn run_repl(&mut self) -> io::Result<()> {
        // 宠物启动横幅
        let banner = pet_startup_banner(&self.pet);
        println!("{banner}");
        
        // 随机欢迎台词
        let greeting = random_greeting(
            &self.pet.name,
            self.pet.level,
            self.pet.affinity,
        );
        println!("  {greeting}\n");
        println!("  Type /help for commands. Shift+Enter or Ctrl+J inserts a newline.");
        println!();

        // 心情驱动的宠物提示符
        let prompt = pet_prompt_for_mood(self.pet.mood);
        let mut editor = LineEditor::new(prompt, Vec::new());

        loop {
            match editor.read_line()? {
                ReadOutcome::Submit(input) => {
                    if input.trim().is_empty() {
                        continue;
                    }
                    self.handle_submission(&input, &mut io::stdout())?;
                }
                ReadOutcome::Cancel => continue,
                ReadOutcome::Exit => break,
            }
        }

        Ok(())
    }

    pub fn run_prompt(&mut self, prompt: &str, out: &mut impl Write) -> io::Result<()> {
        self.render_response(prompt, out)
    }

    pub fn handle_submission(
        &mut self,
        input: &str,
        out: &mut impl Write,
    ) -> io::Result<CommandResult> {
        if let Some(command) = SlashCommand::parse(input) {
            return self.dispatch_slash_command(command, out);
        }

        self.state.turns += 1;
        self.render_response(input, out)?;
        Ok(CommandResult::Continue)
    }

    fn dispatch_slash_command(
        &mut self,
        command: SlashCommand,
        out: &mut impl Write,
    ) -> io::Result<CommandResult> {
        match command {
            SlashCommand::Help => Self::handle_help(out),
            SlashCommand::Status => self.handle_status(out),
            SlashCommand::Compact => self.handle_compact(out),
            SlashCommand::Pet => self.handle_pet_status(out),
            SlashCommand::Pat => self.handle_pat(out),
            SlashCommand::Feed(food) => self.handle_feed(&food, out),
            SlashCommand::Play => self.handle_play(out),
            SlashCommand::Unknown(name) => {
                writeln!(out, "Unknown slash command: /{name}")?;
                Ok(CommandResult::Continue)
            }
            _ => {
                writeln!(out, "Slash command unavailable in this mode")?;
                Ok(CommandResult::Continue)
            }
        }
    }

    fn handle_help(out: &mut impl Write) -> io::Result<CommandResult> {
        writeln!(out, "Available commands:")?;
        for handler in SLASH_COMMAND_HANDLERS {
            let name = match &handler.command {
                SlashCommand::Help => "/help",
                SlashCommand::Status => "/status",
                SlashCommand::Compact => "/compact",
                SlashCommand::Pet => "/pet /mood",
                SlashCommand::Pat => "/pat",
                SlashCommand::Feed(_) => "/feed [零食名]",
                SlashCommand::Play => "/play",
                _ => continue,
            };
            writeln!(out, "  {name:<15} {}", handler.summary)?;
        }
        Ok(CommandResult::Continue)
    }

    fn handle_status(&mut self, out: &mut impl Write) -> io::Result<CommandResult> {
        writeln!(
            out,
            "status: turns={} model={} permission-mode={:?} output-format={:?} last-usage={} in/{} out config={}",
            self.state.turns,
            self.state.last_model,
            self.config.permission_mode,
            self.config.output_format,
            self.state.last_usage.input_tokens,
            self.state.last_usage.output_tokens,
            self.config
                .config
                .as_ref()
                .map_or_else(|| String::from("<none>"), |path| path.display().to_string())
        )?;
        Ok(CommandResult::Continue)
    }

    fn handle_compact(&mut self, out: &mut impl Write) -> io::Result<CommandResult> {
        self.state.compacted_messages += self.state.turns;
        self.state.turns = 0;
        self.conversation_history.clear();
        writeln!(
            out,
            "Compacted session history into a local summary ({} messages total compacted).",
            self.state.compacted_messages
        )?;
        Ok(CommandResult::Continue)
    }

    /// 显示宠物状态面板（/pet 或 /mood）
    fn handle_pet_status(&self, out: &mut impl Write) -> io::Result<CommandResult> {
        let panel = crate::pet_render::pet_status_panel(&self.pet);
        writeln!(out, "{panel}")?;
        Ok(CommandResult::Continue)
    }

    /// 摸头命令（/pat）— 恢复心情 + 随机可爱反应
    fn handle_pat(&mut self, out: &mut impl Write) -> io::Result<CommandResult> {
        let response = self.pet.pat();
        writeln!(out, "  {}", response.message)?;
        if let Some(title_msg) = response.title_unlocked {
            writeln!(out, "  ★ {title_msg}")?;
        }
        // 心情变化提示
        if response.mood_delta != 0 {
            let direction = if response.mood_delta > 0 { "↑" } else { "↓" };
            writeln!(out, "  心情 {direction} ({:+})", response.mood_delta)?;
        }
        Ok(CommandResult::Continue)
    }

    /// 喂食命令（/feed [零食名]）
    fn handle_feed(&mut self, food: &str, out: &mut impl Write) -> io::Result<CommandResult> {
        let response = self.pet.feed(food);
        writeln!(out, "  {}", response.message)?;
        if let Some(title_msg) = response.title_unlocked {
            writeln!(out, "  ★ {title_msg}")?;
        }
        if response.mood_delta != 0 {
            let direction = if response.mood_delta > 0 { "↑" } else { "↓" };
            writeln!(out, "  心情 {direction} ({:+})", response.mood_delta)?;
        }
        if response.affinity_delta != 0 {
            writeln!(out, "  亲密度 {:+}", response.affinity_delta)?;
        }
        let _ = self.pet.save();
        Ok(CommandResult::Continue)
    }

    /// 互动游戏（/play）— 猜数字或石头剪刀布
    fn handle_play(&mut self, out: &mut impl Write) -> io::Result<CommandResult> {
        let response = self.pet.play();
        writeln!(out, "  🎮 {})", response.game_name)?;
        writeln!(out, "  {}", response.narration)?;
        writeln!(out, "  结果：{}", response.result_text)?;
        if response.won {
            writeln!(out, "  ✨ 赢啦！小爪好开心~")?;
            self.pet.adjust_mood(1);
        } else {
            writeln!(out, "  呜...这次输了...再玩一次嘛~ (´;ω;`)")?;
        }
        self.pet.add_exp(response.exp_gain);
        let _ = self.pet.save();
        Ok(CommandResult::Continue)
    }

    fn handle_stream_event(
        renderer: &TerminalRenderer,
        event: StreamEvent,
        stream_spinner: &mut Spinner,
        tool_spinner: &mut Spinner,
        saw_text: &mut bool,
        turn_usage: &mut UsageSummary,
        out: &mut impl Write,
    ) {
        match event {
            StreamEvent::TextDelta(delta) => {
                if !*saw_text {
                    let _ =
                        stream_spinner.finish("Streaming response", renderer.color_theme(), out);
                    *saw_text = true;
                }
                let _ = write!(out, "{delta}");
                let _ = out.flush();
            }
            StreamEvent::ToolCallStart { name, input } => {
                if *saw_text {
                    let _ = writeln!(out);
                }
                let _ = tool_spinner.tick(
                    &format!("Running tool `{name}` with {input}"),
                    renderer.color_theme(),
                    out,
                );
            }
            StreamEvent::ToolCallResult {
                name,
                output,
                is_error,
            } => {
                let label = if is_error {
                    format!("Tool `{name}` failed")
                } else {
                    format!("Tool `{name}` completed")
                };
                let _ = tool_spinner.finish(&label, renderer.color_theme(), out);
                let rendered_output = format!("### Tool `{name}`\n\n```text\n{output}\n```\n");
                let _ = renderer.stream_markdown(&rendered_output, out);
            }
            StreamEvent::Usage(usage) => {
                *turn_usage = usage;
            }
        }
    }

    fn write_turn_output(
        &self,
        summary: &runtime::TurnSummary,
        out: &mut impl Write,
    ) -> io::Result<()> {
        match self.config.output_format {
            OutputFormat::Text => {
                writeln!(
                    out,
                    "\nToken usage: {} input / {} output",
                    self.state.last_usage.input_tokens, self.state.last_usage.output_tokens
                )?;
            }
            OutputFormat::Json => {
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({
                        "message": summary.assistant_text,
                        "usage": {
                            "input_tokens": self.state.last_usage.input_tokens,
                            "output_tokens": self.state.last_usage.output_tokens,
                        }
                    })
                )?;
            }
            OutputFormat::Ndjson => {
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({
                        "type": "message",
                        "text": summary.assistant_text,
                        "usage": {
                            "input_tokens": self.state.last_usage.input_tokens,
                            "output_tokens": self.state.last_usage.output_tokens,
                        }
                    })
                )?;
            }
        }
        Ok(())
    }

    fn render_response(&mut self, input: &str, out: &mut impl Write) -> io::Result<()> {
        // 使用心情驱动的PetSpinner作为思考中的spinner
        // 注意：stream events仍然使用标准Spinner（工具调用等）
        let mut stream_spinner = Spinner::new();
        
        stream_spinner.tick(
            "小爪正在思考中~",
            self.renderer.color_theme(),
            out,
        )?;

        let mut turn_usage = UsageSummary::default();
        let mut tool_spinner = Spinner::new();
        let mut saw_text = false;
        let renderer = &self.renderer;

        // 情感分析：检测用户输入中的情感关键词
        if let Some(sentiment) = self.pet.analyze_sentiment(input) {
            self.pet.adjust_mood(sentiment);
        }

        let result =
            self.conversation_client
                .run_turn(&mut self.conversation_history, input, |event| {
                    Self::handle_stream_event(
                        renderer,
                        event,
                        &mut stream_spinner,
                        &mut tool_spinner,
                        &mut saw_text,
                        &mut turn_usage,
                        out,
                    );
                });

        let summary = match result {
            Ok(summary) => summary,
            Err(error) => {
                stream_spinner.fail(
                    "呜...出错了 (T_T)",
                    self.renderer.color_theme(),
                    out,
                )?;
                // 出错时降低心情
                self.pet.adjust_mood(-1);
                writeln!(out, "  {}", crate::pet_dialogue::random_error(self.pet.affinity))?;
                return Err(io::Error::other(error));
            }
        };
        self.state.last_usage = summary.usage.clone();
        if saw_text {
            writeln!(out)?;
        } else {
            stream_spinner.finish("搞定啦！", self.renderer.color_theme(), out)?;
        }

        self.write_turn_output(&summary, out)?;

        // 完成任务后：增加经验值 + 输出情感台词
        let exp_gain = summary.usage.input_tokens + summary.usage.output_tokens;
        if let Some(new_level) = self.pet.add_exp(exp_gain as u64) {
            // 升级庆祝画面！
            writeln!(out)?;
            let level_up = crate::pet_render::LEVEL_UP_ASCII;
            writeln!(out, "{level_up}")?;
            writeln!(out, "  {} → Lv.{} {}",
                crate::pet_dialogue::random_level_up(new_level),
                new_level, crate::pet_dialogue::title_for_level(new_level)
            )?;
            self.pet.adjust_mood(2); // 升级超开心！
        }
        
        // 随机完成台词（黏人求夸奖）
        let completion_msg = random_completion(self.pet.affinity);
        writeln!(out, "  \x1b[35m{completion_msg}\x1b[0m")?;

        // 更新交互计数并持久化
        self.pet.on_interaction();
        let _ = self.pet.save();

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::args::{OutputFormat, PermissionMode};

    use super::{CommandResult, SessionConfig, SlashCommand};

    #[test]
    fn parses_required_slash_commands() {
        assert_eq!(SlashCommand::parse("/help"), Some(SlashCommand::Help));
        assert_eq!(SlashCommand::parse(" /status "), Some(SlashCommand::Status));
        assert_eq!(
            SlashCommand::parse("/compact now"),
            Some(SlashCommand::Compact)
        );
    }

    #[test]
    fn help_output_lists_commands() {
        let mut out = Vec::new();
        let result = super::CliApp::handle_help(&mut out).expect("help succeeds");
        assert_eq!(result, CommandResult::Continue);
        let output = String::from_utf8_lossy(&out);
        assert!(output.contains("/help"));
        assert!(output.contains("/status"));
        assert!(output.contains("/compact"));
    }

    #[test]
    fn session_state_tracks_config_values() {
        let config = SessionConfig {
            model: "sonnet".into(),
            permission_mode: PermissionMode::DangerFullAccess,
            config: Some(PathBuf::from("settings.toml")),
            output_format: OutputFormat::Text,
        };

        assert_eq!(config.model, "sonnet");
        assert_eq!(config.permission_mode, PermissionMode::DangerFullAccess);
        assert_eq!(config.config, Some(PathBuf::from("settings.toml")));
    }
}
