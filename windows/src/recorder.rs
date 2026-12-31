use std::slice;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use masry_dictate::flow::Notice;
use masry_dictate::level::level;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE,
    IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, eCapture, eConsole,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

use crate::events::{Event, Sender};

const SAMPLE_RATE: u32 = 16_000;
const SAMPLE_SIZE: u16 = size_of::<f32>() as u16;
/// 0.2 s in the 100 ns units of `IAudioClient::Initialize`.
const BUFFER_DURATION: i64 = 2_000_000;
/// A lost microphone may stop signalling packets, so the stream is also checked this often.
const PACKET_TIMEOUT_MS: u32 = 500;

/// Where Windows keeps its microphone privacy switches: the one for the PC, the user's and the user's for desktop apps.
/// The keys aren't documented; one that is missing counts as allowed.
const CONSENTS: [(HKEY, PCWSTR); 3] = [
    (
        HKEY_LOCAL_MACHINE,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone"),
    ),
    (
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone"),
    ),
    (
        HKEY_CURRENT_USER,
        w!(
            "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone\\NonPackaged"
        ),
    ),
];
const DENIED: PCWSTR = w!("Deny");

/// An auto-reset event.
struct Signal(HANDLE);

// SAFETY: a kernel handle can be used from any thread.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Signal {
    fn new() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A capture endpoint, by its stored ID and the name Windows shows.
pub struct Microphone {
    pub id: String,
    pub name: String,
}

impl Microphone {
    /// The connected ones, on a thread that has initialized COM.
    pub fn active() -> Vec<Self> {
        Self::enumerate().unwrap_or_default()
    }

    /// The name of the endpoint `id`, which Windows remembers while it isn't connected.
    pub fn name(id: &str) -> Option<String> {
        device_name(&unsafe { enumerator().ok()?.GetDevice(&HSTRING::from(id)) }.ok()?).ok()
    }

    fn enumerate() -> Result<Vec<Self>> {
        unsafe {
            let (devices, count) = active_endpoints()?;
            (0..count)
                .map(|index| {
                    let device = devices.Item(index)?;
                    let id = device.GetId()?;
                    let microphone = id.to_string().map(|id| (id, device_name(&device)));
                    CoTaskMemFree(Some(id.0.cast()));
                    let (id, name) = microphone?;
                    Ok(Self { id, name: name? })
                })
                .collect()
        }
    }
}

/// What stands between the app and recording.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MicrophoneAccess {
    /// A microphone is connected.
    pub is_connected: bool,
    /// The privacy settings of Windows let desktop apps use it.
    pub is_allowed: bool,
}

impl MicrophoneAccess {
    pub fn check() -> Self {
        let is_denied = |(root, key)| {
            let mut value = [0_u16; 8];
            let mut size = size_of_val(&value) as u32;
            let data = Some(value.as_mut_ptr().cast());
            unsafe { RegGetValueW(root, key, w!("Value"), RRF_RT_REG_SZ, None, data, Some(&mut size)) }.is_ok()
                && value.starts_with(unsafe { DENIED.as_wide() })
        };
        Self {
            is_connected: active_endpoints().is_ok_and(|(_, count)| count > 0),
            is_allowed: !CONSENTS.into_iter().any(is_denied),
        }
    }
}

/// A recording in progress on its own thread, kept in memory. The thread sends `Listening` with the first audio, then
/// `Recorded` after the stop, or `RecordingFailed` if the microphone didn't open.
pub struct Recording {
    stop: Arc<Signal>,
    level: Arc<AtomicU32>,
}

impl Recording {
    /// `microphone` is an endpoint ID, or `None` for the default one.
    pub fn start(id: u64, microphone: Option<String>, events: Sender) -> Result<Self> {
        let recording = Self { stop: Arc::new(Signal::new()?), level: Arc::default() };
        let (stop, level) = (recording.stop.clone(), recording.level.clone());
        thread::spawn(move || {
            events.send(match open(microphone) {
                Ok(stream) => {
                    Event::Recorded { id, samples: stream.record(&stop, &level, || Event::Listening { id }, events) }
                }
                Err(notice) => Event::RecordingFailed { id, notice },
            });
        });
        Ok(recording)
    }

    pub fn stop(self) {
        let _ = unsafe { SetEvent(self.stop.0) };
    }

    /// Current loudness, 0 (silence) to 1 (loud speech).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

/// A started capture stream, converted by Windows to 16 kHz mono.
struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    packet: Signal,
}

impl Stream {
    fn new(device: &IMMDevice) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(SAMPLE_SIZE),
            nBlockAlign: SAMPLE_SIZE,
            wBitsPerSample: SAMPLE_SIZE * 8,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_DURATION, 0, &format, None)?;
            let packet = Signal::new()?;
            client.SetEventHandle(packet.0)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, packet })
        }
    }

    /// Records until `stop`; a microphone lost before that keeps what arrived.
    fn record(self, stop: &Signal, meter: &AtomicU32, listening: impl Fn() -> Event, events: Sender) -> Vec<f32> {
        let mut samples = Vec::new();
        loop {
            let signal = unsafe { WaitForMultipleObjects(&[stop.0, self.packet.0], false, PACKET_TIMEOUT_MS) };
            let start = samples.len();
            let read = self.read(&mut samples);
            if start == 0 && !samples.is_empty() {
                events.send(listening());
            }
            meter.store(level(&samples[start..]).to_bits(), Ordering::Relaxed);
            if signal == WAIT_OBJECT_0 {
                break;
            }
            if read.is_err() {
                unsafe { WaitForSingleObject(stop.0, INFINITE) };
                break;
            }
        }
        let _ = unsafe { self.client.Stop() };
        samples
    }

    /// Appends the packets that have arrived to `samples`.
    fn read(&self, samples: &mut Vec<f32>) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let length = frames as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    samples.resize(samples.len() + length, 0.0);
                } else {
                    samples.extend_from_slice(slice::from_raw_parts(data.cast::<f32>(), length));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// The connected microphones and how many there are.
fn active_endpoints() -> Result<(IMMDeviceCollection, u32)> {
    unsafe {
        let devices = enumerator()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let count = devices.GetCount()?;
        Ok((devices, count))
    }
}

fn device_name(device: &IMMDevice) -> Result<String> {
    Ok(unsafe { device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)? }.to_string())
}

fn open(microphone: Option<String>) -> std::result::Result<Stream, Notice> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator = enumerator().map_err(|_| Notice::MicrophoneFailed)?;
        let device = match microphone {
            Some(id) => enumerator
                .GetDevice(&HSTRING::from(id))
                .ok()
                .filter(|device| device.GetState().is_ok_and(|state| state == DEVICE_STATE_ACTIVE))
                .ok_or(Notice::MicrophoneNotConnected)?,
            None => enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(|_| Notice::NoMicrophone)?,
        };
        Stream::new(&device).map_err(|error: Error| match error.code() {
            E_ACCESSDENIED => Notice::MicrophoneBlocked,
            _ => Notice::MicrophoneFailed,
        })
    }
}
