//! macOS system audio through a Core Audio process tap (macOS 14.2+).
//!
//! Steps, following Apple's "Capturing system audio with Core Audio taps":
//! 1. Describe a private, unmuted, global stereo tap (every process).
//! 2. Create the tap. The first time, macOS asks for the
//!    "System Audio Recording" permission (NSAudioCaptureUsageDescription).
//! 3. Wrap the tap in a private aggregate device clocked by the default output.
//! 4. Run an IOProc block on the aggregate device and downmix to mono.
//!
//! If the permission is denied, the tap still delivers buffers, but they are
//! silent. Callers detect that with [`crate::rms`].

use std::ffi::{CStr, c_void};
use std::ptr::{self, NonNull};
use std::sync::Mutex;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, Message};
use objc2_core_audio::{
    AudioDeviceCreateIOProcIDWithBlock, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID,
    AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice,
    AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, AudioObjectGetPropertyData, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertySelector, CATapDescription, CATapMuteBehavior,
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceIsStackedKey,
    kAudioAggregateDeviceMainSubDeviceKey, kAudioAggregateDeviceNameKey,
    kAudioAggregateDeviceSubDeviceListKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey, kAudioDevicePropertyDeviceUID,
    kAudioDevicePropertyNominalSampleRate, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    kAudioSubDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
    kAudioTapPropertyFormat,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioStreamBasicDescription};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{
    NSArray, NSDictionary, NSNumber, NSOperatingSystemVersion, NSProcessInfo, NSString, NSUUID,
};

use crate::{Capture, CaptureError, Sink, Source, mix::downmix_interleaved};

const FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
const FORMAT_FLAG_NON_INTERLEAVED: u32 = 1 << 5;

type IoBlock = RcBlock<
    dyn Fn(
        NonNull<objc2_core_audio_types::AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<objc2_core_audio_types::AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<objc2_core_audio_types::AudioTimeStamp>,
    ),
>;

struct TapCapture {
    tap_id: AudioObjectID,
    aggregate_id: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    sample_rate: u32,
    // Kept alive for as long as Core Audio may call them.
    _block: IoBlock,
    _queue: DispatchRetained<DispatchQueue>,
}

// The block and queue are only touched again in Drop, after the device has
// been stopped and the IOProc destroyed, so moving the handle is sound.
unsafe impl Send for TapCapture {}

impl Capture for TapCapture {
    fn source(&self) -> Source {
        Source::System
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

impl Drop for TapCapture {
    fn drop(&mut self) {
        unsafe {
            AudioDeviceStop(self.aggregate_id, self.proc_id);
            AudioDeviceDestroyIOProcID(self.aggregate_id, self.proc_id);
            AudioHardwareDestroyAggregateDevice(self.aggregate_id);
            AudioHardwareDestroyProcessTap(self.tap_id);
        }
    }
}

pub fn start(sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    if !os_at_least(14, 2) {
        return Err(CaptureError::UnsupportedOs);
    }
    unsafe { start_tap(sink) }
}

fn os_at_least(major: isize, minor: isize) -> bool {
    let version = NSOperatingSystemVersion {
        majorVersion: major,
        minorVersion: minor,
        patchVersion: 0,
    };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(version)
}

unsafe fn start_tap(sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    unsafe {
        // 1-2. Global stereo tap of every process, private to us, not muting playback.
        let description = CATapDescription::initStereoGlobalTapButExcludeProcesses(
            CATapDescription::alloc(),
            &NSArray::new(),
        );
        description.setName(&NSString::from_str("nalialia"));
        description.setPrivate(true);
        description.setMuteBehavior(CATapMuteBehavior::Unmuted);

        let mut tap_id: AudioObjectID = 0;
        check(
            AudioHardwareCreateProcessTap(Some(&description), &mut tap_id),
            "create process tap",
        )?;
        let tap_uid = description.UUID().UUIDString();

        // From here on, clean up the tap on any error.
        let fail = |e: CaptureError| {
            AudioHardwareDestroyProcessTap(tap_id);
            e
        };

        let format: AudioStreamBasicDescription =
            get_property(tap_id, kAudioTapPropertyFormat).map_err(fail)?;
        let output_uid = default_output_uid().map_err(fail)?;

        // 3. Private aggregate device: default output as clock, tap as input.
        let sub_device = dict(&[(kAudioSubDeviceUIDKey, obj(&*output_uid))]);
        let true_num = NSNumber::new_bool(true);
        let false_num = NSNumber::new_bool(false);
        let sub_tap = dict(&[
            (kAudioSubTapUIDKey, obj(&*tap_uid)),
            (kAudioSubTapDriftCompensationKey, obj(&*true_num)),
        ]);
        let sub_devices = NSArray::from_retained_slice(&[sub_device]);
        let taps = NSArray::from_retained_slice(&[sub_tap]);
        let aggregate_uid = NSUUID::new().UUIDString();
        let aggregate_name = NSString::from_str("nalialia meeting audio");
        let aggregate = dict(&[
            (kAudioAggregateDeviceNameKey, obj(&*aggregate_name)),
            (kAudioAggregateDeviceUIDKey, obj(&*aggregate_uid)),
            (kAudioAggregateDeviceMainSubDeviceKey, obj(&*output_uid)),
            (kAudioAggregateDeviceIsPrivateKey, obj(&*true_num)),
            (kAudioAggregateDeviceIsStackedKey, obj(&*false_num)),
            (kAudioAggregateDeviceTapAutoStartKey, obj(&*true_num)),
            (kAudioAggregateDeviceSubDeviceListKey, obj(&*sub_devices)),
            (kAudioAggregateDeviceTapListKey, obj(&*taps)),
        ]);
        // NSDictionary is toll-free bridged to CFDictionary.
        let cf_dict = &*(Retained::as_ptr(&aggregate) as *const CFDictionary);

        let mut aggregate_id: AudioObjectID = 0;
        check(
            AudioHardwareCreateAggregateDevice(cf_dict, NonNull::from(&mut aggregate_id)),
            "create aggregate device",
        )
        .map_err(fail)?;

        // 4. IOProc on our own serial queue; downmix every buffer to mono.
        let channels = format.mChannelsPerFrame.max(1) as usize;
        let non_interleaved = format.mFormatFlags & FORMAT_FLAG_NON_INTERLEAVED != 0;
        if format.mFormatFlags & FORMAT_FLAG_IS_FLOAT == 0 || format.mBitsPerChannel != 32 {
            AudioHardwareDestroyAggregateDevice(aggregate_id);
            return Err(fail(CaptureError::Backend(format!(
                "unexpected tap format: flags {:#x}, {} bits",
                format.mFormatFlags, format.mBitsPerChannel
            ))));
        }

        let state = Mutex::new((sink, Vec::<f32>::new()));
        let block: IoBlock = RcBlock::new(
            move |_now, input: NonNull<AudioBufferList>, _in_time, _out, _out_time| {
                let Ok(mut guard) = state.try_lock() else {
                    return;
                };
                let (sink, mono) = &mut *guard;
                mono.clear();
                mix_buffer_list(input.as_ref(), channels, non_interleaved, mono);
                if !mono.is_empty() {
                    sink(mono);
                }
            },
        );
        let queue = DispatchQueue::new("app.nalialia.capture.system", None);

        let mut proc_id: AudioDeviceIOProcID = None;
        let status = AudioDeviceCreateIOProcIDWithBlock(
            NonNull::from(&mut proc_id),
            aggregate_id,
            Some(&queue),
            RcBlock::as_ptr(&block),
        );
        if let Err(e) = check(status, "create IOProc") {
            AudioHardwareDestroyAggregateDevice(aggregate_id);
            return Err(fail(e));
        }
        if let Err(e) = check(AudioDeviceStart(aggregate_id, proc_id), "start device") {
            AudioDeviceDestroyIOProcID(aggregate_id, proc_id);
            AudioHardwareDestroyAggregateDevice(aggregate_id);
            return Err(fail(e));
        }

        // The tap is resampled to the aggregate device's clock, which follows
        // the default output. That rate can differ from the tap format (e.g.
        // 16 kHz while a Bluetooth headset is in call mode), so read it here.
        let device_rate: f64 =
            get_property(aggregate_id, kAudioDevicePropertyNominalSampleRate).unwrap_or(0.0);
        let sample_rate = if device_rate > 0.0 {
            device_rate
        } else {
            format.mSampleRate
        };

        Ok(Box::new(TapCapture {
            tap_id,
            aggregate_id,
            proc_id,
            sample_rate: sample_rate.round() as u32,
            _block: block,
            _queue: queue,
        }))
    }
}

/// Downmixes an AudioBufferList of 32-bit floats to mono.
unsafe fn mix_buffer_list(
    list: &AudioBufferList,
    channels: usize,
    non_interleaved: bool,
    out: &mut Vec<f32>,
) {
    let buffers: &[AudioBuffer] =
        unsafe { std::slice::from_raw_parts(list.mBuffers.as_ptr(), list.mNumberBuffers as usize) };
    let as_f32 = |b: &AudioBuffer| -> &[f32] {
        if b.mData.is_null() {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(b.mData as *const f32, b.mDataByteSize as usize / 4) }
    };

    if non_interleaved && buffers.len() > 1 {
        // One buffer per channel: average them sample by sample.
        let frames = buffers.iter().map(|b| as_f32(b).len()).min().unwrap_or(0);
        let scale = 1.0 / buffers.len() as f32;
        out.extend((0..frames).map(|i| buffers.iter().map(|b| as_f32(b)[i]).sum::<f32>() * scale));
    } else if let Some(first) = buffers.first() {
        let per_buffer = (first.mNumberChannels as usize).max(1).min(channels.max(1));
        downmix_interleaved(as_f32(first), per_buffer, out);
    }
}

fn default_output_uid() -> Result<Retained<NSString>, CaptureError> {
    let device: AudioObjectID = get_property(
        kAudioObjectSystemObject as AudioObjectID,
        kAudioHardwarePropertyDefaultOutputDevice,
    )?;
    if device == 0 {
        return Err(CaptureError::NoDevice(Source::System));
    }
    // Returns a retained CFStringRef, toll-free bridged to NSString.
    let raw: *mut c_void = get_property(device, kAudioDevicePropertyDeviceUID)?;
    unsafe { Retained::from_raw(raw as *mut NSString) }
        .ok_or_else(|| CaptureError::Backend("default output device has no UID".into()))
}

fn get_property<T: Copy>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
) -> Result<T, CaptureError> {
    let address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut value = std::mem::MaybeUninit::<T>::zeroed();
    let mut size = std::mem::size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(value.as_mut_ptr() as *mut c_void),
        )
    };
    check(status, "read audio property")?;
    Ok(unsafe { value.assume_init() })
}

fn dict(pairs: &[(&CStr, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<Retained<NSString>> = pairs
        .iter()
        .map(|(k, _)| NSString::from_str(k.to_str().unwrap_or_default()))
        .collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&AnyObject> = pairs.iter().map(|(_, v)| *v).collect();
    NSDictionary::from_slices(&key_refs, &values)
}

fn obj<T: Message>(value: &T) -> &AnyObject {
    // Every Objective-C object is an AnyObject.
    unsafe { &*(value as *const T as *const AnyObject) }
}

fn check(status: i32, what: &str) -> Result<(), CaptureError> {
    if status == 0 {
        Ok(())
    } else {
        Err(CaptureError::Backend(format!(
            "{what} failed (OSStatus {status} / {})",
            fourcc(status)
        )))
    }
}

/// Core Audio errors are usually four-character codes such as 'who?'.
fn fourcc(status: i32) -> String {
    let bytes = status.to_be_bytes();
    if bytes.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
        format!("'{}'", String::from_utf8_lossy(&bytes))
    } else {
        status.to_string()
    }
}
