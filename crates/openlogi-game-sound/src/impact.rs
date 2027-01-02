//! Finds sudden loud moments in a stream of sound.
//!
//! The sound is measured in steps of 5 ms. An impact is a step that is much
//! louder than the quietest of the steps just before it, in the whole sound or
//! in its bass, and not far below the loudest sound heard lately. The first
//! condition leaves out steady sound, such as engines, wind and held notes; the
//! second leaves out small sounds, such as footsteps, at any volume setting.

use openlogi_core::config::GameHaptics;

/// The format the platform code delivers.
pub(crate) const SAMPLE_RATE: u16 = 48_000;
/// Left and right, interleaved.
pub(crate) const CHANNELS: u16 = 2;

/// 5 ms.
const STEP_FRAMES: u16 = SAMPLE_RATE / 200;

/// 60 ms. An automatic rifle fires about every 100 ms, so the sound between two
/// of its shots falls in here.
const HISTORY: usize = 12;

/// 80 ms, so separate shots stay separate pulses and the radio link, which the
/// pointer shares, is never flooded.
const MIN_STEPS_BETWEEN: u16 = 16;

/// How far a step must rise above the quietest recent one.
const RISE_DB: f32 = 7.0;

/// What counts as loud never falls below this, so a quiet menu stays still.
const QUIETEST_REFERENCE_DB: f32 = -30.0;

/// One decibel a second: a game that goes quiet is felt again after a while, yet
/// the steps between two fights are still measured against the fight.
const REFERENCE_FALL_DB: f32 = 0.005;

/// The level of a step without any sound.
const SILENCE_DB: f32 = -100.0;

/// Two one-pole filters in a row at about 150 Hz: explosions are mostly here.
const BASS_COEFFICIENT: f32 = 0.0195;

/// How strongly an impact should be felt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Impact {
    /// Clearly quieter than the loudest recent sound.
    Light,
    /// Somewhat quieter.
    Medium,
    /// About as loud as the loudest recent sound.
    Strong,
}

/// How far below the loudest recent sound an impact may be.
fn depth_db(sensitivity: GameHaptics) -> f32 {
    match sensitivity {
        GameHaptics::Off => 0.0,
        GameHaptics::LoudOnly => 6.0,
        GameHaptics::Balanced => 12.0,
        GameHaptics::Most => 20.0,
    }
}

/// The level of the whole sound and of its bass.
#[derive(Clone, Copy)]
struct Level {
    full: f32,
    bass: f32,
}

impl Level {
    const SILENCE: Self = Self {
        full: SILENCE_DB,
        bass: SILENCE_DB,
    };

    fn rise_over(self, earlier: Self) -> f32 {
        let full = self.full - earlier.full;
        // Bass far below the rest is not what one hears jump.
        let bass = if self.full - self.bass < 10.0 {
            self.bass - earlier.bass
        } else {
            0.0
        };
        full.max(bass)
    }

    fn quieter(self, other: Self) -> Self {
        Self {
            full: self.full.min(other.full),
            bass: self.bass.min(other.bass),
        }
    }
}

pub(crate) struct ImpactDetector {
    depth: f32,
    bass: [f32; 2],
    full_energy: f32,
    bass_energy: f32,
    frames: u16,
    history: [Level; HISTORY],
    next: usize,
    /// The loudest recent sound.
    reference: f32,
    since_impact: u16,
    /// The level at which a rise began one step ago. A sharp sound can start
    /// late in a step, so the step after decides how loud it is.
    risen: Option<f32>,
}

impl ImpactDetector {
    pub(crate) fn new(sensitivity: GameHaptics) -> Self {
        Self {
            depth: depth_db(sensitivity),
            bass: [0.0; 2],
            full_energy: 0.0,
            bass_energy: 0.0,
            frames: 0,
            history: [Level::SILENCE; HISTORY],
            next: 0,
            reference: QUIETEST_REFERENCE_DB,
            // Until the history holds real steps, every sound looks sudden.
            since_impact: 0,
            risen: None,
        }
    }

    /// `samples` are whole frames of [`CHANNELS`] at [`SAMPLE_RATE`].
    pub(crate) fn push(&mut self, samples: &[f32], mut on_impact: impl FnMut(Impact)) {
        for frame in samples.chunks_exact(usize::from(CHANNELS)) {
            // One bad sample must not stay in the filters for ever.
            let sample = |index: usize| {
                let value = frame[index];
                if value.is_finite() {
                    value.clamp(-4.0, 4.0)
                } else {
                    0.0
                }
            };
            let (left, right) = (sample(0), sample(1));
            // The sum of the sides' energies, so a sound on one side counts too.
            self.full_energy += f32::midpoint(left * left, right * right);
            self.bass[0] += BASS_COEFFICIENT * (f32::midpoint(left, right) - self.bass[0]);
            self.bass[1] += BASS_COEFFICIENT * (self.bass[0] - self.bass[1]);
            self.bass_energy += self.bass[1] * self.bass[1];
            self.frames += 1;
            if self.frames == STEP_FRAMES {
                let level = Level {
                    full: decibels(self.full_energy / f32::from(STEP_FRAMES)),
                    bass: decibels(self.bass_energy / f32::from(STEP_FRAMES)),
                };
                (self.full_energy, self.bass_energy, self.frames) = (0.0, 0.0, 0);
                if let Some(impact) = self.step(level) {
                    on_impact(impact);
                }
            }
        }
    }

    fn step(&mut self, level: Level) -> Option<Impact> {
        let quietest = self.history.iter().copied().fold(level, Level::quieter);
        self.history[self.next] = level;
        self.next = (self.next + 1) % HISTORY;
        self.reference =
            (self.reference - REFERENCE_FALL_DB).max(level.full.max(QUIETEST_REFERENCE_DB));
        self.since_impact = self.since_impact.saturating_add(1);

        if let Some(risen) = self.risen.take() {
            self.since_impact = 0;
            return Some(self.strength(risen.max(level.full)));
        }
        if self.since_impact >= MIN_STEPS_BETWEEN
            && level.rise_over(quietest) >= RISE_DB
            && level.full >= self.reference - self.depth
        {
            self.risen = Some(level.full);
        }
        None
    }

    fn strength(&self, loudest: f32) -> Impact {
        match self.reference - loudest {
            below if below <= 4.0 => Impact::Strong,
            below if below <= 10.0 => Impact::Medium,
            _ => Impact::Light,
        }
    }
}

fn decibels(power: f32) -> f32 {
    (10.0 * power.max(1e-10).log10()).max(SILENCE_DB)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Noise that is the same on every run.
    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f32::from(u16::try_from(self.0 >> 16).expect("16 bits")) / 32_768.0 - 1.0
        }
    }

    /// Mono sound, placed at times given in milliseconds.
    struct Scene(Vec<f32>);

    fn frames(ms: u16) -> usize {
        usize::from(ms) * 48
    }

    fn seconds(frame: usize) -> f32 {
        f32::from(u16::try_from(frame / 48).expect("a short scene")) / 1000.0
            + f32::from(u16::try_from(frame % 48).expect("below 48")) / RATE
    }

    impl Scene {
        fn silent(ms: u16) -> Self {
            Self(vec![0.0; frames(ms)])
        }

        fn add(mut self, at: u16, ms: u16, mut sound: impl FnMut(f32) -> f32) -> Self {
            for (index, sample) in self.0[frames(at)..][..frames(ms)].iter_mut().enumerate() {
                *sample += sound(seconds(index));
            }
            self
        }

        /// A burst of noise that dies away, as a shot does.
        fn shot(self, at: u16, volume: f32) -> Self {
            let mut noise = Noise(7);
            self.add(at, 90, move |t| volume * noise.next() * (-t / 0.02).exp())
        }

        fn tone(self, at: u16, ms: u16, hertz: f32, volume: f32) -> Self {
            self.add(at, ms, move |t| {
                volume * (std::f32::consts::TAU * hertz * t).sin()
            })
        }

        fn hiss(self, volume: f32) -> Self {
            let ms = u16::try_from(self.0.len() / 48).expect("a short scene");
            let mut noise = Noise(3);
            self.add(0, ms, move |_| volume * noise.next())
        }

        /// The impacts and the milliseconds at which they were reported.
        fn impacts(&self, sensitivity: GameHaptics) -> Vec<(u16, Impact)> {
            let mut detector = ImpactDetector::new(sensitivity);
            let mut found = Vec::new();
            for (ms, block) in (1..).zip(self.0.chunks(48)) {
                let stereo: Vec<f32> = block.iter().flat_map(|&s| [s, s]).collect();
                detector.push(&stereo, |impact| found.push((ms, impact)));
            }
            found
        }

        fn strengths(&self, sensitivity: GameHaptics) -> Vec<Impact> {
            self.impacts(sensitivity)
                .into_iter()
                .map(|(_, impact)| impact)
                .collect()
        }
    }

    #[test]
    fn a_shot_is_reported_once_within_fifteen_milliseconds() {
        for at in [500, 501, 502, 503, 504] {
            let scene = Scene::silent(1000).hiss(0.002).shot(at, 0.8);
            let impacts = scene.impacts(GameHaptics::Balanced);
            let [(reported, Impact::Strong)] = impacts.as_slice() else {
                panic!("one strong impact expected at {at}: {impacts:?}");
            };
            assert!((at..=at + 15).contains(reported), "{at}: {reported}");
        }
    }

    #[test]
    fn every_shot_of_automatic_fire_is_felt() {
        let scene = (0..10).fold(Scene::silent(1500).hiss(0.005), |scene, shot| {
            scene.shot(200 + shot * 100, 0.7)
        });
        assert_eq!(scene.strengths(GameHaptics::Balanced).len(), 10);
    }

    /// Faster than the pulses may follow one another.
    #[test]
    fn a_very_fast_weapon_never_exceeds_the_rate_limit() {
        let scene = (0..20).fold(Scene::silent(1500), |scene, shot| {
            scene.shot(200 + shot * 40, 0.7)
        });
        let impacts = scene.impacts(GameHaptics::Most);
        assert!(impacts.len() >= 5, "{impacts:?}");
        assert!(
            impacts.windows(2).all(|pair| pair[1].0 - pair[0].0 >= 80),
            "{impacts:?}"
        );
    }

    #[test]
    fn steady_sound_is_felt_at_most_when_it_begins() {
        let engine = Scene::silent(3000).tone(100, 2800, 90.0, 0.4).hiss(0.05);
        assert!(engine.impacts(GameHaptics::Most).len() <= 1);
        let wind = Scene::silent(3000).hiss(0.3);
        assert!(wind.impacts(GameHaptics::Most).len() <= 1);
        assert_eq!(Scene::silent(1000).impacts(GameHaptics::Most), []);
    }

    /// 16 dB below the shot before them, as footsteps are.
    #[test]
    fn quiet_steps_after_a_fight_are_felt_only_when_asked_for() {
        let scene = Scene::silent(3000)
            .hiss(0.001)
            .shot(200, 0.8)
            .shot(1000, 0.13)
            .shot(1500, 0.13);
        assert_eq!(scene.strengths(GameHaptics::LoudOnly).len(), 1);
        assert_eq!(scene.strengths(GameHaptics::Balanced).len(), 1);
        assert_eq!(
            scene.strengths(GameHaptics::Most),
            [Impact::Strong, Impact::Light, Impact::Light]
        );
    }

    #[test]
    fn a_lower_game_volume_feels_the_same() {
        let scene = |volume: f32| {
            Scene::silent(2000)
                .hiss(0.002 * volume)
                .shot(200, 0.9 * volume)
                .shot(1000, 0.35 * volume)
        };
        let loud = scene(1.0).strengths(GameHaptics::Balanced);
        assert_eq!(loud, [Impact::Strong, Impact::Medium]);
        assert_eq!(scene(0.3).strengths(GameHaptics::Balanced), loud);
    }

    #[test]
    fn an_explosion_is_felt_over_other_sound() {
        let scene = Scene::silent(2000).hiss(0.25).add(1000, 400, |t| {
            0.45 * (std::f32::consts::TAU * 60.0 * t).sin() * (-t / 0.15).exp()
        });
        let impacts = scene.impacts(GameHaptics::Balanced);
        assert!(
            impacts.iter().any(|(at, _)| (1000..=1040).contains(at)),
            "{impacts:?}"
        );
    }

    #[test]
    fn very_quiet_sound_is_never_felt() {
        let scene = Scene::silent(1000).shot(300, 0.003);
        assert_eq!(scene.impacts(GameHaptics::Most), []);
    }

    #[test]
    fn broken_samples_do_not_silence_what_follows() {
        let mut scene = Scene::silent(1000).shot(500, 0.8);
        scene.0[100] = f32::NAN;
        scene.0[101] = f32::INFINITY;
        let impacts = scene.impacts(GameHaptics::Balanced);
        assert!(
            impacts.iter().any(|(at, _)| (500..=515).contains(at)),
            "{impacts:?}"
        );
    }
}
