//! OpenAI with a key of one's own: which of its APIs a model is asked through. GPT-6 and later take functions only at
//! `/responses` (Terra says so outright, Luna takes them in a chat only without thinking); the older models stay at
//! `/chat/completions`, as every home has asked them so far.

use tokio_util::sync::CancellationToken;

use super::llm_client::{LlmClient, LlmRequest, LlmSettings, LlmStream};
use super::openai_chat::OpenAiChatLlm;
use super::openai_responses::OpenAiResponsesLlm;

pub struct OpenAiByModelLlm {
    model: String,
    chat: OpenAiChatLlm,
    responses: OpenAiResponsesLlm,
}

impl OpenAiByModelLlm {
    pub fn new(settings: LlmSettings) -> OpenAiByModelLlm {
        OpenAiByModelLlm {
            model: settings.model.clone(),
            chat: OpenAiChatLlm::new(settings.clone()),
            responses: OpenAiResponsesLlm::new(settings),
        }
    }
}

impl LlmClient for OpenAiByModelLlm {
    fn description(&self) -> String {
        self.chat.description()
    }

    fn tools(&self) -> bool {
        true
    }

    fn stream(&self, request: LlmRequest, cancel: CancellationToken) -> LlmStream {
        let model = request.model.as_deref().filter(|model| !model.is_empty()).unwrap_or(&self.model);
        if by_responses(model) {
            self.responses.stream(request, cancel)
        } else {
            self.chat.stream(request, cancel)
        }
    }

    fn output_cap(&self, model: &str) -> Option<u32> {
        self.chat.output_cap(model)
    }
}

/// GPT-6 and every later generation, by its number: `gpt-6-luna`, `gpt-6.1-terra`, `gpt-7`.
fn by_responses(model: &str) -> bool {
    let Some(rest) = model.strip_prefix("gpt-") else { return false };
    let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
    // «gpt-4o» and «gpt-oss» are not of them, whatever follows the number.
    number.parse::<u32>().is_ok_and(|generation| generation >= 6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sixth_generation_and_later_go_through_responses() {
        for model in ["gpt-6-luna", "gpt-6.1-terra", "gpt-6.3-astra", "gpt-7", "gpt-10.2-sol"] {
            assert!(by_responses(model), "{model}");
        }
        for model in ["gpt-5.4-mini", "gpt-4o-mini", "gpt-4.1", "gpt-oss-120b", "o3", "chatgpt-6", ""] {
            assert!(!by_responses(model), "{model}");
        }
    }
}
