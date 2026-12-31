//! This computer among all who can hear and speak for the home (duowave-home, helpers/choices): its models as its own
//! windows show them, and what their buttons do.

use std::sync::Arc;

use serde_json::{json, Value};

use super::choices::{OwnModels, Taken};
use super::computer::Part;
use crate::core::events::Actor;
use crate::home_server::computer::{own_sample, put_to_work};
use crate::models::models_service::{Chosen, VoiceRequest};
use crate::models::{ModelsService, ServerName};
use crate::platform::http::ApiError;
use crate::voice_lab::VoiceLabService;

pub struct ThisComputer {
    pub models: Arc<ModelsService>,
    pub voice_lab: Arc<VoiceLabService>,
}

#[async_trait::async_trait]
impl OwnModels for ThisComputer {
    async fn view(&self) -> Result<Value, ApiError> {
        serde_json::to_value(self.models.view().await?).map_err(ApiError::internal)
    }

    async fn take(&self, part: Part, taken: Taken, actor: Option<Actor>) -> Result<(), ApiError> {
        if part == Part::Hearing {
            let activated = self.models.activate_asr(&taken.model, actor.clone()).await?;
            put_to_work(&self.models, activated.needs_restart, ServerName::Asr, actor);
            return Ok(());
        }
        let named = VoiceRequest::of(&json!({ "modelId": taken.model, "voiceId": taken.voice }));
        let request = VoiceRequest { install: taken.install, anyway: taken.anyway, ..named };
        // Not while the home's character is given its voice: whichever came first would lose to the other.
        let _turn = self.models.voice_turn.lock().await;
        if let Chosen::Active(activated) = self.models.choose(request, actor.clone()).await? {
            put_to_work(&self.models, activated.needs_restart, ServerName::Tts, actor);
        }
        Ok(())
    }

    async fn sample(&self, voice: &str) -> Result<bytes::Bytes, ApiError> {
        own_sample(&self.voice_lab, voice).await
    }
}
