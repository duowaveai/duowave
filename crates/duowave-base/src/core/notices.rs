//! What the home's admins must hear (docs/plans/self-host-stage3.md, 2.6): a sign-in from outside on a new device, an
//! outside sign-in locked after wrong codes, someone else on the relay's link of this home. The parts below the outbox
//! say it here; the gateway passes it on to the outbox, one item for each admin, in the chat and on the phone.

/// The admins' notices, as the gateway sets them up.
pub trait AdminNotices: Send + Sync {
    /// `key`: the thread the notices of one kind share; `idem`: the same notice said twice is one item.
    fn tell_admins(&self, key: &str, idem: &str, text: &str);
}
