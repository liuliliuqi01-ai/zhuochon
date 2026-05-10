/// Hooks into the agent loop for observability and UI integration.
///
/// All methods have default no-op implementations — only override what you need.
/// The trait is object-safe so it can be stored as `Box<dyn AgentCallbacks>`.
pub trait AgentCallbacks: Send + Sync {
    /// Called at the start of each agent loop iteration.
    fn on_step(&self, _iteration: usize) {}

    /// Called with each streamed text delta from the assistant.
    fn on_stream_delta(&self, _delta: &str) {}

    /// Called when the assistant emits a reasoning/thinking block.
    fn on_thinking(&self, _text: &str) {}

    /// Called just before a tool is executed (after permission + pre-hook checks pass).
    fn on_tool_start(&self, _tool_name: &str, _input: &str) {}

    /// Called after a tool finishes (or fails).
    fn on_tool_complete(&self, _tool_name: &str, _output: &str, _is_error: bool) {}
}

/// No-op implementation — useful as a default when no callbacks are needed.
pub struct NoopCallbacks;

impl AgentCallbacks for NoopCallbacks {}
