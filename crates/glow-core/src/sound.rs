//! What the speakers play, as a few numbers for the lights: how loud, how much of each pitch, and when the beats fell.
//! The sound is measured in memory and thrown away.

use std::collections::VecDeque;

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};

pub const BANDS: usize = 16;
const WINDOW: usize = 2048;
/// Seconds that must lie between two beats. It also keeps the lights from flashing faster than about three times a second.
const BEAT_GAP: f32 = 0.32;
const LONG_AGO: f32 = 1000.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// 0 to 1, measured against how loud it was in the last seconds.
    pub level: f32,
    pub bass: f32,
    /// From low to high.
    pub bands: [f32; BANDS],
    /// Seconds since the last beats, the latest first.
    pub beats: [f32; 4],
    pub count: u32,
}

impl Default for Sound {
    fn default() -> Sound {
        Sound { level: 0., bass: 0., bands: [0.; BANDS], beats: [LONG_AGO; 4], count: 0 }
    }
}

impl Sound {
    /// A steady made-up tune, for previews while nothing listens.
    pub fn demo(t: f32) -> Sound {
        const BEAT: f32 = 0.5;
        let t = t.max(0.);
        let count = (t / BEAT) as u32;
        let age = t - count as f32 * BEAT;
        let kick = (-5. * age).exp();
        let band = |i: usize| {
            let own = ((t * (1.3 + i as f32 * 0.37)).sin() * 0.5 + 0.5) * 0.7;
            if i < 4 { kick.max(own * 0.4) } else { own }
        };
        Sound {
            level: 0.35 + 0.55 * kick,
            bass: kick,
            bands: std::array::from_fn(band),
            beats: std::array::from_fn(|i| age + i as f32 * BEAT),
            count,
        }
    }
}

/// In-place fast Fourier transform; the length is a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let turn = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (turn * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

/// Turns samples into a [`Sound`].
pub struct Ear {
    rate: f32,
    recent: VecDeque<f32>,
    /// The loudest band lately: everything is measured against it, so quiet music moves the lights as well.
    peak: f32,
    usual_bass: f32,
    last_bass: f32,
    now: Sound,
}

impl Ear {
    pub fn new(rate: u32) -> Ear {
        Ear { rate: rate as f32, recent: vec![0.; WINDOW].into(), peak: 0., usual_bass: 0., last_bass: 0., now: Sound::default() }
    }

    fn raw_bands(&self) -> [f32; BANDS] {
        let mut re: Vec<f32> = self
            .recent
            .iter()
            .enumerate()
            .map(|(i, s)| s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos()))
            .collect();
        let mut im = vec![0.; WINDOW];
        fft(&mut re, &mut im);
        // 40 Hz to 12 kHz in equal steps for the ear
        let edge = |b: usize| ((40. * 300f32.powf(b as f32 / BANDS as f32)) * WINDOW as f32 / self.rate) as usize;
        std::array::from_fn(|b| {
            let from = edge(b).max(1);
            let to = edge(b + 1).max(from + 1).min(WINDOW / 2);
            let loudest = (from..to).map(|i| re[i].hypot(im[i])).fold(0., f32::max);
            // music has much less in the high notes
            loudest * 4. / WINDOW as f32 * (1. + b as f32 * 0.35)
        })
    }

    /// Takes what was heard in the last `dt` seconds.
    pub fn hear(&mut self, samples: &[f32], dt: f32) -> Sound {
        for s in samples {
            self.recent.push_back(if s.is_finite() { *s } else { 0. });
        }
        // a loopback of silence sends nothing at all
        let missing = ((dt * self.rate) as usize).saturating_sub(samples.len());
        if samples.is_empty() {
            self.recent.extend(std::iter::repeat_n(0., missing.min(WINDOW)));
        }
        let extra = self.recent.len() - WINDOW;
        self.recent.drain(..extra);

        let raw = self.raw_bands();
        let loudest = raw.iter().copied().fold(0., f32::max);
        self.peak = loudest.max(self.peak * (-dt / 6.).exp());
        let of_peak = |v: f32| if self.peak < 0.0005 { 0. } else { (v / self.peak).clamp(0., 1.).powf(0.8) };
        let fall = (-dt * 7.).exp();
        // up at once, down slowly
        let follow = |old: f32, new: f32| new.max(old * fall);

        let bass = raw[..4].iter().copied().fold(0., f32::max);
        let s = &mut self.now;
        for (b, r) in s.bands.iter_mut().zip(raw) {
            *b = follow(*b, of_peak(r));
        }
        s.bass = follow(s.bass, of_peak(bass));
        s.level = follow(s.level, of_peak(raw.iter().sum::<f32>() / BANDS as f32 * 2.));
        s.beats.iter_mut().for_each(|b| *b = (*b + dt).min(LONG_AGO));
        // a beat is where the bass rises, not where it is already loud
        if bass > self.last_bass * 1.1 && bass > self.usual_bass * 1.4 && of_peak(bass) > 0.35 && s.beats[0] >= BEAT_GAP {
            s.beats.rotate_right(1);
            s.beats[0] = 0.;
            s.count = s.count.wrapping_add(1);
        }
        self.last_bass = bass;
        self.usual_bass += (bass - self.usual_bass) * (1. - (-dt / 0.6).exp());
        *s
    }
}

/// Listens to the default output device. Made and used on one thread.
pub struct Listener {
    devices: IMMDeviceEnumerator,
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    channels: usize,
    pub rate: u32,
}

impl Listener {
    pub fn open() -> windows::core::Result<Listener> {
        unsafe {
            // already initialised on this thread is fine too
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let (channels, rate, bits) = ((*format).nChannels, (*format).nSamplesPerSec, (*format).wBitsPerSample);
            let made = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, format, None);
            CoTaskMemFree(Some(format.cast()));
            made?;
            // Windows mixes in 32-bit floats
            if bits != 32 || channels == 0 || rate == 0 {
                return Err(windows::core::Error::from(windows::Win32::Media::Audio::AUDCLNT_E_UNSUPPORTED_FORMAT));
            }
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Listener { id: id_of(&device), devices, client, capture, channels: channels.into(), rate })
        }
    }

    /// Whether the user still listens to this device.
    pub fn is_current(&self) -> bool {
        unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eConsole) }.is_ok_and(|d| id_of(&d) == self.id)
    }

    /// Everything that came since the last call, all channels in one.
    pub fn take(&mut self, out: &mut Vec<f32>) -> windows::core::Result<()> {
        out.clear();
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let n = frames as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    out.resize(out.len() + n, 0.);
                } else {
                    let all = std::slice::from_raw_parts(data.cast::<f32>(), n * self.channels);
                    out.extend(all.chunks_exact(self.channels).map(|c| c.iter().sum::<f32>() / self.channels as f32));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

fn id_of(d: &IMMDevice) -> String {
    unsafe {
        let Ok(p) = d.GetId() else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const STEP: usize = 1600;
    const DT: f32 = STEP as f32 / RATE as f32;

    fn tone(hz: f32, k: usize, loud: f32) -> Vec<f32> {
        (0..STEP).map(|i| loud * (std::f32::consts::TAU * hz * (k * STEP + i) as f32 / RATE as f32).sin()).collect()
    }

    fn hottest(hz: f32, loud: f32) -> usize {
        let mut ear = Ear::new(RATE);
        let s = (0..10).map(|k| ear.hear(&tone(hz, k, loud), DT)).last().unwrap();
        (0..BANDS).max_by(|a, b| s.bands[*a].total_cmp(&s.bands[*b])).unwrap()
    }

    #[test]
    fn low_notes_are_low_and_high_notes_high_however_loud() {
        for loud in [0.02, 0.8] {
            assert!(hottest(60., loud) <= 2);
            assert!((6..=10).contains(&hottest(900., loud)), "{}", hottest(900., loud));
            assert!(hottest(9000., loud) >= 14);
        }
    }

    #[test]
    fn beats_are_counted_and_a_steady_tone_has_none() {
        // two kicks a second for five seconds
        let mut ear = Ear::new(RATE);
        for k in 0..150 {
            let kick = (-(((k % 15) as f32) * DT) * 14.).exp();
            ear.hear(&tone(60., k, kick), DT);
        }
        assert!((9..=11).contains(&ear.now.count), "{}", ear.now.count);
        let mut ear = Ear::new(RATE);
        for k in 0..150 {
            ear.hear(&tone(60., k, 0.5), DT);
        }
        assert!(ear.now.count <= 1);
    }

    #[test]
    fn silence_goes_dark() {
        let mut ear = Ear::new(RATE);
        for k in 0..20 {
            ear.hear(&tone(100., k, 0.5), DT);
        }
        assert!(ear.now.bass > 0.8);
        for _ in 0..60 {
            ear.hear(&[], DT);
        }
        assert!(ear.now.bass < 0.05 && ear.now.level < 0.05, "{:?}", ear.now);
        assert_eq!(Ear::new(RATE).hear(&[f32::NAN; 100], DT).bass, 0.);
    }

    /// Needs something playing: `cargo test -p glow-core hears -- --ignored --nocapture`.
    #[test]
    #[ignore = "listens to the real speakers"]
    fn hears_the_speakers() {
        let mut l = Listener::open().unwrap();
        assert!(l.is_current());
        let (mut ear, mut heard, mut most) = (Ear::new(l.rate), Vec::new(), Sound::default());
        for _ in 0..90 {
            std::thread::sleep(std::time::Duration::from_millis(33));
            l.take(&mut heard).unwrap();
            let s = ear.hear(&heard, 0.033);
            if s.bass >= most.bass {
                most = s;
            }
        }
        println!("{most:?}, {} beats", ear.now.count);
        assert!(most.bass > 0.5);
    }
}
