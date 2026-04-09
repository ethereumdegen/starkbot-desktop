use crate::ai::types::{ChatMessage, MessageRole};

/// Estimate token count from text (~4 chars per token).
pub fn estimate_tokens(text: &str) -> usize {
    (text.len() + 3) / 4
}

fn message_tokens(msg: &ChatMessage) -> usize {
    let mut tokens = estimate_tokens(&msg.content);
    if let Some(tcs) = &msg.tool_calls {
        for tc in tcs {
            tokens += estimate_tokens(&tc.name);
            tokens += estimate_tokens(&tc.arguments.to_string());
        }
    }
    tokens + 4 // per-message overhead
}

#[derive(Debug, Clone)]
pub struct AgentContext {
    pub session_id: String,
    pub messages: Vec<ChatMessage>,
    pub system_prompt: String,
    pub max_context_tokens: usize,
    pub reserve_tokens: usize,
    token_count: usize,
}

impl AgentContext {
    pub fn new(session_id: String, system_prompt: String) -> Self {
        let system_tokens = estimate_tokens(&system_prompt);
        Self {
            session_id,
            messages: Vec::new(),
            system_prompt,
            max_context_tokens: 100_000,
            reserve_tokens: 20_000,
            token_count: system_tokens,
        }
    }

    pub fn add_message(&mut self, message: ChatMessage) {
        self.token_count += message_tokens(&message);
        self.messages.push(message);
        self.compact_if_needed();
    }

    /// Drop oldest non-system messages when context exceeds threshold,
    /// keeping at least `min_keep` recent messages.
    fn compact_if_needed(&mut self) {
        let threshold = self.max_context_tokens.saturating_sub(self.reserve_tokens);
        if self.token_count <= threshold {
            return;
        }

        let min_keep = 6;
        let total = self.messages.len();
        if total <= min_keep {
            return;
        }

        let droppable = total - min_keep;
        let mut dropped = 0;
        let mut tokens_freed = 0usize;

        for i in 0..droppable {
            if self.messages[i].role == MessageRole::System {
                continue;
            }
            tokens_freed += message_tokens(&self.messages[i]);
            dropped += 1;
            if self.token_count.saturating_sub(tokens_freed) <= threshold {
                break;
            }
        }

        if dropped > 0 {
            // Remove non-system messages from the front
            let mut removed = 0;
            self.messages.retain(|msg| {
                if removed >= dropped {
                    return true;
                }
                if msg.role == MessageRole::System {
                    return true;
                }
                removed += 1;
                false
            });
            self.token_count = self.token_count.saturating_sub(tokens_freed);
            log::info!(
                "Context compacted: dropped {dropped} messages, freed ~{tokens_freed} tokens, {} messages remain",
                self.messages.len()
            );
        }
    }
}
