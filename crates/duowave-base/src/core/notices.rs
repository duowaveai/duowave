//! What the home's admins must hear (docs/plans/self-host-stage3.md, 2.6): a sign-in from outside on a new device, an
//! outside sign-in locked after wrong codes, someone else on the relay's link of this home. The parts below the outbox
//! say it here; the gateway passes it on to the outbox, one item for each admin, in the chat and on the phone.

/// What the home says of itself to the people who run it, once (docs/plans/cloud-subscription.md, stage 3: a budget
/// of the account at DuoWave near its end, spent, bought, full again). Aloud where a device near the person is free,
/// else in the chat and on the phone. The gateway passes it on to the outbox, one item for each admin.
pub trait HomeNotices: Send + Sync {
    /// `key`: the thread the notices of one kind share; `idem`: the same notice said twice is one item.
    fn tell_home(&self, key: &str, idem: &str, text: &str);
}

/// The admins' notices, as the gateway sets them up.
pub trait AdminNotices: Send + Sync {
    /// `key`: the thread the notices of one kind share; `idem`: the same notice said twice is one item.
    fn tell_admins(&self, key: &str, idem: &str, text: &str);
}
