//! What the helpers take of the gateway once it is built (step В0 of docs/plans/modular-gateway.md): where a linked
//! helper's own requests (`up`) go. The built-in helper's questions to the parts made after it and the link door's
//! parts are the computer's (src/computer, `attach`). Each holds the gateway weakly, as the helpers always did: the gateway holds them, and a strong
//! hold back would keep it from ever ending — the desktop app starts it again in its process.
use std::sync::{Arc, Weak};

use crate::app::App;

/// The helpers given what they take of the gateway, once it is built (`App::build`).
pub fn attach(app: &Arc<App>) {
    // A linked helper's own requests (`up`) go into this gateway's routes (stage 7 of home-setup-flow), as the person
    // they name.
    let weak = Arc::downgrade(app);
    let gate: Weak<dyn crate::platform::http::Gate> = weak.clone();
    let router = Arc::new(move || {
        let app = weak.upgrade()?;
        // The main port's own routes while it serves: a set of its own for each link would take megabytes.
        let served = app.served.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).upgrade();
        Some(served.map_or_else(|| crate::app::router(app.clone()), |routes| (*routes).clone()))
    });
    app.helpers.attach(crate::helpers::UpWay { router, gate });
    // Which device of the home does a step of a phrase, for its way on the scheme (docs/plans/home-scheme.md).
    let weak = Arc::downgrade(app);
    app.requests.set_doers(Arc::new(move |phase, what| {
        let parts: crate::helpers::Parts = crate::platform::http::Provides::provide(&*weak.upgrade()?);
        crate::helpers::now::doer(&parts, phase, what)
    }));
    // A relay key the DuoWave site's sign-in brings pairs with the relay of «Внешний пульт» here
    // (docs/plans/self-host-site-connect-prompt.md).
    let weak = Arc::downgrade(app);
    let parts = Arc::new(move || weak.upgrade().map(|app| crate::platform::http::Provides::provide(&*app)));
    app.oauth.set_outside(Arc::new(crate::helpers::routes::RelayConnector::new(parts)));
}
