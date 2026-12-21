// The centre stays close to paper. Colour collects at the lower edge, leaving
// the title and drop target surrounded by a wide area of uninterrupted space.
fn mist(p: vec2<f32>, centre: vec2<f32>, scale: vec2<f32>) -> f32 {
    let q = (p - centre) / scale;
    return exp2(-dot(q, q));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv;
    let light = u_rune.params[0].x;
    let drag = u_rune.params[0].y;
    let mint = mist(p, vec2<f32>(0.06, 1.07), vec2<f32>(0.42,0.29));
    let blue = mist(p, vec2<f32>(0.59, 1.08), vec2<f32>(0.35,0.32));
    let apricot = mist(p, vec2<f32>(1.01, 1.03), vec2<f32>(0.24,0.26));
    let sky = mist(p, vec2<f32>(0.93,0.06), vec2<f32>(0.30,0.24));
    let morning = mist(p, vec2<f32>(0.03,0.10), vec2<f32>(0.30,0.24));
    let paper = vec3<f32>(0.978,0.987,0.983)
        - vec3<f32>(0.22,0.038,0.076) * mint
        - vec3<f32>(0.18,0.085,-0.02) * blue
        - vec3<f32>(-0.015,0.048,0.111) * apricot
        - vec3<f32>(0.041,0.019,-0.009) * sky
        - vec3<f32>(0.055,0.009,0.030) * morning;
    let dark = vec3<f32>(0.063,0.076,0.095)
        + vec3<f32>(0.01,0.153,0.136) * mint
        + vec3<f32>(0.075,0.108,0.218) * blue
        + vec3<f32>(0.139,0.088,0.054) * apricot
        + vec3<f32>(0.022,0.043,0.079) * sky
        + vec3<f32>(0.009,0.067,0.051) * morning;
    let color = mix(mix(dark, paper, light),vec3<f32>(0.13,0.83,0.73),0.08 * drag);
    return rune_from_srgb(vec4<f32>(color, 1.0));
}
