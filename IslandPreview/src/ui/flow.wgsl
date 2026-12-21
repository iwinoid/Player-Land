// Wide, feathered pools of album colour. No free-running clock: the envelope
// determines radiance and radius, and accumulated music energy moves the pools.
fn haze(p: vec2<f32>, x: f32, y: f32, width: f32, height: f32) -> f32 {
    let q = (p - vec2<f32>(x, y)) / vec2<f32>(width, height);
    return exp2(-dot(q, q));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv;
    let accent = rune_linear_to_srgb(u_rune.params[0].rgb);
    let secondary = rune_linear_to_srgb(u_rune.params[1].rgb);
    let bass = u_rune.params[2].x;
    let mid = u_rune.params[2].y;
    let air = u_rune.params[2].z;
    let energy = u_rune.params[2].w;
    let t = u_rune.params[3].x;
    let island = u_rune.params[3].y > 0.5;
    let drift = sin(t);
    let shift = cos(t);
    let low = mix(accent, secondary, 0.15);
    let high = mix(vec3<f32>(0.36, 0.55, 0.94), secondary, 0.22);
    let body = mix(secondary, vec3<f32>(0.59,0.48,0.84), 0.5);

    // Most of the light source stays outside the glass. The words and the
    // controls only pick up its diffuse reflection, even at a loud transient.
    let left = haze(p, 0.12 + 0.10 * drift, 1.15 - 0.12 * bass, 0.29 + 0.09 * bass, 0.28 + 0.17 * bass);
    let centre = haze(p, 0.47 - 0.16 * shift, 1.18 - 0.13 * mid, 0.30, 0.28 + 0.16 * mid);
    let right = haze(p, 0.88 - 0.10 * drift, 1.09 - 0.12 * air, 0.32, 0.26 + 0.22 * air);
    if island {
        let l = left * (0.23 + 0.58 * bass);
        let m = centre * (0.12 + 0.46 * mid);
        let r = right * (0.22 + 0.62 * air);
        let shine = haze(p, 0.12 - 0.1 * drift, -0.12, 0.32, 0.27) * (0.08 + 0.06 * energy);
        let color = (low * l + body * m + high * r + accent * shine) / max(0.001, l + m + r + shine);
        return rune_from_srgb(vec4<f32>(color, min(0.62, l + m + r + shine)));
    }
    // Leave the upper stage and lyric column quiet. Let the album cast a soft
    // tint on the left while the lower margin carries the beat.
    let album = haze(p, 0.16 + 0.052 * shift, 0.45, 0.43, 0.57);
    let base = vec3<f32>(0.047,0.053,0.082) + low * album * 0.22;
    let veil = haze(p, 0.76, 0.89, 0.81, 0.54);
    let glow = low * left * (0.21 + 0.41 * bass)
             + body * centre * (0.17 + 0.32 * mid)
             + high * right * (0.24 + 0.45 * air);
    let fade = smoothstep(0.34,0.85,p.y);
    let color = base + high * veil * 0.10 + glow * fade;
    return rune_from_srgb(vec4<f32>(color, 1.0));
}
