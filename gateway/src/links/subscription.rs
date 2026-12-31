//! The subscription's hearing and voice in their places (docs/plans/cloud-subscription.md, stage 2). `speech::cloud_speech`
//! serves a part by DuoWave once the account's board says the plan holds it; the board is «Мозг»'s, built after the
//! speech, and the words of a refusal are «Мозг»'s too. Here both are handed over, and the account is followed:
//! whenever it changes, and once an hour, the cloud hub's voices are read, the parts nobody ever set up become
//! DuoWave's (the owner's decision 4, 24.12.2026), and the words of a budget's end are kept ahead in DuoWave's voice.
//!
//! Where a part that came by itself is used follows the same decision — only where the home has none that work:
//!
//! - a station hears through the cloud after its helpers by its chain (home_server/chain.rs), and speaks DuoWave's
//!   voice when nobody chose it a voice and no computer gives it one (helpers/home_voice.rs);
//! - a computer lets the cloud hear while its own model is not ready and speak when it has no voice of its own
//!   (computer/models/variants.rs).
//!
//! A part a person set, in the panel or in the .env, is never replaced.
//!
//! DuoWave's parts close when their budget is spent or the plan is over. A station in «Свой» has no Yandex to fall
//! back on, so it gives way to «Вместе» with the reason said, and returns by itself when DuoWave serves again
//! (helpers/mod.rs, `cloud_moved`). A computer whose person chose the cloud hears by its own model and speaks by its
//! own voice meanwhile (computer/models/models_service.rs, `cloud_moved`), and its page says so.
//!
//! All of it only while the home has the subscription turned on (`AccountBoard::on`, a hidden developer's option).
//! Turned off, a part DuoWave served is given back, and the home hears and speaks as it did before (`over`).

use std::sync::{Arc, Weak};

use crate::access::AccessService;
use crate::app::App;
use crate::core::notices::HomeNotices;
use crate::dialog::brain::BrainService;
use crate::door::Urgency;
use crate::outbox::{sources, NewItem, Outbox, Why};
use crate::platform::http::Provides;
use crate::speech::cloud_speech::{CloudSpeech, Part};
use crate::talk::account::AccountDesk;
use crate::talk::TalkLayer;

/// The account's board and the words of a hold, for the cloud's parts. Called while the gateway is built.
pub fn link(cloud: &CloudSpeech, brain: &crate::dialog::brain::BrainService) {
    // Who reaches DuoWave and the account's last answer, before the first look: a start never counts as a loss.
    brain.recall_account();
    cloud.set_account(brain.board(), Box::new(crate::dialog::llm::limits::hold_words_now));
}

/// What a budget's end needs of the home (stage 3): the account's news go to people through the outbox, and a work the
/// account holds asks and is answered through «Мозг».
pub fn link_works(brain: &Arc<BrainService>, talk: &Arc<TalkLayer>, outbox: &Arc<Outbox>, access: &Arc<AccessService>) {
    brain.set_home_notices(Arc::new(HomeLines { outbox: Arc::downgrade(outbox), access: Arc::downgrade(access) }));
    let desk: Arc<dyn AccountDesk> = brain.clone();
    talk.set_account(&desk);
}

/// The account's news as lines of the outbox, one for each admin of the home: who else could buy tokens or change the
/// plan. A line is said at their next talk and stands in the chat meanwhile: a budget near its end is no reason to
/// speak up in the middle of an evening, and quiet hours are kept.
struct HomeLines {
    outbox: Weak<Outbox>,
    access: Weak<AccessService>,
}

impl HomeNotices for HomeLines {
    fn tell_home(&self, key: &str, idem: &str, text: &str) {
        let (Some(outbox), Some(access)) = (self.outbox.upgrade(), self.access.upgrade()) else { return };
        let Ok(people) = access.users.list() else { return };
        let admins = people.iter().filter(|person| {
            person.role == crate::core::identity::Role::Admin
                && person.status == crate::access::users_repository::UserStatus::Active
        });
        for admin in admins {
            let item = NewItem::new(key, sources::SYSTEM, Why::Asked, Urgency::NextTalk, text)
                .person(Some(&admin.id))
                .idem(&format!("{key}:{idem}:{}", admin.id));
            let _ = outbox.put(item);
        }
    }
}

/// Follows the account from the start on. The gateway is held weakly: the task ends with it.
pub fn start(app: &Arc<App>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    let mut changes = app.brain.board().changes();
    let me = Arc::downgrade(app);
    runtime.spawn(async move {
        loop {
            let again = {
                let Some(app) = me.upgrade() else { return };
                look(&app).await;
                app.cloud_speech.looked_again()
            };
            tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
                _ = tokio::time::sleep(again) => {}
            }
        }
    });
}

/// One look at the account: cheap while nothing is due.
pub(crate) async fn look(app: &Arc<App>) {
    let cloud = &app.cloud_speech;
    if !app.brain.board().on() {
        return over(app);
    }
    cloud.refresh_voices().await;
    let taken = cloud.take_duowave();
    if !taken.is_empty() {
        if taken.contains(&Part::Voice) {
            let home: crate::helpers::home_voice::HomeVoice = app.provide();
            crate::helpers::home_voice::subscription_voice(&home);
        }
        app.pc.subscription(app).await;
    }
    // A station in «Свой» stands on these parts: closed, it gives way to «Вместе»; open again, it comes back.
    // A computer hears and speaks by its own model and voice meanwhile.
    app.helpers.cloud_moved();
    app.pc.cloud_moved(app);
    app.availability.recheck();
    cloud.keep_last_words().await;
}

/// The subscription is turned off in this home: what DuoWave served goes back to what served before it. Nothing to do
/// in a home that never had it; a home that was moved or turned it off while the gateway did not run is put right at
/// the first look.
fn over(app: &Arc<App>) {
    let cloud = &app.cloud_speech;
    let voice = cloud.by_duowave(Part::Voice);
    if !voice && !cloud.by_duowave(Part::Hearing) {
        return;
    }
    // While the parts still stand as DuoWave's: a station in «Свой» gives way to «Вместе» with the reason said, and
    // comes back by itself when the subscription is turned on again.
    app.helpers.cloud_moved();
    if voice {
        let home: crate::helpers::home_voice::HomeVoice = app.provide();
        crate::helpers::home_voice::subscription_voice_over(&home);
    }
    app.pc.subscription_over(app);
    cloud.give_back_duowave();
    app.pc.cloud_moved(app);
    app.availability.recheck();
}
