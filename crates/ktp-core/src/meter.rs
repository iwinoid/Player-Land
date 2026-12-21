//! Post-EQ signal monitoring. Only the measurement channels pass through the
//! filter bank. The original left and right are routed straight to the output.
use crate::{EQ_BANDS, EQ_FREQS, mpv::Client};
use std::{collections::VecDeque, fmt::Write};

const COUNT: &str = "astats=metadata=1:measure_perchannel=none:measure_overall=Number_of_samples";

pub(crate) fn filter(rate: Option<u32>, channels: Option<u8>) -> String {
    let (Some(rate), Some(count @ (1 | 2))) = (rate, channels) else {
        // Never remap an unknown or surround layout to stereo for a visual effect.
        return format!(
            "@land:lavfi=[{COUNT},astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level]"
        );
    };
    let slots = [
        "FC", "LFE", "BL", "BR", "SL", "SR", "TFL", "TFR", "TBL", "TBR",
    ];
    let (input, mix, output) = if count == 2 {
        ("FL=c0|FR=c1", "0.5*c0+0.5*c1", "stereo|FL=c0|FR=c1")
    } else {
        ("FL=c0|FR=c0", "c0", "mono|c0=c0")
    };
    let mut graph = format!("@land:lavfi=[pan=7.1.4|{input}");
    for (slot, freq) in slots.iter().zip(EQ_FREQS) {
        let source = if freq * 2 < rate { mix } else { "0*c0" };
        write!(graph, "|{slot}={source}").unwrap();
    }
    for (slot, freq) in slots.iter().zip(EQ_FREQS) {
        if freq * 2 < rate {
            write!(graph, ",bandpass=f={freq}:t=q:w=1.45:c={slot}").unwrap();
        }
    }
    write!(graph,",{COUNT},astats=metadata=1:reset=1:measure_perchannel=RMS_level:measure_overall=none,pan={output}]").unwrap();
    graph
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct MusicLevels {
    pub energy: f32,
    /// Low to high in the same octave spacing as EQ_FREQS.
    pub bands: [f32; EQ_BANDS],
}

impl MusicLevels {
    fn read(metadata: &str, rate: u32) -> Option<(f64, Self)> {
        // mpv returns a flat JSON map of numeric strings. Read all bands in one
        // property access so they have the same sample timestamp.
        let mut count = None;
        let mut db = [f32::NEG_INFINITY; EQ_BANDS + 2];
        let mut overall = None;
        for pair in metadata.trim_matches(['{', '}']).split(',') {
            let (key, value) = pair.split_once(':')?;
            let key = key.trim().trim_matches('"').strip_prefix("lavfi.astats.")?;
            let value = value.trim().trim_matches('"');
            if key == "Overall.Number_of_samples" {
                count = value.parse::<f64>().ok();
            } else if key == "Overall.RMS_level" {
                overall = value.parse::<f32>().ok();
            } else if let Some(channel) = key.strip_suffix(".RMS_level") {
                let index = channel.parse::<usize>().ok()?.checked_sub(1)?;
                *db.get_mut(index)? = value.parse().ok()?;
            }
        }
        let end = count? / f64::from(rate);
        if !end.is_finite() || end <= 0. {
            return None;
        }
        let scale = |n: f32| {
            if n.is_finite() {
                ((n + 58.) / 48.).clamp(0., 1.).powi(2)
            } else {
                0.
            }
        };
        let energy = scale(overall.unwrap_or_else(|| db[0].max(db[1])));
        let bands = if overall.is_some() {
            [energy; EQ_BANDS]
        } else {
            std::array::from_fn(|i| {
                // Ease the treble rolloff typical of mastered music.
                scale(db[i + 2] + 1.1 * i as f32)
            })
        };
        Some((end, Self { energy, bands }))
    }
}

#[derive(Default)]
pub(crate) struct Meter {
    origin: f64,
    lead: f64,
    decoded: f64,
    last_time: f64,
    pending: VecDeque<(f64, MusicLevels)>,
    levels: MusicLevels,
}

impl Meter {
    pub fn new(time: f64, lead: f64) -> Self {
        Self {
            origin: time,
            lead,
            last_time: time,
            ..Self::default()
        }
    }

    pub fn sample(&mut self, client: &Client, now: f64, rate: u32) -> MusicLevels {
        let reading = client
            .property("af-metadata/land")
            .and_then(|data| MusicLevels::read(&data, rate));
        self.advance(now, reading)
    }

    fn advance(&mut self, now: f64, reading: Option<(f64, MusicLevels)>) -> MusicLevels {
        if self.decoded > 0. && (now < self.last_time - 0.025 || now > self.last_time + 1.) {
            *self = Self::new(now, self.lead);
        }
        let dt = (now - self.last_time).clamp(0., 0.5) as f32;
        self.last_time = now;
        let decay = (-dt / 0.19).exp();
        for value in std::iter::once(&mut self.levels.energy).chain(&mut self.levels.bands) {
            *value *= decay;
            if *value < 0.001 {
                *value = 0.;
            }
        }

        if let Some((end, block)) = reading
            && end != self.decoded
        {
            // While replacing af, libmpv may still return the previous graph's stats.
            if self.decoded == 0. && now == self.origin && end > self.lead + 0.15 {
                return self.levels;
            }
            // Queue decoded samples against the playback clock. Seeking can also
            // restart the filter counter independently of the media clock.
            if self.decoded == 0.
                || end < self.decoded
                || self.origin + end < now - 0.15
                || self.origin + end > now + 1.5
            {
                self.pending.clear();
                self.origin = now + self.lead - end;
            }
            self.decoded = end;
            self.pending.push_back((self.origin + end, block));
        }
        while self.pending.front().is_some_and(|(t, _)| *t <= now + 0.055) {
            let (_, block) = self.pending.pop_front().unwrap();
            self.levels.energy = self.levels.energy.max(block.energy);
            for (band, value) in self.levels.bands.iter_mut().zip(block.bands) {
                *band = band.max(value);
            }
        }
        self.levels
    }
}
