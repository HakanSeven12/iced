fn premultiply(color: vec4<f32>) -> vec4<f32> {
    return vec4(color.xyz * color.a, color.a);
}

fn unpack_color(data: vec2<u32>) -> vec4<f32> {
    return premultiply(unpack_u32(data));
}

// A 16-bit float, without `unpack2x16float`: some OpenGL drivers have no such
// function or fail to compile it.
fn unpack_f16(half: u32) -> f32 {
    // The bits in the place of a 32-bit float; the factor, 2^112, makes up for
    // the difference between the exponent biases.
    let bits = ((half & 0x8000u) << 16u) | ((half & 0x7fffu) << 13u);
    return bitcast<f32>(bits) * 0x1p112f;
}

fn unpack_u32(data: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(
        unpack_f16(data.x >> 16u),
        unpack_f16(data.x & 0xffffu),
        unpack_f16(data.y >> 16u),
        unpack_f16(data.y & 0xffffu),
    );
}
