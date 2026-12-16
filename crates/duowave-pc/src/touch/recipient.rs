//! Where the screen goes (docs/plans/touch-ux.md, item 4): one line while a work acts, in the pill after its step and
//! on the page. «Экран → Claude»; through a router that passes the request on, «Экран → OpenRouter (модель Google)»;
//! a model in the house, «Экран остаётся дома». One honest line instead of a question each time: the question
//! «Показывать экран модели через интернет» stays the rights'.

/// Who gets the frames of a work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    /// The model runs in the house: nothing leaves it.
    Home,
    /// The provider people know («Claude», «OpenAI»).
    To(String),
    /// A router and the company whose model it passes the request to.
    Via { router: String, company: String },
}

/// From the thinking model of the screen (`ModelSlot`): its title as people see it, its model id, whether it thinks
/// away from the house.
pub fn of(title: &str, model: &str, cloud: bool) -> Recipient {
    if !cloud {
        return Recipient::Home;
    }
    let title = title.trim();
    match model.split_once('/').and_then(|(prefix, _)| company(prefix)) {
        Some(company) if !same(title, company) => Recipient::Via { router: title.to_string(), company: company.into() },
        _ => Recipient::To(title.to_string()),
    }
}

/// The company behind a routed model id's prefix (`google/gemini-…` → Google).
fn company(prefix: &str) -> Option<&'static str> {
    Some(match prefix.to_ascii_lowercase().as_str() {
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        "google" => "Google",
        "meta-llama" | "meta" => "Meta",
        "mistralai" | "mistral" => "Mistral",
        "qwen" => "Alibaba",
        "x-ai" | "xai" => "xAI",
        "deepseek" => "DeepSeek",
        "moonshotai" => "Moonshot AI",
        "z-ai" => "Zhipu AI",
        "amazon" => "Amazon",
        "microsoft" => "Microsoft",
        "cohere" => "Cohere",
        _ => return None,
    })
}

/// The provider's title already names the company («Claude» is Anthropic's, «OpenAI» is OpenAI).
fn same(title: &str, company: &str) -> bool {
    let title = title.to_lowercase();
    title.contains(&company.to_lowercase())
        || matches!((company, title.as_str()), ("Anthropic", "claude") | ("Google", "gemini") | ("OpenAI", "chatgpt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_in_the_house_keeps_the_screen_home() {
        assert_eq!(of("Ollama", "qwen2.5-vl:7b", false), Recipient::Home);
        assert_eq!(of("OpenRouter", "google/gemini-3-flash", false), Recipient::Home);
    }

    #[test]
    fn a_provider_is_named_as_people_know_it() {
        assert_eq!(of("Claude", "claude-opus-5-5", true), Recipient::To("Claude".into()));
        assert_eq!(of("OpenAI", "gpt-5.5", true), Recipient::To("OpenAI".into()));
        assert_eq!(of("Claude", "anthropic/claude-opus-5-5", true), Recipient::To("Claude".into()));
    }

    #[test]
    fn a_router_names_the_company_it_passes_to() {
        assert_eq!(
            of("OpenRouter", "google/gemini-3-flash", true),
            Recipient::Via { router: "OpenRouter".into(), company: "Google".into() }
        );
        assert_eq!(of("OpenRouter", "someone/model", true), Recipient::To("OpenRouter".into()));
    }
}
