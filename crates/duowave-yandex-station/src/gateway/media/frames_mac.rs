//! A film's frames by a Mac's own means (AVFoundation, `AVAssetImageGenerator`): what the system plays it also cuts,
//! with nothing to install. The frame is the one shown at the second asked, turned as the camera held it.

use std::path::Path;

use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSData, NSDictionary, NSSize, NSString, NSURL};

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}
#[link(name = "AppKit", kind = "framework")]
extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageRelease(image: *mut Image);
}

/// Core Media's time (`CMTime`): `value / timescale` seconds.
#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]);
}

unsafe impl RefEncode for Time {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Time::ENCODING);
}

impl Time {
    /// `kCMTimeFlags_Valid`.
    const VALID: u32 = 1;
    const SCALE: i32 = 600;

    fn of(seconds: f64) -> Time {
        let value = (seconds.max(0.0) * f64::from(Time::SCALE)).round() as i64;
        Time { value, timescale: Time::SCALE, flags: Time::VALID, epoch: 0 }
    }
}

/// `CGImage`.
#[repr(C)]
struct Image {
    _hidden: [u8; 0],
}

unsafe impl RefEncode for Image {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

/// `NSBitmapImageFileTypeJPEG`.
const JPEG: usize = 3;

/// The frames at these seconds, `side` pixels at most on the longer side; none where the system gives none.
pub fn frames(film: &Path, at: &[f64], side: u32) -> Vec<Option<Vec<u8>>> {
    autoreleasepool(|_| {
        let Some(generator) = generator(film, side) else { return vec![None; at.len()] };
        at.iter().map(|at| frame(&generator, *at)).collect()
    })
}

fn generator(film: &Path, side: u32) -> Option<Retained<AnyObject>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(film.to_str()?));
    let none: Option<&NSDictionary> = None;
    let most = NSSize::new(f64::from(side), f64::from(side));
    // SAFETY: the classes and the selectors are AVFoundation's own since macOS 10.7, with these arguments; what they
    // return is retained here, and nothing of it leaves this thread.
    unsafe {
        let film: Option<Retained<AnyObject>> = msg_send![class!(AVURLAsset), URLAssetWithURL: &*url, options: none];
        let generator: Option<Retained<AnyObject>> =
            msg_send![class!(AVAssetImageGenerator), assetImageGeneratorWithAsset: &*film?];
        let generator = generator?;
        let _: () = msg_send![&*generator, setAppliesPreferredTrackTransform: Bool::YES];
        let _: () = msg_send![&*generator, setMaximumSize: most];
        let _: () = msg_send![&*generator, setRequestedTimeToleranceBefore: Time::of(0.0)];
        let _: () = msg_send![&*generator, setRequestedTimeToleranceAfter: Time::of(0.0)];
        Some(generator)
    }
}

fn frame(generator: &AnyObject, at: f64) -> Option<Vec<u8>> {
    let (actual, error): (*mut Time, *mut *mut AnyObject) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the image comes with a count of its own (`copy…`) and is let go of below; the bitmap keeps its own.
    unsafe {
        let image: *mut Image = msg_send![generator, copyCGImageAtTime: Time::of(at), actualTime: actual, error: error];
        if image.is_null() {
            return None;
        }
        let bitmap: Allocated<AnyObject> = msg_send![class!(NSBitmapImageRep), alloc];
        let bitmap: Option<Retained<AnyObject>> = msg_send![bitmap, initWithCGImage: image];
        CGImageRelease(image);
        let nothing = NSDictionary::<NSString, AnyObject>::new();
        let data: Option<Retained<NSData>> = msg_send![&*bitmap?, representationUsingType: JPEG, properties: &*nothing];
        data.map(|data| data.to_vec()).filter(|bytes| !bytes.is_empty())
    }
}
