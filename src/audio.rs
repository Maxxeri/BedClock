use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{fs, path::Path};

pub const TONES: [&str; 9] = ["Sunrise", "Chime", "Beacon", "Aurora", "Pulse", "Morning Bell", "Marimba", "Harp", "Lullaby"];
const RATE: f32 = 44100.0;

/// Synthesized tones: overlapping notes that ring out, so no audio files are bundled.
pub fn tone(name: &str) -> Vec<f32> {
    // notes (Hz), gap between notes (s), decay, overtone ratio, overtone level
    let (notes, gap, decay, ratio, level): (&[f32], f32, f32, f32, f32) = match name {
        "Chime" => (&[880.0, 659.25, 987.77], 0.42, 3.5, 2.0, 0.25),
        "Beacon" => (&[987.77, 987.77], 0.30, 7.0, 2.0, 0.2),
        "Aurora" => (&[392.0, 493.88, 587.33, 783.99], 0.45, 1.8, 2.0, 0.2),
        "Pulse" => (&[659.25, 659.25, 880.0], 0.22, 7.0, 3.0, 0.2),
        "Morning Bell" => (&[523.25, 783.99, 659.25, 1046.5], 0.55, 2.2, 2.76, 0.3),
        "Marimba" => (&[523.25, 659.25, 783.99, 659.25, 880.0, 783.99], 0.20, 9.0, 4.0, 0.3),
        "Harp" => (&[261.63, 329.63, 392.0, 523.25, 659.25, 783.99, 1046.5], 0.14, 2.5, 2.0, 0.35),
        "Lullaby" => (&[659.25, 587.33, 523.25, 392.0], 0.60, 2.0, 2.0, 0.1),
        _ => (&[523.25, 659.25, 783.99, 1046.5], 0.38, 2.5, 2.0, 0.22),
    };
    // one and a half seconds of tail leaves a breath before the loop restarts
    let len = ((notes.len() as f32 * gap + 1.5) * RATE) as usize;
    let mut out = vec![0.0f32; len];
    for (n, &f) in notes.iter().enumerate() {
        let start = (n as f32 * gap * RATE) as usize;
        for (i, s) in out[start..].iter_mut().enumerate() {
            let t = i as f32 / RATE;
            let w = t * f * std::f32::consts::TAU;
            *s += (w.sin() + level * (w * ratio).sin() * (-decay * t).exp()) * (-decay * t).exp() * (t * 200.0).min(1.0) * 0.28;
        }
    }
    out
}

pub fn open_fx() -> Option<OutputStream> {
    OutputStreamBuilder::open_default_stream().ok()
}

/// Short soft click for each step of a time wheel.
pub fn tick(out: &OutputStream) {
    let click: Vec<f32> = (0..700)
        .map(|i| {
            let t = i as f32 / RATE;
            (t * 1800.0 * std::f32::consts::TAU).sin() * (-t * 350.0).exp() * 0.35
        })
        .collect();
    out.mixer().add(rodio::buffer::SamplesBuffer::new(1, 44100, click));
}

pub fn list_sounds(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = TONES.iter().map(|s| s.to_string()).collect();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let l = n.to_lowercase();
        if [".mp3", ".wav", ".ogg"].iter().any(|x| l.ends_with(x)) {
            v.push(n);
        }
    }
    v
}

pub fn play_sound(dir: &Path, name: &str, volume: f32) -> Option<(OutputStream, Sink)> {
    let stream = OutputStreamBuilder::open_default_stream().ok()?;
    let sink = Sink::connect_new(stream.mixer());
    let file = fs::File::open(dir.join(name))
        .ok()
        .and_then(|f| Decoder::try_from(f).ok());
    match file {
        Some(d) if !TONES.contains(&name) => sink.append(d.buffered().repeat_infinite()),
        _ => sink.append(rodio::buffer::SamplesBuffer::new(1, 44100, tone(name)).repeat_infinite()),
    }
    sink.set_volume(volume.clamp(0.05, 1.0));
    Some((stream, sink))
}
