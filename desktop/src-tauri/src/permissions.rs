//! «Разрешения» (docs/plans/permissions.md), the app's side: the microphone and the notifications as macOS sees them for
//! this app and the system's questions about them, and the guide window beside System Settings (guide.rs, Mac only). The gateway's
//! `permissions` module builds the list; it asks this port for what only the app can tell.

use std::sync::Arc;

use duowave::computer::permissions::{Asked, Item, State, SystemPort};
use tauri::AppHandle;

pub struct AppPermissions {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    app: AppHandle,
}

impl AppPermissions {
    pub fn new(app: AppHandle) -> Arc<AppPermissions> {
        Arc::new(AppPermissions { app })
    }
}

impl SystemPort for AppPermissions {
    fn microphone(&self) -> State {
        microphone()
    }

    fn ask_microphone(&self) -> Asked {
        Box::pin(ask_microphone())
    }

    fn notifications(&self) -> Asked {
        Box::pin(notifications())
    }

    fn ask_notifications(&self) -> Asked {
        Box::pin(ask_notifications())
    }

    fn guide(&self, item: Item, show: bool) {
        #[cfg(target_os = "macos")]
        crate::guide::set(&self.app, item, show);
        #[cfg(not(target_os = "macos"))]
        let _ = (item, show);
    }

    fn guide_after_ask(&self, item: Item) {
        #[cfg(target_os = "macos")]
        crate::guide::set_after_ask(&self.app, item);
        #[cfg(not(target_os = "macos"))]
        let _ = item;
    }
}

/// AVAudioApplication is there from macOS 14; on 13 the app cannot tell (the first capture asks there).
#[cfg(target_os = "macos")]
fn microphone() -> State {
    use objc2::runtime::AnyClass;
    use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission};
    if AnyClass::get(c"AVAudioApplication").is_none() {
        return State::Unknown;
    }
    // SAFETY: the shared instance's read-only property.
    let permission = unsafe { AVAudioApplication::sharedInstance().recordPermission() };
    match permission {
        AVAudioApplicationRecordPermission::Granted => State::Granted,
        AVAudioApplicationRecordPermission::Denied => State::Denied,
        AVAudioApplicationRecordPermission::Undetermined => State::NotAsked,
        _ => State::Unknown,
    }
}

#[cfg(not(target_os = "macos"))]
fn microphone() -> State {
    State::Unknown
}

/// macOS' own window «“DuoWave” запрашивает доступ к микрофону»; the answer once the person clicked. Asked before, it
/// answers at once with what was chosen then.
#[cfg(target_os = "macos")]
async fn ask_microphone() -> State {
    use objc2::runtime::{AnyClass, Bool};
    use objc2_avf_audio::AVAudioApplication;
    if AnyClass::get(c"AVAudioApplication").is_none() {
        return State::Unknown;
    }
    let (send, answer) = tokio::sync::oneshot::channel::<bool>();
    {
        let send = std::sync::Mutex::new(Some(send));
        let block = block2::RcBlock::new(move |granted: Bool| {
            if let Some(send) = send.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
                let _ = send.send(granted.as_bool());
            }
        });
        // SAFETY: a class method with a completion block the system keeps until it calls it.
        unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block) };
    }
    match answer.await {
        Ok(true) => State::Granted,
        Ok(false) => State::Denied,
        Err(_) => microphone(),
    }
}

/// Windows and Linux: no question of the system's own for a desktop program (the gateway reads Windows' switch).
#[cfg(not(target_os = "macos"))]
async fn ask_microphone() -> State {
    State::Unknown
}

/// The notification centre of this app; None when the process is no app bundle (`cargo tauri dev`): the system throws
/// there instead of answering.
#[cfg(target_os = "macos")]
fn notification_center() -> Option<objc2::rc::Retained<objc2_user_notifications::UNUserNotificationCenter>> {
    use objc2_foundation::NSBundle;
    use objc2_user_notifications::UNUserNotificationCenter;
    NSBundle::mainBundle().bundleIdentifier()?;
    objc2::exception::catch(UNUserNotificationCenter::currentNotificationCenter).ok()
}

/// The app's notifications as System Settings has them: asked never, allowed (quiet ones too) or turned off.
#[cfg(target_os = "macos")]
async fn notifications() -> State {
    let Some(answer) = settings_asked() else {
        return State::Unknown;
    };
    match tokio::time::timeout(std::time::Duration::from_secs(2), answer).await {
        Ok(Ok(status)) => notification_state(status),
        _ => State::Unknown,
    }
}

/// The system asked for the app's notification settings; their status comes through the receiver. The centre is no
/// thread's to carry, so it stays in here.
#[cfg(target_os = "macos")]
fn settings_asked() -> Option<tokio::sync::oneshot::Receiver<objc2_user_notifications::UNAuthorizationStatus>> {
    use objc2_user_notifications::{UNAuthorizationStatus, UNNotificationSettings};
    let center = notification_center()?;
    let (send, answer) = tokio::sync::oneshot::channel::<UNAuthorizationStatus>();
    let send = std::sync::Mutex::new(Some(send));
    let block = block2::RcBlock::new(move |settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: the system hands a valid settings object for the call's length.
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        if let Some(send) = send.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            let _ = send.send(status);
        }
    });
    center.getNotificationSettingsWithCompletionHandler(&block);
    Some(answer)
}

#[cfg(target_os = "macos")]
fn notification_state(status: objc2_user_notifications::UNAuthorizationStatus) -> State {
    use objc2_user_notifications::UNAuthorizationStatus;
    match status {
        UNAuthorizationStatus::NotDetermined => State::NotAsked,
        UNAuthorizationStatus::Denied => State::Denied,
        UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional | UNAuthorizationStatus::Ephemeral => {
            State::Granted
        }
        _ => State::Unknown,
    }
}

/// macOS' own question «“DuoWave” хочет присылать уведомления»; the state once the person answered. Asked before, the
/// system answers at once with what was chosen then.
#[cfg(target_os = "macos")]
async fn ask_notifications() -> State {
    let Some(answer) = asked() else { return State::Unknown };
    match answer.await {
        Ok(true) => State::Granted,
        Ok(false) => State::Denied,
        Err(_) => notifications().await,
    }
}

/// The system's question put; the person's yes or no comes through the receiver.
#[cfg(target_os = "macos")]
fn asked() -> Option<tokio::sync::oneshot::Receiver<bool>> {
    use objc2::runtime::Bool;
    use objc2_foundation::NSError;
    use objc2_user_notifications::UNAuthorizationOptions;
    let center = notification_center()?;
    let (send, answer) = tokio::sync::oneshot::channel::<bool>();
    let send = std::sync::Mutex::new(Some(send));
    let block = block2::RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        if let Some(send) = send.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            let _ = send.send(granted.as_bool());
        }
    });
    let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge;
    center.requestAuthorizationWithOptions_completionHandler(options, &block);
    Some(answer)
}

/// Windows and Linux: the gateway reads Windows' switch itself; nothing to ask.
#[cfg(not(target_os = "macos"))]
async fn notifications() -> State {
    State::Unknown
}

#[cfg(not(target_os = "macos"))]
async fn ask_notifications() -> State {
    State::Unknown
}
