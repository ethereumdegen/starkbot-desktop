use std::sync::Arc;

use crate::ai::types::*;
use crate::tools::registry::ToolRegistry;
use crate::tools::types::ToolDefinition;

use super::context::AgentContext;

pub struct Orchestrator {
    provider: Arc<dyn AiProvider>,
    tool_registry: Arc<ToolRegistry>,
    max_iterations: usize,
}

#[derive(Debug, Clone)]
pub enum OrchestratorEvent {
    AssistantMessage(String),
    ToolCallStart { name: String, id: String },
    ToolCallResult { id: String, output: String },
    Error(String),
    Done,
}

/// Sliding window size for loop detection signatures.
const LOOP_WINDOW_SIZE: usize = 20;
/// Number of times a signature must appear in the window to count as looping.
const LOOP_REPEAT_THRESHOLD: usize = 3;

impl Orchestrator {
    pub fn new(
        provider: Arc<dyn AiProvider>,
        tool_registry: Arc<ToolRegistry>,
        max_iterations: usize,
    ) -> Self {
        Self {
            provider,
            tool_registry,
            max_iterations,
        }
    }

    pub async fn run(
        &self,
        context: &mut AgentContext,
        sender: tokio::sync::mpsc::Sender<OrchestratorEvent>,
    ) {
        let tool_defs: Vec<ToolDefinition> = self.tool_registry.definitions();
        let mut loop_signatures: Vec<String> = Vec::new();
        let mut loop_warning_issued = false;
        let mut consecutive_errors = 0u32;
        let max_loop_errors = 2u32;

        for iteration in 0..self.max_iterations {
            let result = self
                .provider
                .chat(&context.messages, &context.system_prompt, &tool_defs)
                .await;

            match result {
                Ok(response) => {
                    // Reset error counter on success
                    consecutive_errors = 0;

                    if !response.content.is_empty() {
                        let _ = sender
                            .send(OrchestratorEvent::AssistantMessage(
                                response.content.clone(),
                            ))
                            .await;
                    }

                    if response.tool_calls.is_empty()
                        || response.stop_reason != StopReason::ToolUse
                    {
                        // Add assistant message to context
                        context.add_message(ChatMessage {
                            role: MessageRole::Assistant,
                            content: response.content,
                            tool_call_id: None,
                            tool_calls: None,
                        });
                        let _ = sender.send(OrchestratorEvent::Done).await;
                        return;
                    }

                    // --- Loop detection ---
                    let current_sigs: Vec<String> = response
                        .tool_calls
                        .iter()
                        .map(|tc| format!("{}:{}", tc.name, tc.arguments))
                        .collect();

                    for sig in &current_sigs {
                        loop_signatures.push(sig.clone());
                    }
                    // Trim to sliding window
                    while loop_signatures.len() > LOOP_WINDOW_SIZE {
                        loop_signatures.remove(0);
                    }

                    let loop_detected = !current_sigs.is_empty()
                        && current_sigs.iter().all(|sig| {
                            loop_signatures.iter().filter(|s| *s == sig).count()
                                >= LOOP_REPEAT_THRESHOLD
                        });

                    if loop_detected {
                        if loop_warning_issued
                            && iteration > self.max_iterations / 2
                        {
                            log::warn!("Persistent loop detected at iteration {iteration}, breaking");
                            let _ = sender
                                .send(OrchestratorEvent::Error(
                                    "Agentic loop detected: repeated tool calls with no progress"
                                        .to_string(),
                                ))
                                .await;
                            let _ = sender.send(OrchestratorEvent::Done).await;
                            return;
                        }

                        log::warn!(
                            "Loop detected at iteration {iteration}, injecting warning"
                        );
                        loop_warning_issued = true;

                        // Add assistant message with tool calls to context
                        context.add_message(ChatMessage {
                            role: MessageRole::Assistant,
                            content: response.content,
                            tool_call_id: None,
                            tool_calls: Some(response.tool_calls.clone()),
                        });

                        // Replace tool results with warning
                        for tc in &response.tool_calls {
                            let warning = format!(
                                "WARNING: Loop detected — you have called {}({}) multiple times with the same arguments. \
                                 Try a different approach or stop calling this tool.",
                                tc.name, tc.arguments
                            );
                            let _ = sender
                                .send(OrchestratorEvent::ToolCallResult {
                                    id: tc.id.clone(),
                                    output: warning.clone(),
                                })
                                .await;
                            context.add_message(ChatMessage {
                                role: MessageRole::Tool,
                                content: warning,
                                tool_call_id: Some(tc.id.clone()),
                                tool_calls: None,
                            });
                        }
                        continue;
                    }

                    // --- Normal tool execution ---
                    // Assistant message with tool calls
                    context.add_message(ChatMessage {
                        role: MessageRole::Assistant,
                        content: response.content,
                        tool_call_id: None,
                        tool_calls: Some(response.tool_calls.clone()),
                    });

                    // Execute each tool call
                    for tc in &response.tool_calls {
                        let _ = sender
                            .send(OrchestratorEvent::ToolCallStart {
                                name: tc.name.clone(),
                                id: tc.id.clone(),
                            })
                            .await;

                        let tool_result =
                            if let Some(tool) = self.tool_registry.get(&tc.name) {
                                tool.execute(tc.arguments.clone()).await
                            } else {
                                crate::tools::types::ToolResult {
                                    success: false,
                                    output: format!("Unknown tool: {}", tc.name),
                                }
                            };

                        let _ = sender
                            .send(OrchestratorEvent::ToolCallResult {
                                id: tc.id.clone(),
                                output: tool_result.output.clone(),
                            })
                            .await;

                        context.add_message(ChatMessage {
                            role: MessageRole::Tool,
                            content: tool_result.output,
                            tool_call_id: Some(tc.id.clone()),
                            tool_calls: None,
                        });
                    }
                }
                Err(e) => {
                    consecutive_errors += 1;

                    // Error recovery: if we have prior tool results and haven't
                    // exhausted loop-level retries, feed error back as context
                    if iteration > 0 && consecutive_errors <= max_loop_errors {
                        log::warn!(
                            "API error at iteration {iteration} (attempt {consecutive_errors}/{max_loop_errors}): {e}, feeding back as context"
                        );
                        let _ = sender
                            .send(OrchestratorEvent::Error(format!(
                                "Transient API error (retrying): {e}"
                            )))
                            .await;

                        context.add_message(ChatMessage {
                            role: MessageRole::User,
                            content: format!(
                                "[System: API error occurred: {e}. Please continue from where you left off.]"
                            ),
                            tool_call_id: None,
                            tool_calls: None,
                        });
                        continue;
                    }

                    // First iteration error or exhausted retries — terminate
                    let _ = sender.send(OrchestratorEvent::Error(e)).await;
                    let _ = sender.send(OrchestratorEvent::Done).await;
                    return;
                }
            }
        }

        let _ = sender
            .send(OrchestratorEvent::Error(
                "Max tool iterations reached".to_string(),
            ))
            .await;
        let _ = sender.send(OrchestratorEvent::Done).await;
    }
}
