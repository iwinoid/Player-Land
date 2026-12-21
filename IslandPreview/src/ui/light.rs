//! One visual envelope shared by the stage, transport and desktop island.
//! No independent animation clock. Silence and pause let the lights settle.
use super::*;
use ktp_core::MusicLevels;
use rune::{ElementShader, ShaderSpec};
use std::sync::LazyLock;

#[derive(Default, Copy, Clone, PartialEq)]
pub(crate) struct MusicLight {
    levels: MusicLevels,
    drift: f32,
}

impl MusicLight {
    pub(crate) fn advance(&mut self, dt: f32, signal: MusicLevels) -> bool {
        let before = self.levels;
        if before == signal && signal.energy == 0. {
            return false;
        }
        let dt = dt.clamp(0., 0.08);
        let follow = |current: &mut f32, target: f32| {
            let tau = if target > *current { 0.047 } else { 0.17 };
            *current += (target - *current) * (1. - (-dt / tau).exp());
            if (*current - target).abs() < 0.002 {
                *current = target;
            }
        };
        follow(&mut self.levels.energy, signal.energy);
        for (level, target) in self.levels.bands.iter_mut().zip(signal.bands) {
            follow(level, target);
        }
        self.drift = (self.drift + dt * self.levels.energy * 0.91) % std::f32::consts::TAU;
        self.levels != before || self.levels.energy > 0.
    }

    fn effect(self, theme: Theme, island: bool) -> ElementShader {
        static WAVE: LazyLock<ShaderSpec> =
            LazyLock::new(|| ShaderSpec::new(include_str!("flow.wgsl")));
        let signal = self.levels;
        let [
            sub,
            kick,
            bass,
            low,
            body,
            voice,
            upper,
            presence,
            air,
            high,
        ] = signal.bands;
        let bass = sub * 0.2 + kick * 0.5 + bass * 0.3;
        let mid = low * 0.18 + body * 0.30 + voice * 0.32 + upper * 0.2;
        let treble = presence * 0.36 + air * 0.43 + high * 0.21;
        ElementShader::new(&*WAVE)
            .uniform_color(palette::glow_rich(theme.accent))
            .uniform_color(palette::glow_rich(theme.secondary))
            .uniform_vec4([bass, mid, treble, signal.energy])
            .uniform_vec2([self.drift, if island { 1. } else { 0. }])
    }

    pub(super) fn stage(self, w: f32, h: f32, theme: Theme) -> El {
        el().key("music-atmosphere")
            .absolute(0., 0.)
            .size(w, h)
            .gradient(Color::srgb(0x252638), Color::srgb(0x0b0e1c))
            .shader(self.effect(theme, false))
    }

    pub(super) fn rim(self, theme: Theme) -> El {
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .gradient(
                Color::TRANSPARENT,
                theme.accent.alpha(0.16 + self.levels.energy * 0.22),
            )
            .shader(self.effect(theme, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_active_bands_light_up_and_silence_settles() {
        let mut wave = MusicLight::default();
        assert!(!wave.advance(0.03, MusicLevels::default()));
        let mut hit = MusicLevels {
            energy: 0.8,
            ..MusicLevels::default()
        };
        hit.bands[3] = 1.;
        assert!(wave.advance(0.03, hit));
        assert!(wave.levels.bands[3] > 0. && wave.levels.bands[3] < 1.);
        assert_eq!(wave.levels.bands[4], 0.);
        for _ in 0..80 {
            wave.advance(0.03, MusicLevels::default());
        }
        assert_eq!(wave.levels, MusicLevels::default());
        assert!(!wave.advance(0.03, MusicLevels::default()));
    }
}
